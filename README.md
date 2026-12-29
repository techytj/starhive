# STARHIVE

A neon arcade shoot 'em up written in Rust. Every sprite, sound and music track is generated in code when the game starts. There are no image or audio files.

## Download

Get the latest build for Windows, macOS, Ubuntu/Debian, Fedora, Arch or any Linux (AppImage) from the [Releases page](https://github.com/techytj/starhive/releases/latest). Install steps for each are listed there.

## Stages

Seven stages make a sector, and each sector ends with a boss:

- **Swarm**: aliens fly in on curved paths, settle into formation, then peel off to dive at you. Only arrivals and divers shoot. Now and then a Warden stops overhead and tries to steal your ship with its beam; shoot it while it dives and you get the ship back as a second gun.
- **Siege**: a marching block that speeds up as it thins out, with bastions that break apart shot by shot. One shot in the air at a time.
- **Orbit**: you circle a planet while aliens spiral out of the centre and lunge at you.
- **Comet Storm**: comets fall toward your colony world and split when shot. Every one that gets past damages the colony.
- **Breach**: the grid tears open. The walls slide back, you fly anywhere and aim anywhere, and hunters pour in from the edges. Grab the shards they drop to raise your multiplier, and last until the breach seals.
- **Bonus Gauntlet**: nothing fires back. Hit all 40 for a 10,000 bonus.
- **Boss**: the Hive Queen, the Leviathan or the Citadel. At half health each one tears the grid and the fight goes free-flight.

**OVERDRIVE**, on the title screen, is an endless Breach with its own high-score table.

In free flight (Breach, OVERDRIVE and boss finales): move with the left stick or WASD, aim with the right stick, arrow keys or mouse. Or just hold fire and the ship picks its own targets, a little slower.

Your ship can move left, right, and up and down within the lower part of the screen.

Power-ups are scarce and temporary:

- **T / W**: TWIN and WIDE shot for 18 seconds. WIDE needs TWIN first, and dying resets you to a single shot.
- **C**: TRACTOR beam. Enemies caught in it become wingmen (up to 3) that fire alongside you until they're shot down or you die.
- **F**: TIME FREEZE stops every enemy and bullet for 4 seconds.
- **S**: SHIELD, **N**: NOVA smart bomb, **H**: HYPERWARP (skip two stages).

Carriers and saucers always drop one. Scores are fixed values, as on the old machines, except in free flight, where shards raise a multiplier. Operator Setup > Rules > RAPID brings back rapid fire and the kill-chain multiplier.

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
| Pause menu | Up / Down, Enter (Esc quits to the title) | D-pad / stick, A |
| Close the game | Esc on the title, or QUIT | QUIT on the title |

Controllers rumble on hits and explosions when the pad supports it.

## Operator setup (hidden)

Hold **Back + Start** for 3 seconds, or press **F2** / **F9**. Opening it ends any game in progress. From there you can set:

- lives, bonus-life thresholds, difficulty, enemy speed, enemy fire rate and power-up drops
- Hyperwarp, continues per game (2 by default, 0 to 9), free play or coin mode, start stage and attract-mode sound
- volumes, CRT effect, fullscreen and the FPS counter (also Ctrl+Shift+F)

It also has a sound test, an input test and bookkeeping counters, and it can reset high scores or restore defaults.

**Updates**, on the title screen (or Software Update in the operator menu), checks GitHub for a newer version, but only when you open it. It downloads the file for how you installed the game, checks it against the release's `SHA256SUMS` list, installs it and restarts. Builds from source and Mac apps run from the disk image get a link to the download page instead. Nothing is sent except the request itself. Settings and scores are saved in `~/.local/share/starhive/`.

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
