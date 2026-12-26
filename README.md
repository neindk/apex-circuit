# Apex Circuit

An original single-player 3D arcade racing game written in **Rust** with **Bevy 0.20**.
Six cars, one sunset, and your choice of **1, 3, 5 or 10 laps**: start last on the grid, grab nitrous bottles, drift through the corners, burn nitro on the straights and chase down five AI rivals — and in longer races, watch for rain showers that leave slippery puddles on the road.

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
- **Nitro, nitrous bottles and low-fuel rules** — hold `Shift` with at least 20% nitro to light a boost that burns for up to 5 seconds (top speed rises from ~238 km/h to ~320 km/h). Below 20% activation is locked out (the left-side bar marks that 0–20% zone); the display flashes red below 20%, stays solid red at ≤10%, and the exhaust flames shrink away from 10% down to 0%. Exhaust pipes and flames also turn red during the final 1.5 seconds. The bar refills automatically in 15 seconds (faster while drifting).
- **Nitrous bottles** — instead of boost pads, four glowing 3D bottles sit on the straightest parts of the lap. Blue bottles refill 40% of the tank (2 seconds of boost); about 1 in 3 bottles is a rare yellow one that refills the tank completely. Collected bottles disappear and respawn (with freshly rolled kinds) at the start of every lap.
- **Selectable race distance with rain and puddles** — pressing Start opens a 1 / 3 / 5 / 10-lap chooser. Races of 5 or 10 laps have a chance to bring rain for 20 seconds; rain streaks fall around the car, puddles form on the road, and driving through a puddle cuts lateral grip so the car slides. Puddles stay wet for the rest of the race, while a HUD chip shows the rain timer or wet-track warning.
- **Five AI rivals** — VIPER, BLAZE, NOVA, GHOST and TITAN. Each has its own top speed, cornering grip, racing-line bias and aggression. They plan corner speeds from upcoming curvature, avoid other cars, use nitro on straights, recover if beached, and a gentle rubber band keeps the pack close.
- **Full race loop** — animated main menu over a live 3D showreel, distance selector, 3-2-1-GO countdown with beeps, 1/3/5/10-lap races, live standings, lap banners (`LAP 2 / 5`, `FINAL LAP`), finish results table with gaps/lap times, race-again and main-menu actions.
- **Complete HUD** — position, lap counter, race clock, current/best/last lap, 3-digit speedometer, left-side nitrous bar with a 20% lock zone, boost timer, flashing low-nitro warning and state hints, weather chip, dotted mini-map with live car markers, controls strip, pause overlay and results screen.
- **Procedural audio** — an original 8-bar synthwave loop (112 BPM, A minor), a looping engine whose pitch follows speed/revs, and 11 sound effects (countdown, GO, lap, final lap, finish, win, nitro, nitrous bottle, crash, UI click/back). Every sound is synthesised into in-memory WAVs at startup.
- **Self-contained binary** — fonts are embedded with `embedded_asset!`, so the release executable needs no asset folder next to it.
- **Camera options** — press `C` to cycle through the standard chase camera, a tighter close chase camera and a first-person hood view. The chase views pull back, rise and widen FOV as speed and nitro build, while the first-person view sits above the nose, follows the chassis roll/pitch and widens FOV with speed and boost; all three have impact/off-road shake.

---

## Controls

| Action | Keys |
| --- | --- |
| Accelerate | `W` or `↑` |
| Brake / Reverse | `S` or `↓` |
| Steer | `A` / `D` or `←` / `→` |
| Handbrake drift | `Space` |
| Nitro boost (needs at least 20% charge; 5 s at full) | `Left Shift` or `Right Shift` |
| Cycle camera (chase / close / first person) | `C` |
| Reset car to the track | `R` (while driving) |
| Pause / resume | `Esc` |
| Mute / unmute all audio | `M` |
| Open distance menu / confirm | `Enter` or `Space`, or click the buttons |
| Choose 1 / 3 / 5 / 10 laps (in distance menu) | `1` / `3` / `5` / `0`, or click the laps button |
| Back from distance menu | `Esc` |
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
2. **Let nitro refill.** The nitrous bar refills automatically in 15 seconds; drifting with `Space` speeds it up. Grabbing a blue bottle adds 40% (2 seconds of boost), while a rare yellow bottle (about 1 in 3) fills it completely. Collected bottles come back at the start of every lap.
3. **Use nitro on straights.** You need at least 20% charge to light it: hold `Shift` when the bar is at or above the 20% mark. Once lit, a full tank burns for 5 seconds and the boost is never cut short, even as the bar drops below 20% (where the display flashes red) and 10% (solid red, flames shrinking to nothing at 0%). Exhaust pipes and flames turn red during the final 1.5 seconds. Don't waste it mid-corner.
4. **Read the sky in longer races.** 5- and 10-lap races can bring a 20-second rain shower. Puddles appear on the road and cut your lateral grip — the wet patches stay slippery for the rest of the race, so avoid them or be ready to catch the slide.
5. **You start last.** The rubber band slows a rival that gets more than ~60 m ahead and helps one that falls far behind, so the pack stays close and overtakes are always possible.

---

## Project layout

| File | Purpose |
| --- | --- |
| `src/main.rs` | App setup, states, schedule wiring, embedded fonts, QA automation hooks |
| `src/track.rs` | Spline circuit math, arc-length resampling, track frames, curvature, racing line, nitrous bottle spawns, grid slots; unit tests |
| `src/world.rs` | Procedural world: sky dome, sun, lighting, road/markings/kerbs/barriers meshes, spinning nitrous bottle visuals, gates, gantry, grandstands, trees, rocks, hills, mountains |
| `src/car.rs` | Car model, fixed-step arcade physics, nitro/drift/bottle pickup/puddle-grip logic, AI driver, collisions, visual sync; unit tests |
| `src/weather.rs` | Rain scheduling and chance, puddles and slick-road data, rain-streak and puddle visuals, weather HUD state; unit tests |
| `src/race.rs` | App states, selected lap count, countdown/clock, standings, finish detection, restart logic, formatting helpers |
| `src/camera.rs` | Menu showreel camera, chase/close/first-person race cameras, FOV and shake |
| `src/audio.rs` | WAV encoder, synthwave loop, engine loop, SFX synthesis, playback/mute/ducking systems; unit tests |
| `src/ui.rs` | Main menu, lap-distance selector, HUD with nitrous and weather widgets, mini-map, pause overlay, results overlay, buttons and hotkeys |
| `src/util.rs` | Deterministic RNG, colour helpers, custom vertex-coloured mesh builder |
| `src/fonts/` | Embedded OFL fonts (Russo One, Chakra Petch) |
| `licenses/` | SIL Open Font License texts for the fonts |

---

## Tests and verification

```bash
cargo test
```

Fifteen unit tests cover:

- circuit length, uniform spacing, start direction, no self-overlap and bottle spawn placement
- starting grid slots behind the line
- car acceleration to top speed, right-turn steering response, braking then reversing
- the 5-second nitro burn, its red-exhaust ending warning and the 15-second refill
- the 20% activation lock-out, uninterrupted burn below 20% and shrinking flames below 10%
- blue and yellow bottle refills, deactivation, respawn and the 1-in-3 yellow chance
- puddle slipperiness and puddle ellipse containment
- dry short races, rain probability/duration in long races and lingering wet puddles
- generated synthwave loop and WAV validity, engine loop generation

The game was also smoke-tested end-to-end on macOS using its built-in automation hooks: menu → distance selector → countdown → race start, manual throttle + nitro, full multi-lap races driven by the AI autopilot, rain and slippery puddles, lap banners, pause overlay, finish detection, results table and screenshot capture of every screen. A typical autopilot 3-lap race finishes in about 60 seconds with all six cars within a few seconds of each other (fastest lap ≈ 18.75 s, winning time ≈ 57.5 s).

### QA automation hooks (optional, environment variables)

These are dormant unless set and are only used for smoke tests and screenshots:

| Variable | Effect |
| --- | --- |
| `APEX_START=Racing` | Skip the menu and start in a race |
| `APEX_AUTOPILOT=1` | Drive the player's car with the AI brain |
| `APEX_SPEED=4` | Virtual time multiplier for faster end-to-end tests |
| `APEX_CAMERA=first` | Start in a camera view (`chase`, `close` or `first`) |
| `APEX_LAPS=5` | Preselect the race distance in laps (1, 3, 5 or 10) |
| `APEX_RAIN=5` | Force a rain shower at race-clock time 5 s (QA override) |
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

This is a complete, playable **vertical slice**: one polished circuit, one car (the cyan "YOU" machine), five rivals, selectable 1/3/5/10-lap races, weather and a full menu → race → results loop. It is not a full live-service racing game. If you want to grow it toward the scope of a commercial arcade racer, the natural next steps are:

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
