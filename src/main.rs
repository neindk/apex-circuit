//! Apex Circuit — an original single-player 3D arcade racer built with Rust and Bevy.

mod audio;
mod camera;
mod car;
mod race;
mod track;
mod ui;
mod util;
mod weather;
mod world;

use bevy::asset::embedded_asset;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::{WindowResizeConstraints, WindowResolution};

use crate::race::{GameState, Paused, RaceState, RestartRace, SfxEvent};
use crate::track::{NitrousBottles, Track};
use crate::weather::Weather;

fn main() {
    let auto_race = std::env::var("APEX_START")
        .map(|v| v == "Racing")
        .unwrap_or(false);

    let track = Track::new();
    let bottles = NitrousBottles::new(track.bottle_spawns.len());
    let weather = Weather::new(&track);
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Apex Circuit".into(),
            resolution: WindowResolution::new(1280, 720),
            resize_constraints: WindowResizeConstraints {
                min_width: 1024.0,
                min_height: 576.0,
                ..default()
            },
            resizable: true,
            ..default()
        }),
        ..default()
    }));

    // Everything else is procedural; only the fonts are external files, and
    // they are embedded so the game ships as a single self-contained binary.
    embedded_asset!(app, "fonts/RussoOne-Regular.ttf");
    embedded_asset!(app, "fonts/ChakraPetch-SemiBold.ttf");
    embedded_asset!(app, "fonts/ChakraPetch-Bold.ttf");

    app.insert_resource(ClearColor(Color::srgb(0.04, 0.035, 0.11)))
        .insert_resource(track)
        .insert_resource(bottles)
        .insert_resource(weather)
        .insert_resource(Time::<Fixed>::from_hz(120.0))
        .insert_state(if auto_race {
            GameState::Racing
        } else {
            GameState::Menu
        })
        .init_resource::<RaceState>()
        .init_resource::<Paused>()
        .init_resource::<car::Autopilot>()
        .init_resource::<audio::AudioMuted>()
        .init_resource::<camera::CameraView>()
        .init_resource::<camera::CameraRig>()
        .add_message::<RestartRace>()
        .add_message::<SfxEvent>()
        .add_systems(
            Startup,
            (
                world::setup_world,
                weather::setup_weather_visuals,
                car::spawn_vehicles,
                camera::setup_camera,
                audio::setup_audio,
            ),
        )
        // Resetting the grid on entering the menu keeps the showreel backdrop tidy.
        .add_systems(OnEnter(GameState::Menu), race::reset_race_on_enter)
        .add_systems(OnEnter(GameState::Racing), race::reset_race_on_enter)
        .add_systems(
            FixedUpdate,
            (
                race::tick_race_clock,
                weather::tick_weather,
                car::vehicle_physics,
                race::update_standings_and_finish,
            )
                .chain()
                .run_if(in_state(GameState::Racing)),
        )
        .add_systems(
            Update,
            (
                car::sync_car_transforms,
                car::sync_wheels,
                car::sync_flames,
                car::sync_exhausts,
                world::sync_bottles,
                world::animate_bottles,
                weather::sync_puddle_visibility,
                weather::animate_rain,
                camera::update_camera,
                audio::update_audio,
                audio::play_sfx,
                race::handle_restart,
            ),
        );

    ui::register_ui_systems(&mut app);
    debug_tools::register(&mut app);

    app.run();
}

/// Optional automation hooks used for smoke tests and screenshots.
/// They are dormant unless one of the `APEX_*` environment variables is set.
mod debug_tools {
    use super::*;

    #[derive(Resource, Default)]
    struct DebugState {
        frame: u64,
        shot_frame: Option<u64>,
        shot_race_time: Option<f32>,
        shot_on_finish: bool,
        quit_frame: Option<u64>,
        quit_on_finish: bool,
        finish_wait: u32,
        shot_frame_taken: Option<u64>,
        shot_path: String,
        hold: Vec<KeyCode>,
        shot_done: bool,
    }

    pub fn register(app: &mut App) {
        if std::env::var("APEX_AUTOPILOT").is_ok() {
            app.world_mut().resource_mut::<car::Autopilot>().0 = true;
        }
        if let Ok(view) = std::env::var("APEX_CAMERA") {
            let view = match view.to_ascii_lowercase().as_str() {
                "close" => camera::CameraView::Close,
                "first" | "firstperson" | "first-person" => camera::CameraView::FirstPerson,
                _ => camera::CameraView::Chase,
            };
            *app.world_mut().resource_mut::<camera::CameraView>() = view;
        }
        if let Ok(laps) = std::env::var("APEX_LAPS")
            && let Ok(laps) = laps.parse::<u32>()
            && laps > 0
        {
            app.world_mut().resource_mut::<RaceState>().total_laps = laps;
        }
        if let Ok(raw) = std::env::var("APEX_RAIN") {
            let at = raw.parse::<f32>().unwrap_or(5.0);
            app.world_mut()
                .resource_mut::<weather::Weather>()
                .force_rain_at(at);
        }
        if let Ok(speed) = std::env::var("APEX_SPEED")
            && let Ok(speed) = speed.parse::<f32>()
            && speed > 0.0
        {
            app.add_systems(Startup, move |mut time: ResMut<Time<Virtual>>| {
                time.set_relative_speed(speed);
            });
        }

        let shot_race_time = std::env::var("APEX_SHOT_RACE_TIME")
            .ok()
            .and_then(|v| v.parse::<f32>().ok());
        let shot_on_finish = std::env::var("APEX_SHOT_ON_FINISH").is_ok();
        let quit_on_finish = std::env::var("APEX_QUIT_ON_FINISH").is_ok();
        let shot_frame = std::env::var("APEX_SHOT_FRAME")
            .ok()
            .and_then(|v| v.parse::<u64>().ok());
        let shot_path = std::env::var("APEX_SHOT_PATH").unwrap_or_else(|_| {
            std::env::temp_dir()
                .join("apex-circuit-shot.png")
                .to_string_lossy()
                .into_owned()
        });
        let quit_frame = std::env::var("APEX_QUIT_FRAME")
            .ok()
            .and_then(|v| v.parse::<u64>().ok());
        let hold = std::env::var("APEX_HOLD")
            .unwrap_or_default()
            .split(',')
            .filter_map(|s| match s.trim().to_ascii_lowercase().as_str() {
                "w" | "up" => Some(KeyCode::KeyW),
                "s" | "down" => Some(KeyCode::KeyS),
                "a" | "left" => Some(KeyCode::KeyA),
                "d" | "right" => Some(KeyCode::KeyD),
                "shift" => Some(KeyCode::ShiftLeft),
                "space" => Some(KeyCode::Space),
                "c" => Some(KeyCode::KeyC),
                "r" => Some(KeyCode::KeyR),
                "esc" => Some(KeyCode::Escape),
                "enter" => Some(KeyCode::Enter),
                "q" => Some(KeyCode::KeyQ),
                _ => None,
            })
            .collect::<Vec<_>>();

        let log_race = std::env::var("APEX_LOG_RACE").is_ok();
        if shot_frame.is_some()
            || shot_race_time.is_some()
            || shot_on_finish
            || quit_on_finish
            || quit_frame.is_some()
            || !hold.is_empty()
            || log_race
        {
            app.insert_resource(DebugState {
                shot_frame,
                shot_race_time,
                shot_on_finish,
                quit_on_finish,
                quit_frame,
                shot_path,
                hold,
                ..default()
            })
            .add_systems(PreUpdate, debug_system.after(bevy::input::InputSystems));
        }
        if log_race {
            app.add_systems(Update, debug_log_race);
        }
    }

    fn debug_log_race(state: Res<DebugState>, race: Res<RaceState>, cars: Query<&car::Car>) {
        if !state.frame.is_multiple_of(90) {
            return;
        }
        let mut cars: Vec<&car::Car> = cars.iter().collect();
        cars.sort_by_key(|c| c.place);
        let summary: Vec<String> = cars
            .iter()
            .map(|c| {
                format!(
                    "{} P{} {:.0}km/h prog={:.1} lap={} idx={} pos=({:.0},{:.0}) {}",
                    c.name,
                    c.place,
                    c.speed * 3.6,
                    c.progress,
                    c.laps_done,
                    c.track_idx,
                    c.pos.x,
                    c.pos.z,
                    if c.offroad { "OFF" } else { "RD" }
                )
            })
            .collect();
        info!(
            "frame={} phase={:?} t={:.2} | {}",
            state.frame,
            race.phase,
            race.race_time,
            summary.join(" | ")
        );
    }

    fn debug_system(
        mut commands: Commands,
        mut state: ResMut<DebugState>,
        race: Res<RaceState>,
        mut keys: ResMut<ButtonInput<KeyCode>>,
        mut exit: MessageWriter<AppExit>,
    ) {
        if state.frame == 0 {
            for &key in &state.hold {
                keys.press(key);
            }
        }
        state.frame += 1;

        let mut take_shot = false;
        if !state.shot_done {
            if let Some(shot_frame) = state.shot_frame
                && state.frame >= shot_frame
            {
                take_shot = true;
            }
            if let Some(t) = state.shot_race_time
                && race.phase == race::RacePhase::Racing
                && race.race_time >= t
            {
                take_shot = true;
            }
            if state.shot_on_finish && race.phase == race::RacePhase::Finished {
                take_shot = true;
            }
        }
        if take_shot {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(state.shot_path.clone()));
            state.shot_done = true;
            state.shot_frame_taken = Some(state.frame);
        }

        if state.quit_on_finish && race.phase == race::RacePhase::Finished {
            state.finish_wait += 1;
            if state.finish_wait > 16 {
                exit.write(AppExit::Success);
            }
        }

        let quit_at = state.quit_frame.or_else(|| {
            if state.quit_on_finish {
                None
            } else {
                state.shot_frame_taken.map(|f| f + 20)
            }
        });
        if let Some(quit_at) = quit_at
            && state.frame >= quit_at
        {
            exit.write(AppExit::Success);
        }
    }
}
