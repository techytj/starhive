## What's new in 0.4.0

- **Software Update in Operator Setup.** Checks GitHub only when you ask, downloads the right file, verifies its checksum and restarts as the new version.
- **Faster frames.** The glow is now worked out at quarter size: about 50% more frames per second on slow or software graphics; identical look.
- **Android TV version.** Plays on the NVIDIA Shield with its controller or remote, holding 60 FPS.
- **FPS counter.** Operator Setup > FPS Counter, or Ctrl+Shift+F.

## Downloads

| System | File | How to install |
|---|---|---|
| **Windows 10/11** | `STARHIVE-…-windows-x64-setup.exe` | Run it. If SmartScreen says "Windows protected your PC", click **More info → Run anyway** (the installer isn't code-signed). A portable `.zip` is also provided. |
| **macOS 11+** (Apple Silicon and Intel) | `STARHIVE-…-macos-universal.dmg` | Open it and drag STARHIVE into Applications. The first time, **right-click the app → Open → Open** (it isn't notarised by Apple). |
| **Ubuntu / Debian / Mint / Pop!_OS** | `starhive_…_amd64.deb` | `sudo apt install ./starhive_*_amd64.deb` |
| **Fedora** | `starhive-…x86_64.rpm` | `sudo dnf install ./starhive-*.rpm` |
| **Arch / Manjaro / EndeavourOS** | `starhive-…-x86_64.pkg.tar.zst` | `sudo pacman -U starhive-*.pkg.tar.zst` |
| **Android TV** (NVIDIA Shield) | `STARHIVE-…-android-tv.apk` | Sideload it (e.g. with *Downloader* or `adb install`). Later updates install from Operator Setup > Software Update. |
| **Any Linux** | `STARHIVE-…-x86_64.AppImage` | `chmod +x STARHIVE-*.AppImage` then run it |

A gamepad is recommended (Xbox, PlayStation and most others work). Keyboard: arrows or WASD to move, Space or Z to fire, X for NOVA. F11 toggles fullscreen.

Operator Setup: F2 / F9, or hold Back + Start on a controller for 3 seconds.
