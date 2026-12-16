# STARHIVE

A neon arcade shoot 'em up written in Rust. Every sprite, sound and music track is generated in code when the game starts. There are no image or audio files.

## Download

Get the latest build for Windows, macOS, Ubuntu/Debian, Fedora, Arch or any Linux (AppImage) from the [Releases page](https://github.com/techytj/starhive/releases/latest). Install steps for each are listed there.

## Stages

Six stage types rotate through each run (Swarm, Siege, Orbit, Comet Storm, Swarm, Bonus Gauntlet, Hive Queen):

- **Swarm**: aliens fly in on curved paths, settle into a breathing formation, then peel off to dive at you. Armoured wardens bring escorts.
- **Siege**: a marching block that speeds up as it thins out, armoured bastions that break apart shot by shot, a saucer raider, and splitter invaders (magenta glow) that break into two divers when hit.
- **Orbit**: you circle a planet while aliens spiral out of the centre and lunge at you.
- **Comet Storm**: comets fall toward your colony world and split into smaller pieces when shot. Every one that gets past damages the colony; if the COLONY bar empties you lose a life. Raiders fly in with the storm.
- **Bonus Gauntlet**: nothing fires back. Shoot as many fly-throughs as you can. Hit all 40 for a 10,000 bonus.
- **Hive Queen**: a boss with rotating armour plates, turret pods and bullet patterns.

Your ship can move left, right, and up and down within the lower part of the screen.

Power-ups are scarce and temporary:

- **T / W**: TWIN and WIDE shot for 18 seconds. WIDE needs TWIN first, and dying resets you to a single shot.
- **C**: TRACTOR beam. Enemies caught in it become wingmen (up to 3) that fire alongside you until they're shot down or you die.
- **F**: TIME FREEZE stops every enemy and bullet for 4 seconds.
- **S**: SHIELD, **N**: NOVA smart bomb, **H**: HYPERWARP (skip two stages).

Carriers and saucers always drop one. There's also a kill-chain multiplier (up to x8).

## Controls

| Action | Keyboard | Controller |
|---|---|---|
| Move | Arrows / WASD | Left stick / D-pad |
| Fire (hold) | Space / Z | A / X / RB |
| NOVA bomb | X / Shift | B / Y / RT |
| Start / pause | Enter / P | Start |
| Insert coin (coin mode) | 5 / C | LB |
| Music on/off | M | Back |
| Fullscreen | F11 | - |
| Quit | Esc (from pause or title) | - |

Controllers rumble on hits and explosions when the pad supports it.

## Operator setup (hidden)

Hold **Back + Start** for 3 seconds, or press **F2** / **F9**. Opening it ends any game in progress. From there you can set:

- lives, bonus-life thresholds, difficulty, enemy speed, enemy fire rate and power-up drops
- Hyperwarp, continues, free play or coin mode, start stage and attract-mode sound
- volumes, CRT effect, fullscreen and the FPS counter (also Ctrl+Shift+F)

It also has a sound test, an input test and bookkeeping counters, and it can reset high scores or restore defaults.

**Software Update** checks GitHub for a newer version, but only when you open it. It downloads the file for how you installed the game, checks it against the release's `SHA256SUMS` list, installs it and restarts. Builds from source and Mac apps run from the disk image get a link to the download page instead. Nothing is sent except the request itself. Settings and scores are saved in `~/.local/share/starhive/`.

## Android TV

The NVIDIA Shield build plays with the Shield controller or remote. Hold Back + Start for the operator menu. `packaging/android/build-apk.sh` builds the APK into `dist/` (needs the Android SDK and NDK, a JDK, cargo-ndk and the Android Rust targets). The signing key lives outside the repo in `../starhive-android-signing`.

## Frame rate

`starhive --bench [seconds]` plays the attract mode, two stages and the boss with vsync off and prints frame times per scene. On Android the frame rate goes to the log every 5 seconds (`adb logcat -s GameFps`).

## Build

```
cargo build --release
./target/release/starhive
```

Fedora package: `packaging/build-rpm.sh` puts the `.rpm` in `dist/`. Install it with:

```
sudo dnf install ./dist/starhive-*.rpm
```

Building on Linux needs the ALSA, X11 and udev runtime libraries. You don't need the ALSA dev package, because `build.rs` links against the runtime library if the dev package is missing.

## License

MIT. See [LICENSE](LICENSE).
