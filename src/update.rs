// Check for updates (only when the player asks) and install them from inside the game.
//
// The check reads the newest release on GitHub. Installing downloads the file made for
// how this copy was installed, checks it against the release's SHA256SUMS list, then:
//   Linux AppImage   replace the AppImage file in place
//   .deb/.rpm/Arch   install the new package through pkexec (the system asks for a password)
//   Windows setup    a helper waits for the game to close, then runs the installer silently
//   Windows zip      a helper waits for the game to close, then unpacks over the folder
//   Mac              copy the new app from the disk image over this one
// and the game restarts as the new version. A copy that can't update itself (built
// from source, or a Mac app run straight from the disk image) offers the download page.
// Nothing is sent but the request itself: no IDs, no usage data.
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

// ---- this game -------------------------------------------------------------------
macro_rules! app { () => { "STARHIVE" } }
macro_rules! bin { () => { "starhive" } }
macro_rules! env_prefix { () => { "STARHIVE" } }
pub const REPO: &str = "techytj/starhive";
/// where the player finds the updater (for messages)
const UPDATES_WHERE: &str = "Operator Setup > Software Update";
/// the Windows program's name
#[allow(dead_code)]
const WIN_EXE: &str = "starhive.exe";
/// the folder inside the portable zip that holds the game ("" = the zip's top level)
#[allow(dead_code)]
const ZIP_ROOT: &str = "";

/// Is `name` the release file for this kind of install?
fn file_for(kind: &Kind, name: &str) -> bool {
    match kind {
        Kind::AppImage(_) => name.ends_with("-x86_64.AppImage"),
        Kind::Deb => name.ends_with("_amd64.deb"),
        Kind::Rpm => name.ends_with(".x86_64.rpm"),
        Kind::Pacman => name.ends_with("-x86_64.pkg.tar.zst"),
        Kind::WinSetup(_) => name.ends_with("-windows-x64-setup.exe"),
        Kind::WinPortable(_) => name.ends_with("-windows-x64-portable.zip"),
        Kind::Mac(_) => name.ends_with("-macos-universal.dmg"),
        Kind::Apk => name.ends_with("-android-tv.apk"),
        Kind::Manual(_) => false,
    }
}

/// Inno Setup, silently, into the same folder.
#[allow(dead_code)]
fn setup_args(dir: &str) -> String {
    format!("/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR=\"{dir}\"")
}

/// Windows: the setup program leaves Inno's uninstaller beside the game; the
/// portable zip is the bare .exe, anywhere except a build folder.
#[allow(dead_code)]
fn win_kind(dir: PathBuf) -> Kind {
    if dir.join("unins000.exe").exists() {
        Kind::WinSetup(dir)
    } else if !dir.components().any(|c| c.as_os_str() == "target") {
        Kind::WinPortable(dir)
    } else {
        Kind::Manual("This copy can't update itself. Get the new version from the download page.")
    }
}
// -----------------------------------------------------------------------------------
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Where the update card is.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Checking,
    /// already the newest version
    Latest,
    /// a newer version: what's new, and how big this system's download is (None if the
    /// release has no file for this system yet)
    Found { version: String, notes: Vec<String>, size: Option<u64> },
    Downloading { version: String, got: u64, total: u64 },
    /// installing; `note` says what the player is waiting on
    Installing { version: String, note: String },
    /// installed: the game closes now and the new version starts
    Restarting,
    Failed { msg: String },
}

/// How this copy of the game was installed, which decides how it updates.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    AppImage(PathBuf),
    Deb,
    Rpm,
    Pacman,
    /// installed with the Windows setup program into this folder
    WinSetup(PathBuf),
    /// the portable zip, unpacked into this folder
    WinPortable(PathBuf),
    /// the .app bundle
    Mac(PathBuf),
    /// the Android TV APK: Android's own installer puts the new one in place
    Apk,
    /// can't update itself: the reason, shown to the player
    Manual(&'static str),
}

impl Kind {
    /// Is `name` this kind's file on the release? (see `file_for` above)
    fn matches(&self, name: &str) -> bool {
        file_for(self, name)
    }

    fn installable(&self) -> bool {
        !matches!(self, Kind::Manual(_))
    }

    /// One line for the card: how the update will be put in place.
    pub fn how(&self) -> &'static str {
        match self {
            Kind::AppImage(_) => "The AppImage is replaced and the game restarts.",
            Kind::Deb | Kind::Rpm | Kind::Pacman => "Your system asks for your password, then the game restarts.",
            Kind::WinSetup(_) => "The game closes, Windows asks for permission, and the new version starts.",
            Kind::WinPortable(_) => "The game closes, updates its folder and starts again.",
            Kind::Mac(_) => "The app is replaced and the game restarts.",
            Kind::Apk => "Android asks you to confirm, then the new version installs.",
            Kind::Manual(why) => why,
        }
    }

    pub fn can_install(&self) -> bool {
        !matches!(self, Kind::Manual(_))
    }
}

#[derive(Clone, Debug)]
struct Asset {
    name: String,
    url: String,
    size: u64,
}

#[derive(Clone, Debug)]
struct Release {
    version: String,
    assets: Vec<Asset>,
    notes: Vec<String>,
}

pub struct Updater {
    phase: Arc<Mutex<Phase>>,
    release: Arc<Mutex<Option<Release>>>,
    cancel: Arc<AtomicBool>,
    pub kind: Kind,
    /// the newest version seen by a check this session, if newer than this one
    pub newer: Option<String>,
    /// Android: a checked APK waiting for the main thread to open the installer
    apk: Arc<Mutex<Option<PathBuf>>>,
}

impl Updater {
    pub fn new() -> Self {
        Updater { phase: Arc::new(Mutex::new(Phase::Idle)), release: Arc::new(Mutex::new(None)), cancel: Arc::new(AtomicBool::new(false)), kind: detect_kind(), newer: None, apk: Arc::new(Mutex::new(None)) }
    }

    pub fn phase(&self) -> Phase {
        self.phase.lock().map(|p| p.clone()).unwrap_or(Phase::Idle)
    }

    /// Call once a frame: remembers a found version for the Settings button.
    pub fn poll(&mut self) -> Phase {
        let p = self.phase();
        if let Phase::Found { version, .. } = &p {
            self.newer = Some(version.clone());
        }
        // (Java can only be called from this thread, not the download's)
        if let Some(apk) = self.apk.lock().ok().and_then(|mut g| g.take()) {
            let next = match open_installer(&apk) {
                // the installer is up: if the player backs out, the card offers the update again
                0 => self.found().unwrap_or(Phase::Idle),
                1 => Phase::Failed { msg: format!("Turn on {} in the list that just opened. Android then restarts the game: open {} again to finish.", app!(), UPDATES_WHERE) },
                _ => Phase::Failed { msg: "Android's installer wouldn't open. Get the new APK from the download page instead.".into() },
            };
            set(&self.phase, next.clone());
            return next;
        }
        p
    }

    /// The "found" card for the release a check saw.
    fn found(&self) -> Option<Phase> {
        let r = self.release.lock().ok()?.clone()?;
        let size = r.assets.iter().find(|a| self.kind.matches(&a.name)).map(|a| a.size);
        Some(Phase::Found { version: r.version, notes: r.notes, size })
    }

    pub fn busy(&self) -> bool {
        matches!(self.phase(), Phase::Checking | Phase::Downloading { .. } | Phase::Installing { .. } | Phase::Restarting)
    }

    /// Ask GitHub for the newest release (in the background).
    pub fn check(&mut self) {
        if self.busy() {
            return;
        }
        set(&self.phase, Phase::Checking);
        let (phase, release, kind) = (self.phase.clone(), self.release.clone(), self.kind.clone());
        std::thread::spawn(move || {
            let next = match fetch_release() {
                Ok(r) if newer(&r.version, CURRENT) => {
                    let size = r.assets.iter().find(|a| kind.matches(&a.name)).map(|a| a.size);
                    let notes = r.notes.clone();
                    let v = r.version.clone();
                    if let Ok(mut g) = release.lock() {
                        *g = Some(r);
                    }
                    Phase::Found { version: v, notes, size }
                }
                Ok(_) => Phase::Latest,
                Err(e) => Phase::Failed { msg: e },
            };
            set(&phase, next);
        });
    }

    /// Download, verify and install the release found by `check`.
    pub fn install(&mut self) {
        let Some(r) = self.release.lock().ok().and_then(|g| g.clone()) else { return };
        if self.busy() || !self.kind.can_install() {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);
        // a cancelled download goes back to the "found" card
        let back = self.phase();
        set(&self.phase, Phase::Downloading { version: r.version.clone(), got: 0, total: 0 });
        let (phase, cancel, kind, apk) = (self.phase.clone(), self.cancel.clone(), self.kind.clone(), self.apk.clone());
        std::thread::spawn(move || {
            let res = download_and_install(&r, &kind, &phase, &cancel);
            match res {
                // Android: the game stays open; poll() hands the APK to the installer
                Ok(()) if kind == Kind::Apk => {
                    if let Ok(mut g) = apk.lock() {
                        let name = r.assets.iter().find(|a| kind.matches(&a.name)).map(|a| a.name.clone()).unwrap_or_default();
                        *g = Some(update_dir().join(name));
                    }
                }
                Ok(()) => set(&phase, Phase::Restarting),
                Err(_) if cancel.load(Ordering::SeqCst) => set(&phase, back),
                Err(e) => set(&phase, Phase::Failed { msg: e }),
            }
        });
    }

    /// Stop a download in progress (an install that has started runs to the end).
    pub fn cancel(&mut self) {
        if matches!(self.phase(), Phase::Downloading { .. }) {
            self.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Close the card: back to idle unless something is running.
    pub fn dismiss(&mut self) {
        if !self.busy() {
            set(&self.phase, Phase::Idle);
        }
    }

    /// For screenshots: show a given phase.
    pub fn preview(&mut self, p: Phase) {
        set(&self.phase, p);
    }
}

/// Check (and with `install`, update) from the command line, printing each step.
pub fn headless(install: bool) -> i32 {
    let mut u = Updater::new();
    println!("version {CURRENT}, installed as {:?}", u.kind);
    u.check();
    let mut last = String::new();
    let mut started = false;
    loop {
        let p = u.phase();
        let line = match &p {
            Phase::Downloading { got, total, .. } => format!("downloading {}%", if *total > 0 { got * 100 / total } else { 0 }),
            other => format!("{other:?}"),
        };
        if line != last {
            println!("{line}");
            last = line;
        }
        match p {
            Phase::Found { .. } if install && !started => {
                started = true;
                u.install();
            }
            Phase::Found { .. } | Phase::Latest | Phase::Restarting => return 0,
            Phase::Failed { .. } => return 1,
            _ => {}
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn set(phase: &Arc<Mutex<Phase>>, p: Phase) {
    if let Ok(mut g) = phase.lock() {
        *g = p;
    }
}

/// "v0.12.0" or "0.12.0" -> [0, 12, 0]
fn parse_version(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches(['v', 'V']).split(['.', '-', '+']).take(3).map(|s| s.parse().unwrap_or(0)).collect()
}

pub fn newer(a: &str, b: &str) -> bool {
    let (mut x, mut y) = (parse_version(a), parse_version(b));
    x.resize(3, 0);
    y.resize(3, 0);
    x > y
}

/// The release page for the newest version.
pub fn release_page() -> String {
    format!("https://github.com/{REPO}/releases/latest")
}

/// Open a web page in the default browser.
pub fn open_page(url: &str) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd").args(["/c", "start", "", url]).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    let _ = url;
}

// ---------------------------------------------------------------------------------
// what's new: the first few points of the release notes, as plain text

/// Release notes (markdown) to a few short plain lines: bullet points, bold titles kept.
fn plain_notes(body: &str) -> Vec<String> {
    let mut out = vec![];
    for line in body.lines() {
        let l = line.trim();
        let Some(item) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) else { continue };
        // keep the bold headline of a point when it has one ("**New effects.** Longer...")
        let item = if let Some(rest) = item.strip_prefix("**") {
            match rest.find("**") {
                Some(e) => rest[..e].trim_end_matches(['.', ':']).to_string(),
                None => rest.replace("**", ""),
            }
        } else {
            item.replace("**", "").replace('`', "")
        };
        let mut s: String = item.chars().take(70).collect();
        if item.chars().count() > 70 {
            s = s.trim_end().to_string() + "…";
        }
        out.push(s);
        if out.len() == 4 {
            break;
        }
    }
    out
}

// ---------------------------------------------------------------------------------
// network

fn agent() -> ureq::Agent {
    use std::time::Duration;
    ureq::Agent::config_builder()
        .user_agent(format!(concat!(bin!(), "/{}"), CURRENT))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .into()
}

/// For testing: <GAME>_UPDATE_URL points the check at another release list
/// (same JSON as GitHub's), and then downloads may come from anywhere.
fn test_url() -> Option<String> {
    std::env::var(concat!(env_prefix!(), "_UPDATE_URL")).ok().filter(|s| !s.is_empty())
}

fn net_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(403) | ureq::Error::StatusCode(429) => "GitHub is busy right now. Try again in a few minutes.".to_string(),
        ureq::Error::StatusCode(404) => "No release was found on GitHub.".to_string(),
        ureq::Error::StatusCode(c) => format!("GitHub answered with an error ({c}). Try again later."),
        _ => "Couldn't reach GitHub. Check your internet connection and try again.".to_string(),
    }
}

fn fetch_release() -> Result<Release, String> {
    let url = test_url().unwrap_or_else(|| format!("https://api.github.com/repos/{REPO}/releases/latest"));
    let mut resp = agent().get(&url).header("Accept", "application/vnd.github+json").call().map_err(net_err)?;
    let text = resp.body_mut().with_config().limit(2 << 20).read_to_string().map_err(net_err)?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|_| "GitHub sent something unexpected. Try again later.".to_string())?;
    let tag = v["tag_name"].as_str().ok_or("The newest release has no version number.")?;
    let assets = v["assets"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| Some(Asset { name: x["name"].as_str()?.to_string(), url: x["browser_download_url"].as_str()?.to_string(), size: x["size"].as_u64().unwrap_or(0) }))
                .collect()
        })
        .unwrap_or_default();
    let notes = plain_notes(v["body"].as_str().unwrap_or(""));
    Ok(Release { version: tag.trim_start_matches(['v', 'V']).to_string(), assets, notes })
}

/// Only files from this game's own GitHub releases are downloaded.
fn trusted(url: &str) -> bool {
    test_url().is_some() || url.starts_with(&format!("https://github.com/{REPO}/releases/download/"))
}

/// The SHA-256 the release lists for `name`.
fn expected_hash(r: &Release, name: &str) -> Result<String, String> {
    let sums = r.assets.iter().find(|a| a.name.starts_with("SHA256SUMS")).ok_or("This release has no checksum list, so the download can't be checked. Get it from the download page instead.")?;
    if !trusted(&sums.url) {
        return Err("The checksum list isn't on this game's release page.".into());
    }
    let mut resp = agent().get(&sums.url).call().map_err(net_err)?;
    let text = resp.body_mut().with_config().limit(1 << 20).read_to_string().map_err(net_err)?;
    text.lines()
        .find_map(|l| {
            let mut it = l.split_whitespace();
            let (h, f) = (it.next()?, it.next()?);
            (f.trim_start_matches('*') == name && h.len() == 64).then(|| h.to_ascii_lowercase())
        })
        .ok_or_else(|| "The checksum list doesn't cover this download yet. Try again in a few minutes.".to_string())
}

/// Where downloads wait before they're installed (Android: the app's files/updates,
/// which ApkProvider.java lets the system installer read).
fn update_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(d) = crate::android::files_dir() {
        return d.join("updates");
    }
    std::env::temp_dir().join(concat!(bin!(), "-update"))
}

#[cfg(target_os = "android")]
fn open_installer(apk: &Path) -> i32 {
    crate::android::install_apk(&apk.to_string_lossy())
}

#[cfg(not(target_os = "android"))]
fn open_installer(_: &Path) -> i32 {
    2
}

fn download_and_install(r: &Release, kind: &Kind, phase: &Arc<Mutex<Phase>>, cancel: &AtomicBool) -> Result<(), String> {
    if !kind.installable() {
        return Err("This copy can't update itself.".into());
    }
    let asset = r.assets.iter().find(|a| kind.matches(&a.name)).ok_or("The download for your system isn't on the release yet. Try again in a few minutes.")?;
    if !trusted(&asset.url) {
        return Err("The download isn't on this game's release page.".into());
    }
    let want = expected_hash(r, &asset.name)?;
    // an AppImage is written next to itself, so the swap is a rename on one disk
    let dir = match kind {
        Kind::AppImage(p) => p.parent().map(Path::to_path_buf).ok_or("Can't find the AppImage's folder.")?,
        _ => {
            let d = update_dir();
            std::fs::create_dir_all(&d).map_err(|e| format!("Couldn't make a download folder: {e}"))?;
            d
        }
    };
    let file = dir.join(format!(".{}.part", asset.name));
    let got = fetch_to(&asset.url, &file, asset.size, &r.version, phase, cancel);
    let hash = match got {
        Ok(h) => h,
        Err(e) => {
            let _ = std::fs::remove_file(&file);
            return Err(e);
        }
    };
    if hash != want {
        let _ = std::fs::remove_file(&file);
        return Err("The download didn't match its checksum, so it wasn't installed. Try again.".into());
    }
    let done = dir.join(&asset.name);
    if !matches!(kind, Kind::AppImage(_)) {
        let _ = std::fs::remove_file(&done);
        std::fs::rename(&file, &done).map_err(|e| format!("Couldn't keep the download: {e}"))?;
    }
    let installing = |note: &str| set(phase, Phase::Installing { version: r.version.clone(), note: note.to_string() });
    installing("Installing…");
    let res = match kind {
        Kind::AppImage(p) => install_appimage(&file, p),
        Kind::Deb => install_package(&done, &["dpkg", "-i"], &installing),
        // (the packages aren't signed, and rpm 6 refuses unsigned ones by default; the
        // download has already been checked against the release's SHA-256 list)
        Kind::Rpm => install_package(&done, &["rpm", "-U", "--replacepkgs", "--nosignature"], &installing),
        Kind::Pacman => install_package(&done, &["pacman", "-U", "--noconfirm"], &installing),
        Kind::WinSetup(d) => windows_helper(&done, d, true),
        Kind::WinPortable(d) => windows_helper(&done, d, false),
        Kind::Mac(app) => install_mac(&done, app, &installing),
        Kind::Apk => {
            installing("Opening Android's installer…");
            Ok(())
        }
        Kind::Manual(_) => Err("This copy can't update itself.".into()),
    };
    if res.is_err() && !matches!(kind, Kind::WinSetup(_) | Kind::WinPortable(_)) {
        let _ = std::fs::remove_file(&done);
        let _ = std::fs::remove_file(&file);
    }
    res
}

/// Stream `url` into `path`, reporting progress; returns the file's SHA-256 (hex).
fn fetch_to(url: &str, path: &Path, size: u64, version: &str, phase: &Arc<Mutex<Phase>>, cancel: &AtomicBool) -> Result<String, String> {
    use sha2::Digest;
    let mut resp = agent().get(url).call().map_err(net_err)?;
    let total = resp.body().content_length().unwrap_or(size);
    let mut out = std::fs::File::create(path).map_err(|e| format!("Couldn't save the download to {}: {e}", path.parent().unwrap_or(path).display()))?;
    let mut rd = resp.body_mut().with_config().limit(1 << 30).reader();
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut got = 0u64;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("Cancelled.".into());
        }
        let n = rd.read(&mut buf).map_err(|_| "The download stopped part way. Check your connection and try again.".to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| format!("Couldn't save the download: {e}"))?;
        got += n as u64;
        set(phase, Phase::Downloading { version: version.to_string(), got, total });
    }
    out.flush().map_err(|e| format!("Couldn't save the download: {e}"))?;
    if total > 0 && got != total {
        return Err("The download stopped part way. Check your connection and try again.".into());
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

// ---------------------------------------------------------------------------------
// installing

/// Start the game again once this copy has closed (a second later, so the two
/// never run together).
#[cfg(unix)]
fn relaunch_later(cmd: &str, target: &Path) -> Result<(), String> {
    let script = format!("sleep 1; exec {cmd} \"$0\" >/dev/null 2>&1");
    std::process::Command::new("sh")
        .args(["-c", &script])
        .arg(target)
        .stdin(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Installed, but couldn't restart the game: {e}. Start it again yourself."))
}

#[cfg(unix)]
fn install_appimage(new: &Path, current: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(new, std::fs::Permissions::from_mode(0o755)).map_err(|e| format!("Couldn't make the new AppImage runnable: {e}"))?;
    std::fs::rename(new, current).map_err(|e| format!("Couldn't replace {}: {e}", current.display()))?;
    relaunch_later("", current)
}

#[cfg(unix)]
fn install_package(pkg: &Path, cmd: &[&str], installing: &dyn Fn(&str)) -> Result<(), String> {
    installing("Waiting for your password…");
    let out = std::process::Command::new("pkexec")
        .args(cmd)
        .arg(pkg)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|_| "Couldn't ask for permission to install (pkexec is missing). Get the update from the download page instead.".to_string())?;
    match out.status.code() {
        Some(0) => {}
        Some(126) | Some(127) => return Err("The update was cancelled at the password prompt.".into()),
        _ => {
            let err = String::from_utf8_lossy(&out.stderr);
            let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
            return Err(format!("The package didn't install. {}", last).trim().to_string());
        }
    }
    let _ = std::fs::remove_file(pkg);
    installing("Restarting…");
    relaunch_later("", Path::new(concat!("/usr/bin/", bin!())))
}

#[cfg(unix)]
fn install_mac(dmg: &Path, app: &Path, installing: &dyn Fn(&str)) -> Result<(), String> {
    let parent = app.parent().ok_or("Can't find the app's folder.")?;
    let name = app.file_name().ok_or("Can't find the app's name.")?.to_string_lossy().to_string();
    let mnt = dmg.with_extension("mount");
    let _ = std::fs::create_dir_all(&mnt);
    installing("Opening the disk image…");
    let ok = std::process::Command::new("hdiutil").args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-quiet", "-mountpoint"]).arg(&mnt).arg(dmg).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        return Err("Couldn't open the downloaded disk image.".into());
    }
    let detach = || {
        let _ = std::process::Command::new("hdiutil").args(["detach", "-quiet", "-force"]).arg(&mnt).status();
        let _ = std::fs::remove_dir(&mnt);
    };
    let src = std::fs::read_dir(&mnt).ok().and_then(|d| d.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "app")));
    let Some(src) = src else {
        detach();
        return Err("The disk image has no app in it.".into());
    };
    installing("Copying the new version…");
    let fresh = parent.join(format!(".{name}.new"));
    let old = parent.join(format!(".{name}.old"));
    let _ = std::fs::remove_dir_all(&fresh);
    let copied = std::process::Command::new("ditto").arg(&src).arg(&fresh).status().map(|s| s.success()).unwrap_or(false);
    detach();
    let _ = std::fs::remove_file(dmg);
    if !copied {
        let _ = std::fs::remove_dir_all(&fresh);
        return Err(format!("Couldn't write to {}. Move {} into your Applications folder, or update from the download page.", parent.display(), app!()));
    }
    let _ = std::process::Command::new("xattr").args(["-dr", "com.apple.quarantine"]).arg(&fresh).status();
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(app, &old).map_err(|e| format!("Couldn't replace the app: {e}"))?;
    if let Err(e) = std::fs::rename(&fresh, app) {
        let _ = std::fs::rename(&old, app);
        return Err(format!("Couldn't replace the app: {e}"));
    }
    let _ = std::fs::remove_dir_all(&old);
    relaunch_later("open -n", app)
}

#[cfg(windows)]
fn install_appimage(_: &Path, _: &Path) -> Result<(), String> {
    Err("Not on Windows.".into())
}
#[cfg(windows)]
fn install_package(_: &Path, _: &[&str], _: &dyn Fn(&str)) -> Result<(), String> {
    Err("Not on Windows.".into())
}
#[cfg(windows)]
fn install_mac(_: &Path, _: &Path, _: &dyn Fn(&str)) -> Result<(), String> {
    Err("Not on Windows.".into())
}

/// Windows can't replace a running .exe, so a small hidden helper script waits for the
/// game to close, runs the installer silently (`setup`) or unpacks the zip over the
/// folder, then starts the game again.
#[cfg(windows)]
fn windows_helper(file: &Path, dir: &Path, setup: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let pid = std::process::id();
    // the game starts again under the name it has now
    let exe = std::env::current_exe().ok().and_then(|e| e.file_name().map(|n| n.to_string_lossy().to_string())).unwrap_or_else(|| WIN_EXE.to_string());
    let tmp = file.parent().ok_or("No download folder.")?;
    let f = file.display();
    let d = dir.display();
    let work = tmp.join("unpacked");
    let w = work.display();
    let apply = if setup {
        // start uses the shell, so Windows shows its permission prompt for the installer
        format!("start \"\" /wait \"{f}\" {}\r\n", setup_args(&d.to_string()))
    } else {
        format!("rmdir /s /q \"{w}\" 2>nul\r\nmkdir \"{w}\"\r\ntar -xf \"{f}\" -C \"{w}\"\r\nif errorlevel 1 goto launch\r\nrobocopy \"{w}{ZIP_ROOT}\" \"{d}\" /E /R:5 /W:1 /NFL /NDL /NJH /NJS /NP >nul\r\nrmdir /s /q \"{w}\"\r\n")
    };
    let script = format!(
        "@echo off\r\n:wait\r\ntasklist /FI \"PID eq {pid}\" 2>nul | find \"{pid}\" >nul && (ping -n 2 127.0.0.1 >nul & goto wait)\r\n{apply}:launch\r\nstart \"\" \"{d}\\{exe}\"\r\ndel \"{f}\" 2>nul\r\n(goto) 2>nul & del \"%~f0\"\r\n"
    );
    let bat = tmp.join("finish-update.cmd");
    std::fs::write(&bat, script).map_err(|e| format!("Couldn't prepare the update: {e}"))?;
    std::process::Command::new("cmd")
        .arg("/c")
        .arg(&bat)
        .current_dir(tmp)
        .creation_flags(0x0800_0000 | 0x0000_0008) // no window, detached
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Couldn't start the update: {e}"))
}

#[cfg(unix)]
fn windows_helper(_: &Path, _: &Path, _: bool) -> Result<(), String> {
    Err("Not on Windows.".into())
}

// ---------------------------------------------------------------------------------
// how was this copy installed?

fn detect_kind() -> Kind {
    if let Ok(k) = std::env::var(concat!(env_prefix!(), "_UPDATE_KIND")) {
        // testing: pretend to be installed another way
        let p = || PathBuf::from(std::env::var(concat!(env_prefix!(), "_UPDATE_PATH")).unwrap_or_default());
        return match k.as_str() {
            "appimage" => Kind::AppImage(p()),
            "deb" => Kind::Deb,
            "rpm" => Kind::Rpm,
            "pacman" => Kind::Pacman,
            "setup" => Kind::WinSetup(p()),
            "portable" => Kind::WinPortable(p()),
            "mac" => Kind::Mac(p()),
            "apk" => Kind::Apk,
            _ => Kind::Manual("This copy can't update itself. Get the new version from the download page."),
        };
    }
    let exe = std::env::current_exe().ok().and_then(|e| e.canonicalize().ok().or(Some(e)));
    let Some(exe) = exe else { return Kind::Manual("Couldn't tell where the game is installed. Get the new version from the download page.") };
    detect_for(&exe)
}

#[cfg(target_os = "linux")]
fn detect_for(exe: &Path) -> Kind {
    if let Some(ai) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()) {
        return Kind::AppImage(ai);
    }
    if exe == Path::new(concat!("/usr/bin/", bin!())) {
        if Path::new(concat!("/var/lib/dpkg/info/", bin!(), ".list")).exists() {
            return Kind::Deb;
        }
        let pac = std::fs::read_dir("/var/lib/pacman/local").map(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with(concat!(bin!(), "-")))).unwrap_or(false);
        if pac {
            return Kind::Pacman;
        }
        let rpm = std::process::Command::new("rpm").args(["-q", bin!()]).output().map(|o| o.status.success()).unwrap_or(false);
        if rpm {
            return Kind::Rpm;
        }
    }
    Kind::Manual("This copy can't update itself. Get the new version from the download page.")
}

#[cfg(target_os = "windows")]
fn detect_for(exe: &Path) -> Kind {
    let Some(dir) = exe.parent().map(Path::to_path_buf) else { return Kind::Manual("Couldn't find the game's folder.") };
    win_kind(dir)
}

#[cfg(target_os = "macos")]
fn detect_for(exe: &Path) -> Kind {
    let app = exe.ancestors().find(|p| p.extension().is_some_and(|x| x == "app")).map(Path::to_path_buf);
    let Some(app) = app else { return Kind::Manual("This copy isn't a Mac app bundle, so it can't update itself. Get the new version from the download page.") };
    let s = app.to_string_lossy();
    if s.contains("/AppTranslocation/") || s.starts_with("/Volumes/") {
        return Kind::Manual(concat!("Drag ", app!(), " into your Applications folder first, then it can update itself. Or get the new version from the download page."));
    }
    Kind::Mac(app)
}

#[cfg(target_os = "android")]
fn detect_for(_: &Path) -> Kind {
    Kind::Apk
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos", target_os = "android")))]
fn detect_for(_: &Path) -> Kind {
    Kind::Manual("Get the new version from the download page.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("v0.12.0", "0.11.0"));
        assert!(newer("1.0.0", "0.99.9"));
        assert!(!newer("v0.11.0", "0.11.0"));
        assert!(!newer("0.10.9", "0.11.0"));
        assert!(newer("0.11.1", "0.11"));
    }

    #[test]
    fn notes() {
        let n = plain_notes("**What's new**\n\n- **All-new sci-fi sound.** The music...\n- Plain point here\n\nThe Mac download...");
        assert_eq!(n, vec!["All-new sci-fi sound".to_string(), "Plain point here".to_string()]);
    }
}
