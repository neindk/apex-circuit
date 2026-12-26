//! Race weather: scheduled rain showers for longer races, slippery puddles,
//! falling rain streaks and the matching HUD timing.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;

use crate::car::Car;
use crate::race::{Paused, RacePhase, RaceState};
use crate::track::{HALF_WIDTH, Track};
use crate::util::Rng32;

/// Only races of at least this many laps can get a rain shower.
pub const RAIN_MIN_LAPS: u32 = 5;
/// Rain lasts for this many seconds once it starts.
pub const RAIN_DURATION: f32 = 20.0;
/// Number of puddle spots scattered around the circuit.
pub const PUDDLE_COUNT: usize = 12;
const RAIN_STREAKS: usize = 140;
const RAIN_HEIGHT: f32 = 16.0;

/// Rain probability for a race of `laps` laps. Short races stay dry.
pub fn rain_chance_for(laps: u32) -> f32 {
    if laps >= 10 {
        0.85
    } else if laps >= RAIN_MIN_LAPS {
        0.60
    } else {
        0.0
    }
}

/// A water puddle spot on the road. Wet puddles make the car slide.
#[derive(Clone, Copy, Debug)]
pub struct PuddleSpot {
    pub sample: usize,
    pub lateral: f32,
    pub half_len: f32,
    pub half_width: f32,
}

impl PuddleSpot {
    /// Whether a world position lies inside this puddle's ellipse.
    pub fn contains(&self, track: &Track, pos: Vec3) -> bool {
        let s = &track.samples[self.sample];
        let center = s.pos + s.right * self.lateral;
        let rel = pos - center;
        let along = rel.dot(s.tangent) / self.half_len;
        let side = rel.dot(s.right) / self.half_width;
        along * along + side * side <= 1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RainTick {
    None,
    Started,
    Stopped,
}

/// Weather state for the current race.
#[derive(Resource, Debug)]
pub struct Weather {
    /// Fixed puddle locations around the lap.
    pub spots: Vec<PuddleSpot>,
    /// Race-clock time at which the next shower begins, if one was rolled.
    pub scheduled_rain_at: Option<f32>,
    pub raining: bool,
    pub rain_remaining: f32,
    /// Once it has rained, the puddles stay wet for the rest of the race.
    pub puddles_active: bool,
    /// QA override: when set, every race reset schedules rain at this race time.
    pub forced_rain_at: Option<f32>,
    rng: Rng32,
}

impl Weather {
    pub fn new(track: &Track) -> Self {
        let mut rng = Rng32::new(0x7A11_F00D_1234_5678);
        let n = track.len();
        let mut spots = Vec::with_capacity(PUDDLE_COUNT);
        for i in 0..PUDDLE_COUNT {
            let fraction = (i as f32 + 0.3 + rng.range(0.0, 0.4)) / PUDDLE_COUNT as f32;
            let sample = track.wrap((fraction * n as f32) as isize);
            let half_width = rng.range(1.55, 2.25);
            let half_len = rng.range(3.0, 4.6);
            let max_lateral = (HALF_WIDTH - half_width - 0.6).max(0.5);
            let lateral = rng.range(-max_lateral, max_lateral);
            spots.push(PuddleSpot {
                sample,
                lateral,
                half_len,
                half_width,
            });
        }
        Self {
            spots,
            scheduled_rain_at: None,
            raining: false,
            rain_remaining: 0.0,
            puddles_active: false,
            forced_rain_at: None,
            rng: Rng32::new(0x51A7_3C2D_9E61_B40F),
        }
    }

    /// Clear the weather and roll a new rain schedule for a race of `laps`.
    pub fn reset(&mut self, laps: u32) {
        self.scheduled_rain_at = None;
        self.raining = false;
        self.rain_remaining = 0.0;
        self.puddles_active = false;
        if let Some(at) = self.forced_rain_at {
            self.scheduled_rain_at = Some(at);
            return;
        }
        if self.rng.chance(rain_chance_for(laps)) {
            let expected = (laps as f32 * 20.0).max(40.0);
            let start = self
                .rng
                .range((expected * 0.18).max(8.0), (expected * 0.55).max(24.0));
            self.scheduled_rain_at = Some(start);
        }
    }

    /// Force every future race reset to bring rain at `race_time` (QA/tests).
    pub fn force_rain_at(&mut self, race_time: f32) {
        self.forced_rain_at = Some(race_time);
    }

    /// Advance the weather clock. Returns whether a shower just started/stopped.
    pub fn tick(&mut self, dt: f32, race_time: f32) -> RainTick {
        if let Some(start) = self.scheduled_rain_at
            && race_time >= start
        {
            self.scheduled_rain_at = None;
            self.raining = true;
            self.rain_remaining = RAIN_DURATION;
            self.puddles_active = true;
            return RainTick::Started;
        }
        if self.raining {
            self.rain_remaining = (self.rain_remaining - dt).max(0.0);
            if self.rain_remaining <= 0.0 {
                self.raining = false;
                return RainTick::Stopped;
            }
        }
        RainTick::None
    }

    /// Puddles currently wet and slippery (empty until a shower has started).
    pub fn active_puddles(&self) -> &[PuddleSpot] {
        if self.puddles_active {
            &self.spots
        } else {
            &[]
        }
    }
}

/// Advance the weather schedule during a race and announce rain on the banner.
pub fn tick_weather(
    time: Res<Time<Fixed>>,
    paused: Res<Paused>,
    mut race: ResMut<RaceState>,
    mut weather: ResMut<Weather>,
) {
    if paused.0 || race.phase != RacePhase::Racing {
        return;
    }
    let dt = time.delta_secs();
    match weather.tick(dt, race.race_time) {
        RainTick::Started => {
            if race.banner_timer <= 0.0 {
                race.banner_text = "RAIN!".to_string();
                race.banner_timer = 2.0;
            }
        }
        RainTick::Stopped | RainTick::None => {}
    }
}

#[derive(Component)]
pub struct PuddleVisual;

#[derive(Component)]
pub struct RainStreak {
    offset_x: f32,
    offset_z: f32,
    speed: f32,
    phase: f32,
}

/// Spawn the hidden puddle meshes and rain streak pool.
pub fn setup_weather_visuals(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    track: Res<Track>,
    weather: Res<Weather>,
) {
    let puddle_mesh = meshes.add(Cylinder::new(1.0, 0.012));
    let puddle_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.16, 0.50, 0.86, 0.72),
        metallic: 0.25,
        perceptual_roughness: 0.03,
        emissive: LinearRgba::new(0.04, 0.16, 0.34, 1.0),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let initial_visibility = if weather.puddles_active {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for spot in &weather.spots {
        let s = &track.samples[spot.sample];
        let center = s.pos + s.right * spot.lateral + Vec3::Y * 0.058;
        commands.spawn((
            PuddleVisual,
            Mesh3d(puddle_mesh.clone()),
            MeshMaterial3d(puddle_mat.clone()),
            Transform::from_translation(center)
                .with_rotation(Quat::from_rotation_y(track.yaw_of(spot.sample)))
                .with_scale(Vec3::new(spot.half_width, 1.0, spot.half_len)),
            initial_visibility,
            NotShadowCaster,
            NotShadowReceiver,
            Name::new("Puddle"),
        ));
    }

    let streak_mesh = meshes.add(Cuboid::new(0.035, 0.85, 0.035));
    let streak_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.72, 0.86, 1.0, 0.55),
        emissive: LinearRgba::new(0.30, 0.48, 0.78, 1.0),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let mut rng = Rng32::new(0x0BAD_5EED_1234_9876);
    for _ in 0..RAIN_STREAKS {
        commands.spawn((
            RainStreak {
                offset_x: rng.range(-24.0, 24.0),
                offset_z: rng.range(-24.0, 24.0),
                speed: rng.range(22.0, 34.0),
                phase: rng.range(0.0, RAIN_HEIGHT),
            },
            Mesh3d(streak_mesh.clone()),
            MeshMaterial3d(streak_mat.clone()),
            Transform::from_xyz(0.0, -100.0, 0.0).with_rotation(Quat::from_euler(
                EulerRot::XYZ,
                0.10,
                0.0,
                -0.14,
            )),
            Visibility::Hidden,
            NotShadowCaster,
            NotShadowReceiver,
            Name::new("Rain Streak"),
        ));
    }
}

/// Reveal the puddles once a shower has wet the circuit.
pub fn sync_puddle_visibility(
    weather: Res<Weather>,
    mut puddles: Query<&mut Visibility, With<PuddleVisual>>,
) {
    let next = if weather.puddles_active {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut puddles {
        if *visibility != next {
            *visibility = next;
        }
    }
}

/// Move the rain streaks above and around the player while it is raining.
pub fn animate_rain(
    time: Res<Time>,
    weather: Res<Weather>,
    cars: Query<&Car>,
    mut streaks: Query<(&RainStreak, &mut Transform, &mut Visibility)>,
) {
    let center = cars
        .iter()
        .find(|car| car.is_player)
        .map(|car| car.pos)
        .unwrap_or_else(|| Vec3::new(0.0, 0.0, 184.0));
    let t = time.elapsed_secs();
    let show = weather.raining;
    for (streak, mut transform, mut visibility) in &mut streaks {
        let next = if show {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visibility != next {
            *visibility = next;
        }
        if !show {
            continue;
        }
        let fall = (t * streak.speed + streak.phase) % RAIN_HEIGHT;
        let drift = fall * 0.10;
        transform.translation = Vec3::new(
            center.x + streak.offset_x + drift,
            RAIN_HEIGHT - fall,
            center.z + streak.offset_z,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_races_stay_dry() {
        let track = Track::new();
        let mut weather = Weather::new(&track);
        for laps in [1, 3] {
            for _ in 0..20 {
                weather.reset(laps);
                assert!(weather.scheduled_rain_at.is_none());
                assert!(!weather.raining);
                assert!(weather.active_puddles().is_empty());
            }
        }
    }

    #[test]
    fn long_races_can_rain_and_puddles_linger_afterwards() {
        let track = Track::new();
        let mut weather = Weather::new(&track);
        let mut rainy = 0;
        for _ in 0..200 {
            weather.reset(5);
            if weather.scheduled_rain_at.is_some() {
                rainy += 1;
            }
            assert!(!weather.raining && !weather.puddles_active);
        }
        assert!(rainy > 80 && rainy < 160, "rainy races: {rainy}");

        // Find the deterministic first rainy schedule, then run through it.
        let mut weather = Weather::new(&track);
        let start_at = loop {
            weather.reset(5);
            if let Some(at) = weather.scheduled_rain_at {
                break at;
            }
        };
        assert!(weather.active_puddles().is_empty());
        let step = 0.1;
        let mut t = 0.0;
        let mut started = false;
        while t < start_at + 0.5 {
            t += step;
            if weather.tick(step, t) == RainTick::Started {
                started = true;
                break;
            }
            assert!(!weather.raining);
        }
        assert!(started, "rain should start at {start_at}s");
        assert!(weather.raining && weather.puddles_active);
        assert_eq!(weather.active_puddles().len(), weather.spots.len());

        let mut elapsed = 0.0;
        loop {
            elapsed += step;
            match weather.tick(step, t + elapsed) {
                RainTick::Stopped => break,
                RainTick::Started => panic!("rain restarted unexpectedly"),
                RainTick::None => {}
            }
            assert!(elapsed <= RAIN_DURATION + 1.0);
        }
        assert!(
            (elapsed - RAIN_DURATION).abs() < 0.25,
            "rain lasted {elapsed}s"
        );
        assert!(!weather.raining);
        // Wet puddles remain slippery for the rest of the race.
        assert!(weather.puddles_active);
        assert!(!weather.active_puddles().is_empty());
    }

    #[test]
    fn puddle_contains_point() {
        let track = Track::new();
        let puddle = PuddleSpot {
            sample: 0,
            lateral: 0.0,
            half_len: 3.0,
            half_width: 2.0,
        };
        let s = &track.samples[0];
        assert!(puddle.contains(&track, s.pos));
        assert!(puddle.contains(&track, s.pos + s.tangent * 2.5));
        assert!(!puddle.contains(&track, s.pos + s.tangent * 3.5));
        assert!(!puddle.contains(&track, s.pos + s.right * 2.5));
    }
}
