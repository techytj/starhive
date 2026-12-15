# STARHIVE

A neon arcade shoot 'em up written in Rust. Every sprite, sound and music track is generated in code when the game starts. There are no image or audio files.

## Stages

Five stage types rotate through each run:

- **Swarm**: aliens fly in on curved paths, settle into a breathing formation, then peel off to dive at you. Armoured wardens bring escorts.
- **Siege**: a marching block that speeds up as it thins out, destructible crystal bunkers, a saucer raider, and kamikaze divers in later cycles.
- **Orbit**: you circle a planet while aliens spiral out of the centre and lunge at you.
- **Bonus Gauntlet**: nothing fires back. Shoot as many fly-throughs as you can. Hit all 40 for a 10,000 bonus.
- **Hive Queen**: a boss with rotating armour plates, turret pods and bullet patterns.

Throughout the run you'll find weapon power-ups, a kill-chain multiplier (up to x8), the NOVA smart bomb, and HYPERWARP capsules that skip you two stages for a bonus.

## Controls

| Action | Keyboard | Controller |
|---|---|---|
| Move | Arrows / A D | Left stick / D-pad |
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
- volumes, CRT effect and fullscreen

It also has a sound test, an input test and bookkeeping counters, and it can reset high scores or restore defaults. Settings and scores are saved in `~/.local/share/starhive/`.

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
