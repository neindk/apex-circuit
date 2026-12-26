//! High-level race flow: app states, countdown, timers, standings and restarts.

use bevy::prelude::*;

use crate::car::Car;
use crate::track::{NitrousBottles, Track};
use crate::weather::Weather;

/// Default race distance when nothing else has been selected.
pub const DEFAULT_LAPS: u32 = 3;

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GameState {
    #[default]
    Menu,
    Racing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RacePhase {
    #[default]
    Countdown,
    Racing,
    Finished,
}

#[derive(Resource, Debug)]
pub struct RaceState {
    /// Selected race distance (1, 3, 5 or 10 laps).
    pub total_laps: u32,
    pub phase: RacePhase,
    pub countdown: f32,
    pub last_count: i32,
    pub race_time: f32,
    pub go_timer: f32,
    pub banner_text: String,
    pub banner_timer: f32,
    pub finish_position: Option<usize>,
    /// Camera shake impulse, decays over time.
    pub shake: f32,
    /// When true the chase camera jumps straight to its ideal position.
    pub snap_camera: bool,
}

impl Default for RaceState {
    fn default() -> Self {
        Self {
            total_laps: DEFAULT_LAPS,
            phase: RacePhase::Countdown,
            countdown: 3.0,
            last_count: 4,
            race_time: 0.0,
            go_timer: 0.0,
            banner_text: String::new(),
            banner_timer: 0.0,
            finish_position: None,
            shake: 0.0,
            snap_camera: true,
        }
    }
}

#[derive(Resource, Default, Debug)]
pub struct Paused(pub bool);

/// Written by UI actions and keyboard shortcuts to restart the current race.
#[derive(Message, Debug)]
pub struct RestartRace;

#[derive(Message, Clone, Copy, Debug)]
pub enum SfxEvent {
    Countdown,
    Go,
    Lap,
    FinalLap,
    Finish,
    Win,
    Boost,
    Bottle,
    Crash,
    UiClick,
    UiBack,
}

/// Put every car back on the grid and reset all race timers.
pub fn reset_all(
    track: &Track,
    cars: &mut Query<&mut Car>,
    race: &mut RaceState,
    paused: &mut Paused,
    bottles: &mut NitrousBottles,
    weather: &mut Weather,
) {
    let laps = race.total_laps.max(1);
    for mut car in cars.iter_mut() {
        car.reset_to_grid(track);
    }
    *race = RaceState {
        total_laps: laps,
        ..default()
    };
    paused.0 = false;
    bottles.reset(track.bottle_spawns.len());
    weather.reset(laps);
}

pub fn reset_race_on_enter(
    track: Res<Track>,
    mut cars: Query<&mut Car>,
    mut race: ResMut<RaceState>,
    mut paused: ResMut<Paused>,
    mut bottles: ResMut<NitrousBottles>,
    mut weather: ResMut<Weather>,
) {
    reset_all(
        &track,
        &mut cars,
        &mut race,
        &mut paused,
        &mut bottles,
        &mut weather,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn handle_restart(
    mut messages: MessageReader<RestartRace>,
    track: Res<Track>,
    mut cars: Query<&mut Car>,
    mut race: ResMut<RaceState>,
    mut paused: ResMut<Paused>,
    mut bottles: ResMut<NitrousBottles>,
    mut weather: ResMut<Weather>,
    mut sfx: MessageWriter<SfxEvent>,
) {
    let mut requested = false;
    for _ in messages.read() {
        requested = true;
    }
    if requested {
        reset_all(
            &track,
            &mut cars,
            &mut race,
            &mut paused,
            &mut bottles,
            &mut weather,
        );
        sfx.write(SfxEvent::UiClick);
    }
}

/// Runs first in the fixed-step chain: advances countdown and race timers.
pub fn tick_race_clock(
    mut race: ResMut<RaceState>,
    paused: Res<Paused>,
    mut sfx: MessageWriter<SfxEvent>,
    time: Res<Time<Fixed>>,
) {
    if paused.0 {
        return;
    }
    let dt = time.delta_secs();
    match race.phase {
        RacePhase::Countdown => {
            race.countdown -= dt;
            let c = race.countdown.ceil() as i32;
            if c != race.last_count {
                race.last_count = c;
                if c >= 1 {
                    sfx.write(SfxEvent::Countdown);
                }
            }
            if race.countdown <= 0.0 {
                race.countdown = 0.0;
                race.phase = RacePhase::Racing;
                race.last_count = 0;
                race.race_time = 0.0;
                race.go_timer = 1.1;
                sfx.write(SfxEvent::Go);
            }
        }
        RacePhase::Racing => {
            race.race_time += dt;
            race.go_timer = (race.go_timer - dt).max(0.0);
            race.banner_timer = (race.banner_timer - dt).max(0.0);
        }
        RacePhase::Finished => {}
    }
}

/// Runs last in the fixed-step chain: sorts cars into finishing order and
/// ends the race once the player has completed all laps.
pub fn update_standings_and_finish(
    mut cars: Query<&mut Car>,
    mut race: ResMut<RaceState>,
    paused: Res<Paused>,
    mut sfx: MessageWriter<SfxEvent>,
) {
    if paused.0 || race.phase != RacePhase::Racing {
        return;
    }

    let mut cars: Vec<Mut<Car>> = cars.iter_mut().collect();
    // Order: finished cars by finish time, then unfinished cars by progress.
    let mut order: Vec<usize> = (0..cars.len()).collect();
    order.sort_by(|&a, &b| {
        let ca = &cars[a];
        let cb = &cars[b];
        match (ca.finished, cb.finished) {
            (true, true) => ca
                .finish_time
                .partial_cmp(&cb.finish_time)
                .unwrap_or(std::cmp::Ordering::Equal),
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            (false, false) => cb
                .progress
                .partial_cmp(&ca.progress)
                .unwrap_or(std::cmp::Ordering::Equal),
        }
    });
    for (rank, &i) in order.iter().enumerate() {
        cars[i].place = rank + 1;
    }

    let Some(player) = cars.iter().find(|c| c.is_player) else {
        return;
    };
    if player.finished {
        let place = player.place;
        race.phase = RacePhase::Finished;
        race.finish_position = Some(place);
        race.banner_timer = 0.0;
        race.go_timer = 0.0;
        sfx.write(if place == 1 {
            SfxEvent::Win
        } else {
            SfxEvent::Finish
        });
    }
}

/// Formats seconds as `MM:SS.CC`.
pub fn fmt_time(seconds: f32) -> String {
    let t = seconds.max(0.0);
    let minutes = (t / 60.0).floor() as u32;
    let secs = t - minutes as f32 * 60.0;
    let whole = secs.floor() as u32;
    let centis = ((secs - whole as f32) * 100.0).floor() as u32;
    format!("{minutes:02}:{whole:02}.{centis:02}")
}

/// Returns the ordinal suffix for a finishing position (`1` -> `ST`, `2` -> `ND`, ...).
pub fn ordinal(n: usize) -> &'static str {
    match n {
        1 => "ST",
        2 => "ND",
        3 => "RD",
        _ => "TH",
    }
}
