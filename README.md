# Apex Circuit

An original single-player 3D arcade racing game written in **Rust** with **Bevy 0.20**.
Six cars, three laps, one sunset: start last on the grid, drift through the corners, burn nitro on the straights and chase down five AI rivals.

![Apex Circuit menu](docs/screenshots/menu.png)

> **Note on the name:** this is an original arcade racer *inspired by* games like Asphalt Legends. It is not affiliated with or endorsed by Gameloft, and contains no assets, names, cars, tracks or music from the Asphalt franchise. The working project folder is called `asphalt-legend`, while the game itself is titled **Apex Circuit**.

| Countdown | Racing |
| --- | --- |
| ![Countdown](docs/screenshots/countdown.png) | ![Racing](docs/screenshots/race.png) |

| Nitro boost | Results |
| --- | --- |
| ![Nitro](docs/screenshots/nitro.png) | ![Results](docs/screenshots/results.png) |

---

## Why Bevy?

The brief was: Rust, a 3D engine, Mac + Windows, single-player, PC only.

| Option | Pros | Cons |
| --- | --- | --- |
| **Bevy 0.20 (chosen)** | Native Rust ECS and engine; excellent Metal (macOS) and DX12/Vulkan (Windows) support through `wgpu`; built-in PBR, HDR, bloom, fog, cascaded shadows, UI, audio; permissive MIT/Apache-2.0 licence; one `cargo` workflow for development and release; huge and active ecosystem | Code-first, so there is no scene editor; APIs still evolve between releases |
| Fyrox | Rust engine with an actual scene editor; good for editor-driven 3D projects | Smaller ecosystem; 3D features and macOS support are less mature than Bevy's renderer |
| Godot 4 + `gdext` | Very mature editor and 3D feature set; good cross-platform export | Engine is C++; Rust is used as a scripting extension via GDExtension, adding build/export complexity |

Bevy gives us a pure-Rust, single-command build and first-class Metal/DX12 rendering. The game is deliberately built **without external 3D models, textures or audio** — the circuit, cars, scenery, sky, music and sound effects are all generated in code, so the repository stays small and reproducible. Only two OFL-licensed font families (three TTF files) are external files, and those are compiled into the executable.

---

## Features

- **Procedural sunset coast circuit** — a ~1 km closed circuit resampled from a Catmull-Rom spline, with kerbs, lane markings, a checkered start/finish gantry, neon-lit barriers, overhead gates, grandstands, trees, blossom trees, rocks, rolling hills, distant mountains, a gradient sky dome and a glowing low sun. Everything is generated at startup.
- **Arcade driving model** — 120 Hz fixed-step physics with acceleration, braking/reverse, speed-sensitive steering, handbrake drifting, lateral grip loss, body roll/pitch and collision response.
- **Nitro, drift charging and boost pads** — hold `Shift` to burn nitro (top speed rises from ~238 km/h to ~320 km/h); drifting and driving over glowing cyan pads recharge it. Four pads are placed around the lap.
- **Five AI rivals** — VIPER, BLAZE, NOVA, GHOST and TITAN. Each has its own top speed, cornering grip, racing-line bias and aggression. They plan corner speeds from upcoming curvature, avoid other cars, use nitro on straights, recover if beached, and a gentle rubber band keeps the pack close.
- **Full race loop** — animated main menu over a live 3D showreel, 3-2-1-GO countdown with beeps, 3-lap race, live standings, lap banners (`LAP 2 / 3`, `FINAL LAP`), finish results table with gaps/lap times, race-again and main-menu actions.
- **Complete HUD** — position, lap counter, race clock, current/best/last lap, 3-digit speedometer, nitro bar with state hints, dotted mini-map with live car markers, controls strip, pause overlay and results screen.
- **Procedural audio** — an original 8-bar synthwave loop (112 BPM, A minor), a looping engine whose pitch follows speed/revs, and 11 sound effects (countdown, GO, lap, final lap, finish, win, nitro, boost pad, crash, UI click/back). Every sound is synthesised into in-memory WAVs at startup.
- **Self-contained binary** — fonts are embedded with `embedded_asset!`, so the release executable needs no asset folder next to it.
- **Camera options** — press `C` to switch between the standard chase camera and a tighter close chase camera. Both have speed/boost FOV changes and impact/off-road shake.

---

## Controls

| Action | Keys |
| --- | --- |
| Accelerate | `W` or `↑` |
| Brake / Reverse | `S` or `↓` |
| Steer | `A` / `D` or `←` / `→` |
| Handbrake drift | `Space` |
| Nitro boost | `Left Shift` or `Right Shift` |
| Toggle chase camera | `C` |
| Reset car to the track | `R` (while driving) |
| Pause / resume | `Esc` |
| Mute / unmute all audio | `M` |
| Start race / restart / confirm | `Enter`, or click the buttons |
| Main menu from results | `Esc` |
| In pause menu | `Esc` resume, `R` restart, `Q` main menu |
| Quit from main menu | `Esc` or the Quit button |

Gamepads are not required; the game is keyboard + mouse only.

---

## Running the game

### Requirements

- Rust **1.97.1 or newer** (the project uses edition 2024; Bevy 0.20.1 requires Rust 1.97.1)
- A GPU with Metal (macOS) or DX12/Vulkan (Windows)
- An audio output device (the game still runs without one)

### macOS

```bash
cargo run --release
```

Tested on macOS 27.3.1 (Apple Silicon, Metal backend). The first build compiles Bevy and takes a few minutes; subsequent builds are fast.

### Windows

Install Rust with the MSVC toolchain (plus Visual Studio Build Tools with the "Desktop development with C++" workload), then from the project folder:

```powershell
rustup default stable-x86_64-pc-windows-msvc
cargo run --release
```

Bevy selects DirectX 12 or Vulkan automatically through `wgpu`. No additional SDKs or engine installs are needed.

### Release binary

`cargo build --release` produces a single self-contained executable:

- macOS: `target/release/asphalt-legend`
- Windows: `target\release\asphalt-legend.exe`

Because all geometry, audio and fonts are generated or embedded, you can copy just that executable anywhere and run it. The helper scripts below package it into a zip:

```bash
./scripts/package-macos.sh          # -> dist/apex-circuit-macos-<arch>.zip
```

```powershell
./scripts/package-windows.ps1       # -> dist\apex-circuit-windows-x64.zip
```

A pre-built macOS (Apple Silicon) archive is included at `dist/apex-circuit-macos-arm64.zip` from the development machine.

GitHub Actions (`.github/workflows/build.yml`) runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` on every push and pull request, packages the macOS and Windows release archives as downloadable artifacts, and attaches both zips to a GitHub Release when a tag is pushed (for example `git tag v0.1.0 && git push origin v0.1.0`).

---

## How to play well

1. **Stay on the asphalt.** Crossing the white line / kerbs onto the run-off area drops your top speed drastically and makes the car slide. The neon barriers are solid — scraping them kills momentum.
2. **Drift to earn nitro.** Tap `Space` while steering into a corner; the rear steps out, your lateral slip charges the nitro bar, and you can keep the throttle pinned. Release the handbrake to regain grip.
3. **Use nitro on straights.** `Shift` gives a large acceleration and top-speed boost (with bigger flames, wider FOV and camera shake). Don't waste it mid-corner.
4. **Aim for the glowing cyan pads.** Each one grants +30% nitro and a ~1.5 s boost. They are placed on the four straightest sections of the lap.
5. **You start last.** The rubber band slows a rival that gets more than ~60 m ahead and helps one that falls far behind, so the pack stays close and overtakes are always possible.

---

## Project layout

| File | Purpose |
| --- | --- |
| `src/main.rs` | App setup, states, schedule wiring, embedded fonts, QA automation hooks |
| `src/track.rs` | Spline circuit math, arc-length resampling, track frames, curvature, racing line, boost pads, grid slots; unit tests |
| `src/world.rs` | Procedural world: sky dome, sun, lighting, road/markings/kerbs/barriers/boost-pad meshes, gates, gantry, grandstands, trees, rocks, hills, mountains |
| `src/car.rs` | Car model, fixed-step arcade physics, nitro/drift/boost-pad logic, AI driver, collisions, visual sync; unit tests |
| `src/race.rs` | App states, countdown/clock, standings, finish detection, restart logic, formatting helpers |
| `src/camera.rs` | Menu showreel camera, chase/close race cameras, FOV and shake |
| `src/audio.rs` | WAV encoder, synthwave loop, engine loop, SFX synthesis, playback/mute/ducking systems; unit tests |
| `src/ui.rs` | Main menu, HUD, mini-map, pause overlay, results overlay, buttons and hotkeys |
| `src/util.rs` | Deterministic RNG, colour helpers, custom vertex-coloured mesh builder |
| `src/fonts/` | Embedded OFL fonts (Russo One, Chakra Petch) |
| `licenses/` | SIL Open Font License texts for the fonts |

---

## Tests and verification

```bash
cargo test
```

Seven unit tests cover:

- circuit length, uniform spacing, start direction, no self-overlap and boost pad placement
- starting grid slots behind the line
- car acceleration to top speed, right-turn steering response, braking then reversing
- generated synthwave loop and WAV validity, engine loop generation

The game was also smoke-tested end-to-end on macOS using its built-in automation hooks: menu → countdown → race start, manual throttle + nitro, a full 3-lap race driven by the AI autopilot, lap banner, pause overlay, finish detection, results table and screenshot capture of every screen. A typical autopilot race finishes in about 60 seconds with all six cars within a few seconds of each other (fastest lap ≈ 18.75 s, winning time ≈ 57.5 s).

### QA automation hooks (optional, environment variables)

These are dormant unless set and are only used for smoke tests and screenshots:

| Variable | Effect |
| --- | --- |
| `APEX_START=Racing` | Skip the menu and start in a race |
| `APEX_AUTOPILOT=1` | Drive the player's car with the AI brain |
| `APEX_SPEED=4` | Virtual time multiplier for faster end-to-end tests |
| `APEX_HOLD=w,shift` | Hold keys from frame 0 (`w,a,s,d,shift,space,c,r,esc,enter,q`) |
| `APEX_LOG_RACE=1` | Log speed/progress/lap/position for all cars every 90 frames |
| `APEX_SHOT_FRAME=140` | Take a screenshot at a frame number |
| `APEX_SHOT_RACE_TIME=13.5` | Take a screenshot at a race-clock time |
| `APEX_SHOT_ON_FINISH=1` | Take a screenshot when the results screen appears |
| `APEX_SHOT_PATH=/path/file.png` | Screenshot destination |
| `APEX_QUIT_FRAME=160` | Exit at a frame number |
| `APEX_QUIT_ON_FINISH=1` | Exit shortly after the results screen appears |

Example: `APEX_START=Racing APEX_AUTOPILOT=1 APEX_SPEED=4 APEX_SHOT_ON_FINISH=1 APEX_SHOT_PATH=finish.png APEX_QUIT_ON_FINISH=1 cargo run --release`

---

## What this is — and what would come next

This is a complete, playable **vertical slice**: one polished circuit, one car (the cyan "YOU" machine), five rivals, three laps and a full menu → race → results loop. It is not a full live-service racing game. If you want to grow it toward the scope of a commercial arcade racer, the natural next steps are:

- **Content:** 3–6 more circuits (the spline-based track generator makes new layouts cheap), additional player cars with different handling stats, liveries and a garage/selection screen
- **Progression:** championships/career events, star objectives, upgrades and currency; persistent save file
- **Difficulty:** selectable Rookie/Pro/Legend AI tuning and assist toggles
- **Presentation:** custom low-poly or licensed 3D car/track models, animated crowd, particle effects (tyre smoke, sparks, speed lines), replay/photo mode
- **Input & settings:** gamepad support, remapping, volume sliders, graphics quality and resolution options, fullscreen toggle
- **Audio:** richer procedural engine layers per car and a longer adaptive soundtrack
- **Online (not in the current single-player scope):** leaderboards, ghosts, then multiplayer with a dedicated server or rollback netcode

---

## Licences

- Game code and procedural assets: written for this project.
- **Russo One** and **Chakra Petch** fonts: SIL Open Font License 1.1 — see `licenses/`.
- Bevy and its dependencies: MIT / Apache-2.0 (see their respective crates).
- This project is not affiliated with Gameloft or the Asphalt franchise.
