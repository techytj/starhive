//! Linux: the audio backend links `-lasound`, which needs the `libasound.so`
//! dev symlink (alsa-lib-devel / libasound2-dev). If only the runtime
//! `libasound.so.2` is installed, point the linker at it via a local symlink.
fn main() {
    // Windows: embed the app icon in the .exe
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=packaging/icons/starhive.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/icons/starhive.ico");
        res.compile().expect("embed icon");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }
    let dirs = ["/usr/lib64", "/usr/lib", "/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu"];
    if dirs.iter().any(|d| std::path::Path::new(d).join("libasound.so").exists()) {
        return;
    }
    if let Some(rt) = dirs.iter().map(|d| std::path::Path::new(d).join("libasound.so.2")).find(|p| p.exists()) {
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let link = out.join("libasound.so");
        let _ = std::fs::remove_file(&link);
        #[cfg(unix)]
        std::os::unix::fs::symlink(&rt, &link).expect("symlink libasound");
        println!("cargo:rustc-link-search=native={}", out.display());
    }
}
