//! Arcade vehicle model, AI drivers and procedural sports-car visuals.

use std::f32::consts::FRAC_PI_2;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::race::{Paused, RacePhase, RaceState, SfxEvent};
use crate::track::{
    CAR_LATERAL_LIMIT, HALF_WIDTH, NUM_CARS, TOTAL_LAPS, Track, loop_delta, loop_distance,
};
use crate::util::{hex, shade};

pub const WHEEL_RADIUS: f32 = 0.45;
pub const TOP_SPEED: f32 = 66.0;
const NITRO_TOP_SPEED: f32 = 89.0;
const PAD_TOP_SPEED: f32 = 82.0;

/// Debug/demo helper: when enabled the player car is driven by the AI brain.
#[derive(Resource, Default)]
pub struct Autopilot(pub bool);

#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
    pub handbrake: bool,
    pub nitro: bool,
}

#[derive(Clone, Debug)]
pub struct AiDriver {
    pub top_speed: f32,
    pub cornering: f32,
    pub line_bias: f32,
    pub aggression: f32,
}

#[derive(Component, Debug)]
pub struct Car {
    pub slot: usize,
    pub name: &'static str,
    pub is_player: bool,
    pub ai: Option<AiDriver>,
    pub controls: Controls,

    // Plane kinematics (Y is always 0).
    pub pos: Vec3,
    pub yaw: f32,
    pub vel: Vec3,
    pub steer_vis: f32,

    // Arcade boost.
    pub nitro: f32,
    pub boosting: bool,
    pub boost_timer: f32,
    pub pad_cooldown: f32,

    // Race progress.
    pub track_idx: usize,
    pub progress: f64,
    pub laps_done: u32,
    pub lap_start_time: f32,
    pub last_lap: f32,
    pub best_lap: Option<f32>,
    pub finished: bool,
    pub finish_time: Option<f32>,
    pub place: usize,

    // Feedback / visuals.
    pub offroad: bool,
    pub drifting: bool,
    pub wheel_spin: f32,
    pub roll: f32,
    pub pitch: f32,
    pub stuck_time: f32,
    pub speed: f32,
    pub crash_cooldown: f32,
}

impl Car {
    pub fn new(slot: usize, name: &'static str, is_player: bool, ai: Option<AiDriver>) -> Self {
        Self {
            slot,
            name,
            is_player,
            ai,
            controls: Controls::default(),
            pos: Vec3::ZERO,
            yaw: 0.0,
            vel: Vec3::ZERO,
            steer_vis: 0.0,
            nitro: 0.55,
            boosting: false,
            boost_timer: 0.0,
            pad_cooldown: 0.0,
            track_idx: 0,
            progress: 0.0,
            laps_done: 0,
            lap_start_time: 0.0,
            last_lap: 0.0,
            best_lap: None,
            finished: false,
            finish_time: None,
            place: slot + 1,
            offroad: false,
            drifting: false,
            wheel_spin: 0.0,
            roll: 0.0,
            pitch: 0.0,
            stuck_time: 0.0,
            speed: 0.0,
            crash_cooldown: 0.0,
        }
    }

    #[inline]
    pub fn forward(&self) -> Vec3 {
        Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos())
    }

    #[inline]
    pub fn right_vec(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin())
    }

    pub fn reset_to_grid(&mut self, track: &Track) {
        let (idx, pos, yaw, progress) = track.grid_slot(self.slot);
        self.pos = pos;
        self.yaw = yaw;
        self.vel = Vec3::ZERO;
        self.steer_vis = 0.0;
        self.controls = Controls::default();
        self.nitro = 0.55;
        self.boosting = false;
        self.boost_timer = 0.0;
        self.pad_cooldown = 0.0;
        self.track_idx = idx;
        self.progress = progress;
        self.laps_done = 0;
        self.lap_start_time = 0.0;
        self.last_lap = 0.0;
        self.best_lap = None;
        self.finished = false;
        self.finish_time = None;
        self.place = self.slot + 1;
        self.offroad = false;
        self.drifting = false;
        self.wheel_spin = 0.0;
        self.roll = 0.0;
        self.pitch = 0.0;
        self.stuck_time = 0.0;
        self.speed = 0.0;
        self.crash_cooldown = 0.0;
    }

    /// Put the car back on the centre line at its current point on the lap.
    pub fn reset_to_track(&mut self, track: &Track) {
        let n = track.len();
        let idx = track.nearest_global(self.pos);
        let s = &track.samples[idx];
        // Preserve the current lap while snapping local progress to the true position.
        let lap_floor = (self.progress / n as f64).floor();
        self.progress = lap_floor * n as f64 + idx as f64;
        self.track_idx = idx;
        self.pos = s.pos;
        self.yaw = track.yaw_of(idx);
        self.vel = Vec3::ZERO;
        self.steer_vis = 0.0;
        self.roll = 0.0;
        self.pitch = 0.0;
        self.offroad = false;
        self.drifting = false;
        self.stuck_time = 0.0;
        self.speed = 0.0;
    }
}

#[derive(Component, Debug)]
pub struct Wheel {
    pub front: bool,
}

#[derive(Component, Debug)]
pub struct BoostFlame;

struct RosterEntry {
    name: &'static str,
    body: &'static str,
    accent: &'static str,
    flame: &'static str,
    top_speed: f32,
    cornering: f32,
    line_bias: f32,
    aggression: f32,
}

const ROSTER: [RosterEntry; NUM_CARS] = [
    RosterEntry {
        name: "VIPER",
        body: "ff385c",
        accent: "ffd447",
        flame: "ff8a3d",
        top_speed: 63.5,
        cornering: 31.0,
        line_bias: -0.7,
        aggression: 0.95,
    },
    RosterEntry {
        name: "BLAZE",
        body: "ff8a2a",
        accent: "ffe9b0",
        flame: "ffb347",
        top_speed: 62.5,
        cornering: 30.0,
        line_bias: 0.6,
        aggression: 0.8,
    },
    RosterEntry {
        name: "NOVA",
        body: "a855ff",
        accent: "35f2ff",
        flame: "ff4fd8",
        top_speed: 61.5,
        cornering: 29.0,
        line_bias: -0.3,
        aggression: 0.7,
    },
    RosterEntry {
        name: "GHOST",
        body: "d7e0ee",
        accent: "2ed8f0",
        flame: "5efcff",
        top_speed: 60.5,
        cornering: 28.0,
        line_bias: 0.4,
        aggression: 0.6,
    },
    RosterEntry {
        name: "TITAN",
        body: "ffd23f",
        accent: "ff5566",
        flame: "ff8a3d",
        top_speed: 59.5,
        cornering: 27.0,
        line_bias: -0.5,
        aggression: 0.5,
    },
    RosterEntry {
        name: "YOU",
        body: "12d6f2",
        accent: "ffffff",
        flame: "5efcff",
        top_speed: TOP_SPEED,
        cornering: 32.0,
        line_bias: 0.0,
        aggression: 1.0,
    },
];

/// Spawn all six cars on the starting grid, complete with procedural models.
pub fn spawn_vehicles(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    track: Res<Track>,
) {
    // Shared meshes.
    let chassis = meshes.add(Cuboid::new(1.96, 0.44, 4.3));
    let nose = meshes.add(Cuboid::new(1.76, 0.22, 1.25));
    let cabin = meshes.add(Cuboid::new(1.5, 0.48, 1.78));
    let roof = meshes.add(Cuboid::new(1.34, 0.08, 1.15));
    let splitter = meshes.add(Cuboid::new(2.06, 0.08, 0.42));
    let side_skirt = meshes.add(Cuboid::new(0.1, 0.16, 3.3));
    let spoiler_wing = meshes.add(Cuboid::new(2.02, 0.09, 0.46));
    let spoiler_leg = meshes.add(Cuboid::new(0.09, 0.38, 0.14));
    let headlight = meshes.add(Cuboid::new(0.42, 0.1, 0.06));
    let taillight = meshes.add(Cuboid::new(0.46, 0.09, 0.06));
    let exhaust = meshes.add(Cylinder::new(0.085, 0.26));
    let underglow = meshes.add(Cuboid::new(1.78, 0.035, 3.75));
    let tire = meshes.add(Cylinder::new(0.45, 0.34));
    let rim = meshes.add(Cylinder::new(0.24, 0.30));
    let spoke = meshes.add(Cuboid::new(0.42, 0.032, 0.07));
    let flame = meshes.add(Cone::new(0.17, 1.5));

    let carbon = materials.add(StandardMaterial {
        base_color: hex("11121c"),
        metallic: 0.45,
        perceptual_roughness: 0.42,
        ..default()
    });
    let glass = materials.add(StandardMaterial {
        base_color: hex("0d1a36"),
        metallic: 0.45,
        perceptual_roughness: 0.12,
        ..default()
    });
    let tire_mat = materials.add(StandardMaterial {
        base_color: hex("0c0c11"),
        metallic: 0.0,
        perceptual_roughness: 0.95,
        ..default()
    });
    let rim_mat = materials.add(StandardMaterial {
        base_color: hex("93a0b8"),
        metallic: 0.5,
        perceptual_roughness: 0.32,
        ..default()
    });
    let headlight_mat = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(11.0, 9.0, 5.5),
        ..default()
    });
    let taillight_mat = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(2.2, 0.025, 0.05),
        ..default()
    });

    for (slot, entry) in ROSTER.iter().enumerate() {
        let is_player = slot == NUM_CARS - 1;
        let body_color = hex(entry.body);
        let accent_color = hex(entry.accent);
        let flame_color = hex(entry.flame);

        let body_mat = materials.add(StandardMaterial {
            base_color: body_color,
            metallic: 0.22,
            perceptual_roughness: 0.3,
            ..default()
        });
        let body_dark_mat = materials.add(StandardMaterial {
            base_color: shade(body_color, 0.58),
            metallic: 0.2,
            perceptual_roughness: 0.38,
            ..default()
        });
        let accent_lin = accent_color.to_linear();
        let accent_mat = materials.add(StandardMaterial {
            base_color: accent_color,
            emissive: LinearRgba::new(
                accent_lin.red * 0.9,
                accent_lin.green * 0.9,
                accent_lin.blue * 0.9,
                1.0,
            ),
            metallic: 0.4,
            perceptual_roughness: 0.3,
            ..default()
        });
        let glow_mat = materials.add(StandardMaterial {
            base_color: shade(accent_color, 0.3),
            emissive: LinearRgba::new(
                accent_lin.red * 5.0,
                accent_lin.green * 5.0,
                accent_lin.blue * 5.0,
                1.0,
            ),
            ..default()
        });
        let flame_lin = flame_color.to_linear();
        let flame_mat = materials.add(StandardMaterial {
            base_color: Color::BLACK,
            emissive: LinearRgba::new(
                flame_lin.red * 14.0,
                flame_lin.green * 14.0,
                flame_lin.blue * 14.0,
                1.0,
            ),
            ..default()
        });

        let ai = if is_player {
            None
        } else {
            Some(AiDriver {
                top_speed: entry.top_speed,
                cornering: entry.cornering,
                line_bias: entry.line_bias,
                aggression: entry.aggression,
            })
        };
        let mut car = Car::new(slot, entry.name, is_player, ai);
        car.reset_to_grid(&track);

        commands
            .spawn((
                car,
                Transform {
                    translation: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                },
                Visibility::default(),
                Name::new(entry.name),
            ))
            .with_children(|root| {
                // Main body.
                root.spawn((
                    Mesh3d(chassis.clone()),
                    MeshMaterial3d(body_mat.clone()),
                    Transform::from_xyz(0.0, 0.57, 0.05),
                ));
                root.spawn((
                    Mesh3d(nose.clone()),
                    MeshMaterial3d(body_mat.clone()),
                    Transform::from_xyz(0.0, 0.81, -1.42),
                ));
                // Cabin and roof.
                root.spawn((
                    Mesh3d(cabin.clone()),
                    MeshMaterial3d(glass.clone()),
                    Transform::from_xyz(0.0, 1.07, 0.34),
                ));
                root.spawn((
                    Mesh3d(roof.clone()),
                    MeshMaterial3d(body_dark_mat.clone()),
                    Transform::from_xyz(0.0, 1.335, 0.44),
                ));
                // Splitter, skirts, spoiler.
                root.spawn((
                    Mesh3d(splitter.clone()),
                    MeshMaterial3d(carbon.clone()),
                    Transform::from_xyz(0.0, 0.30, -2.12),
                ));
                for side in [-1.0f32, 1.0] {
                    root.spawn((
                        Mesh3d(side_skirt.clone()),
                        MeshMaterial3d(accent_mat.clone()),
                        Transform::from_xyz(side * 1.0, 0.39, 0.05),
                    ));
                    root.spawn((
                        Mesh3d(headlight.clone()),
                        MeshMaterial3d(headlight_mat.clone()),
                        Transform::from_xyz(side * 0.6, 0.80, -2.12),
                    ));
                    root.spawn((
                        Mesh3d(taillight.clone()),
                        MeshMaterial3d(taillight_mat.clone()),
                        Transform::from_xyz(side * 0.6, 0.76, 2.19),
                    ));
                    root.spawn((
                        Mesh3d(exhaust.clone()),
                        MeshMaterial3d(carbon.clone()),
                        Transform::from_xyz(side * 0.44, 0.48, 2.23)
                            .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                    ));
                    root.spawn((
                        Mesh3d(spoiler_leg.clone()),
                        MeshMaterial3d(carbon.clone()),
                        Transform::from_xyz(side * 0.72, 1.03, 1.95),
                    ));
                    // Exhaust flame (hidden until boosting).
                    root.spawn((
                        Mesh3d(flame.clone()),
                        MeshMaterial3d(flame_mat.clone()),
                        Transform::from_xyz(side * 0.44, 0.48, 2.99)
                            .with_rotation(Quat::from_rotation_x(FRAC_PI_2))
                            .with_scale(Vec3::splat(0.0001)),
                        BoostFlame,
                        NotShadowCaster,
                    ));
                }
                root.spawn((
                    Mesh3d(spoiler_wing.clone()),
                    MeshMaterial3d(accent_mat.clone()),
                    Transform::from_xyz(0.0, 1.23, 2.0),
                ));
                // Neon underglow strip.
                root.spawn((
                    Mesh3d(underglow.clone()),
                    MeshMaterial3d(glow_mat.clone()),
                    Transform::from_xyz(0.0, 0.335, 0.0),
                    NotShadowCaster,
                ));

                // Wheels.
                for (front, z) in [(true, -1.42f32), (false, 1.40f32)] {
                    for side in [-1.0f32, 1.0] {
                        root.spawn((
                            Wheel { front },
                            Transform::from_xyz(side * 0.99, 0.45, z)
                                .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                            Visibility::default(),
                        ))
                        .with_children(|wheel| {
                            wheel.spawn((
                                Mesh3d(tire.clone()),
                                MeshMaterial3d(tire_mat.clone()),
                                Transform::IDENTITY,
                            ));
                            wheel.spawn((
                                Mesh3d(rim.clone()),
                                MeshMaterial3d(rim_mat.clone()),
                                Transform::IDENTITY,
                            ));
                            for face in [-0.185f32, 0.185] {
                                for turn in [0.0f32, FRAC_PI_2] {
                                    wheel.spawn((
                                        Mesh3d(spoke.clone()),
                                        MeshMaterial3d(rim_mat.clone()),
                                        Transform::from_xyz(0.0, face, 0.0)
                                            .with_rotation(Quat::from_rotation_y(turn)),
                                    ));
                                }
                            }
                        });
                    }
                }
            });
    }
}

// ---------------------------------------------------------------------------
// Fixed-step physics
// ---------------------------------------------------------------------------

struct StepOutcome {
    wall_hit: f32,
    boost_started: bool,
    pad_hit: bool,
}

fn integrate_car(car: &mut Car, controls: Controls, track: &Track, dt: f32) -> StepOutcome {
    let mut outcome = StepOutcome {
        wall_hit: 0.0,
        boost_started: false,
        pad_hit: false,
    };

    let fwd = car.forward();
    let right = car.right_vec();
    let mut v_fwd = car.vel.dot(fwd);
    let mut v_lat = car.vel.dot(right);

    // --- Steering input smoothing -----------------------------------------
    let steer_target = controls.steer.clamp(-1.0, 1.0);
    let steer_rate = if steer_target.abs() < 0.05 { 11.0 } else { 7.5 };
    car.steer_vis += (steer_target - car.steer_vis) * (1.0 - (-steer_rate * dt).exp());

    // --- Nitro & boost state ----------------------------------------------
    let want_nitro = controls.nitro
        && controls.throttle > 0.1
        && car.nitro > 0.001
        && v_fwd > 3.0
        && !car.finished;
    outcome.boost_started = want_nitro && !car.boosting;
    car.boosting = want_nitro;
    if want_nitro {
        car.nitro = (car.nitro - 0.25 * dt).max(0.0);
    }
    car.boost_timer = (car.boost_timer - dt).max(0.0);
    let boost_active = want_nitro || car.boost_timer > 0.0;
    let offroad = car.offroad;

    // --- Longitudinal forces ----------------------------------------------
    let (top, accel) = if want_nitro {
        (NITRO_TOP_SPEED, 44.0)
    } else if car.boost_timer > 0.0 {
        (PAD_TOP_SPEED, 40.0)
    } else if offroad {
        (TOP_SPEED * 0.52, 17.0)
    } else {
        (TOP_SPEED, 31.5)
    };

    if controls.throttle > 0.0 && v_fwd < top {
        let ratio = (v_fwd.max(0.0) / top).clamp(0.0, 1.0);
        v_fwd += accel * (1.0 - ratio.powf(2.1)) * controls.throttle * dt;
    }

    if controls.brake > 0.0 {
        if v_fwd > 0.5 {
            v_fwd = (v_fwd - 46.0 * controls.brake * dt).max(0.0);
        } else {
            v_fwd = (v_fwd - 20.0 * controls.brake * dt).max(-18.0);
        }
    }

    if controls.throttle <= 0.0 && controls.brake <= 0.0 {
        v_fwd -= v_fwd * 0.55 * dt;
        if v_fwd.abs() < 0.12 {
            v_fwd = 0.0;
        }
    } else if controls.throttle > 0.0 {
        v_fwd -= v_fwd * 0.035 * dt;
    }

    // Bleed off speed above the current limit (after nitro ends, or off-road).
    if v_fwd > top {
        let bleed = if offroad { 1.9 } else { 1.15 };
        v_fwd -= (v_fwd - top) * bleed * dt;
    }

    // Handbrake lightly scrubs forward speed.
    if controls.handbrake {
        let scrub = if controls.throttle > 0.1 { 0.25 } else { 0.9 };
        v_fwd -= v_fwd * scrub * dt;
    }

    // --- Lateral grip & drifting ------------------------------------------
    let speed_ratio = (v_fwd.abs() / TOP_SPEED).clamp(0.0, 1.0);
    let handbrake_drift = controls.handbrake && v_fwd.abs() > 6.0;
    let grip = if handbrake_drift {
        1.55
    } else if offroad {
        3.3
    } else {
        8.4 - 2.4 * speed_ratio
    };
    v_lat *= (-grip * dt).exp();

    // --- Yaw / steering ----------------------------------------------------
    let yaw_rate = (2.55 - 1.3 * speed_ratio) * if handbrake_drift { 1.5 } else { 1.0 };
    let steer_gain = (v_fwd.abs() / 6.0).clamp(0.0, 1.0);
    let dir = if v_fwd >= 0.0 { 1.0 } else { -1.0 };

    let drifting = handbrake_drift || (v_lat.abs() > 5.0 && v_fwd.abs() > 13.0);
    car.drifting = drifting;
    if drifting && !boost_active {
        car.nitro = (car.nitro + 0.095 * dt).min(1.0);
    } else if !boost_active {
        car.nitro = (car.nitro + 0.012 * dt).min(1.0);
    }

    // Recompose using the current heading, then rotate the car. The velocity
    // lags behind the heading, which is what produces a slide.
    car.vel = fwd * v_fwd + right * v_lat;
    car.yaw -= car.steer_vis * yaw_rate * steer_gain * dir * dt;

    // Clamp overall speed for safety.
    let planar = Vec2::new(car.vel.x, car.vel.z);
    let sp = planar.length();
    if sp > 96.0 {
        let k = 96.0 / sp;
        car.vel.x *= k;
        car.vel.z *= k;
    }

    car.pos += car.vel * dt;
    car.pos.y = 0.0;
    car.speed = v_fwd;
    car.wheel_spin += v_fwd / WHEEL_RADIUS * dt;

    // Visual lean and dive.
    let target_roll = car.steer_vis * speed_ratio * 0.07 + v_lat * 0.0035;
    let accel_input = controls.throttle - controls.brake * 1.4;
    let target_pitch = -accel_input * 0.012;
    let lean = 1.0 - (-9.0 * dt).exp();
    car.roll += (target_roll - car.roll) * lean;
    car.pitch += (target_pitch - car.pitch) * lean;
    car.roll = car.roll.clamp(-0.1, 0.1);
    car.pitch = car.pitch.clamp(-0.04, 0.04);

    // --- Track boundary & surface -----------------------------------------
    let n = track.len();
    let idx = track.nearest(car.pos, car.track_idx, 14);
    let mut lateral = track.lateral_at(car.pos, idx);
    let s = &track.samples[idx];
    let limit = CAR_LATERAL_LIMIT;
    if lateral.abs() > limit {
        let sign = lateral.signum();
        let excess = lateral.abs() - limit;
        car.pos -= s.right * sign * excess;
        lateral = sign * limit;
        let outward = car.vel.dot(s.right) * sign;
        if outward > 0.0 {
            car.vel -= s.right * sign * outward * 1.05;
            car.vel *= 0.985;
            outcome.wall_hit = outward;
        }
    }
    car.offroad = lateral.abs() > HALF_WIDTH + 0.55;
    car.track_idx = idx;

    // --- Boost pads --------------------------------------------------------
    car.pad_cooldown = (car.pad_cooldown - dt).max(0.0);
    if !car.offroad && car.pad_cooldown <= 0.0 {
        for pad in &track.boost_pads {
            if loop_distance(idx, pad.sample, n) <= 1 && (lateral - pad.lateral).abs() < 2.0 {
                car.nitro = (car.nitro + 0.30).min(1.0);
                car.boost_timer = car.boost_timer.max(1.55);
                car.pad_cooldown = 2.0;
                outcome.pad_hit = true;
                break;
            }
        }
    }

    outcome
}

/// Driving brain for one AI car.
fn ai_drive(
    car: &Car,
    ai: &AiDriver,
    track: &Track,
    cars: &[Mut<Car>],
    me: usize,
    player_progress: f64,
) -> Controls {
    let spacing = track.spacing;
    let fwd = car.forward();
    let right = car.right_vec();
    let speed = car.vel.dot(fwd).max(0.0);
    let idx = car.track_idx;

    // Rubber-band keeps the pack close and the race exciting.
    let gap = car.progress - player_progress;
    let rubber = if gap > 38.0 {
        0.945
    } else if gap < -26.0 {
        1.055
    } else {
        1.0
    };
    let top = ai.top_speed * rubber;

    // --- Where to aim ------------------------------------------------------
    let ahead_m = 11.0 + speed * 0.52;
    let ahead = (ahead_m / spacing).round() as isize;
    let target_idx = track.wrap(idx as isize + ahead);
    let ts = &track.samples[target_idx];
    let mut target_lat = ts.racing_line + ai.line_bias;

    let mut brake_bias = 0.0f32;
    for (j, other) in cars.iter().enumerate() {
        if j == me {
            continue;
        }
        let rel = other.pos - car.pos;
        let ahead_d = rel.dot(fwd);
        let side = rel.dot(right);
        if ahead_d > 0.5 && ahead_d < 8.5 + speed * 0.09 && side.abs() < 2.9 {
            let avoid = if side >= 0.0 { -1.0 } else { 1.0 };
            target_lat += avoid * (2.7 - side.abs() * 0.55);
            if ahead_d < 5.5 && speed > other.vel.dot(other.forward()) + 0.8 {
                brake_bias = 0.45;
            }
        }
    }
    let lat_limit = HALF_WIDTH - 1.55;
    target_lat = target_lat.clamp(-lat_limit, lat_limit);

    let target = ts.pos + ts.right * target_lat;
    let to = target - car.pos;
    let to = Vec3::new(to.x, 0.0, to.z);
    let desired_yaw = (-to.x).atan2(-to.z);
    let diff = wrap_angle(desired_yaw - car.yaw);
    // Positive steer input turns right, which decreases yaw -> negate diff.
    let steer = (-diff * 2.5).clamp(-1.0, 1.0);

    // --- Speed planning from upcoming curvature ----------------------------
    let mut target_speed = top;
    let horizon_m = (speed * speed / 62.0 + 26.0).clamp(20.0, 155.0);
    let look_steps = ((horizon_m / spacing) as isize).clamp(12, 100);
    let mut max_k = 0.0f32;
    for step in (2..=look_steps).step_by(2) {
        let s = &track.samples[track.wrap(idx as isize + step)];
        let k = s.curvature.abs();
        if k > max_k {
            max_k = k;
        }
        if k > 0.0012 {
            let corner_v = (ai.cornering / k).sqrt().min(top);
            let d = (step as f32 * spacing - 4.0).max(0.0);
            let allowed = (corner_v * corner_v + 2.0 * 34.0 * d).sqrt();
            target_speed = target_speed.min(allowed);
        }
    }
    // Also respect the corner we are actually in right now.
    let here_k = track.samples[idx].curvature.abs();
    if here_k > 0.0012 {
        let corner_v = (ai.cornering / here_k).sqrt().min(top);
        target_speed = target_speed.min(corner_v);
    }
    if diff.abs() > 0.5 {
        target_speed = target_speed.min(24.0);
    }

    let mut throttle = 0.0;
    let mut brake = 0.0;
    if speed < target_speed - 0.8 {
        throttle = 1.0;
    } else if speed > target_speed + 1.6 {
        brake = ((speed - target_speed) / 7.0).clamp(0.25, 1.0);
    } else {
        throttle = 0.35;
    }
    brake = (brake + brake_bias).min(1.0);
    if brake > 0.1 {
        throttle = 0.0;
    }

    let handbrake = diff.abs() > 0.62 && speed > 22.0;
    let nitro = ai.aggression > 0.35
        && car.nitro > 0.42
        && max_k < 0.0045
        && here_k < 0.004
        && speed > 28.0
        && diff.abs() < 0.22
        && !handbrake;

    Controls {
        throttle,
        brake,
        steer,
        handbrake,
        nitro,
    }
}

#[inline]
fn wrap_angle(mut a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    while a > std::f32::consts::PI {
        a -= tau;
    }
    while a < -std::f32::consts::PI {
        a += tau;
    }
    a
}

#[allow(clippy::too_many_arguments)]
pub fn vehicle_physics(
    mut cars_q: Query<&mut Car>,
    track: Res<Track>,
    mut race: ResMut<RaceState>,
    paused: Res<Paused>,
    autopilot: Res<Autopilot>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Fixed>>,
    mut sfx: MessageWriter<SfxEvent>,
) {
    if paused.0 || race.phase != RacePhase::Racing {
        return;
    }
    let dt = time.delta_secs().min(1.0 / 30.0);

    let mut cars: Vec<Mut<Car>> = cars_q.iter_mut().collect();
    if cars.is_empty() {
        return;
    }
    let n = track.len();
    let race_time = race.race_time;

    // Manual reset for the player.
    if keys.just_pressed(KeyCode::KeyR) {
        for car in cars.iter_mut() {
            if car.is_player {
                car.reset_to_track(&track);
                sfx.write(SfxEvent::UiClick);
            }
        }
    }

    // Player input.
    let throttle = if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        1.0
    } else {
        0.0
    };
    let brake = if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        1.0
    } else {
        0.0
    };
    let steer = ((keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight)) as i32
        - (keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft)) as i32)
        as f32;
    let handbrake = keys.pressed(KeyCode::Space);
    let nitro = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let player_controls = Controls {
        throttle,
        brake,
        steer,
        handbrake,
        nitro,
    };

    let player_progress = cars
        .iter()
        .find(|c| c.is_player)
        .map(|c| c.progress)
        .unwrap_or(0.0);

    // --- 1. Choose controls for every car ----------------------------------
    let mut controls: Vec<Controls> = Vec::with_capacity(cars.len());
    for (i, car) in cars.iter().enumerate() {
        let c = if car.finished {
            Controls {
                brake: 0.3,
                ..default()
            }
        } else if car.is_player {
            if autopilot.0 {
                let demo_ai = AiDriver {
                    top_speed: TOP_SPEED,
                    cornering: 32.0,
                    line_bias: 0.0,
                    aggression: 1.0,
                };
                ai_drive(car, &demo_ai, &track, &cars, i, player_progress)
            } else {
                player_controls
            }
        } else if let Some(ai) = car.ai.clone() {
            ai_drive(car, &ai, &track, &cars, i, player_progress)
        } else {
            Controls::default()
        };
        controls.push(c);
    }

    // --- 2. Integrate every car --------------------------------------------
    let mut old_idx: Vec<usize> = Vec::with_capacity(cars.len());
    for (i, car) in cars.iter_mut().enumerate() {
        old_idx.push(car.track_idx);
        car.controls = controls[i];
        car.crash_cooldown = (car.crash_cooldown - dt).max(0.0);
        let outcome = integrate_car(car, controls[i], &track, dt);

        if car.is_player {
            if outcome.boost_started {
                sfx.write(SfxEvent::Boost);
                race.shake = race.shake.max(0.18);
            }
            if outcome.pad_hit {
                sfx.write(SfxEvent::BoostPad);
                race.shake = race.shake.max(0.22);
            }
            if outcome.wall_hit > 6.5 && car.crash_cooldown <= 0.0 {
                sfx.write(SfxEvent::Crash);
                race.shake = race.shake.max((0.25 + outcome.wall_hit * 0.025).min(0.9));
                car.crash_cooldown = 0.55;
            }
        }
    }

    // --- 3. Car-to-car collisions ------------------------------------------
    let count = cars.len();
    for i in 0..count {
        for j in (i + 1)..count {
            let (left, right_part) = cars.split_at_mut(j);
            let a = &mut left[i];
            let b = &mut right_part[0];
            let dx = a.pos.x - b.pos.x;
            let dz = a.pos.z - b.pos.z;
            let dist = (dx * dx + dz * dz).sqrt();
            let min_dist = 2.15;
            if dist < min_dist && dist > 0.0001 {
                let nx = dx / dist;
                let nz = dz / dist;
                let overlap = (min_dist - dist) * 0.5;
                let push_x = nx * overlap;
                let push_z = nz * overlap;
                a.pos.x += push_x;
                a.pos.z += push_z;
                b.pos.x -= push_x;
                b.pos.z -= push_z;

                let rvx = a.vel.x - b.vel.x;
                let rvz = a.vel.z - b.vel.z;
                let vn = rvx * nx + rvz * nz;
                if vn < 0.0 {
                    let imp = -vn * 0.62;
                    a.vel.x += nx * imp;
                    a.vel.z += nz * imp;
                    b.vel.x -= nx * imp;
                    b.vel.z -= nz * imp;
                    if (a.is_player || b.is_player) && -vn > 4.0 && a.crash_cooldown <= 0.0 {
                        sfx.write(SfxEvent::Crash);
                        race.shake = race.shake.max(0.35);
                        a.crash_cooldown = 0.55;
                    }
                }
            }
        }
    }

    // --- 4. Final track pass: progress, laps, stuck AI ----------------------
    for (i, car) in cars.iter_mut().enumerate() {
        let idx = track.nearest(car.pos, car.track_idx, 14);
        let lateral = track.lateral_at(car.pos, idx);
        let limit = CAR_LATERAL_LIMIT;
        if lateral.abs() > limit {
            let sign = lateral.signum();
            let excess = lateral.abs() - limit;
            let right = track.samples[idx].right;
            car.pos -= right * sign * excess;
            let outward = car.vel.dot(right) * sign;
            if outward > 0.0 {
                car.vel -= right * sign * outward;
            }
        }
        car.offroad = lateral.abs() > HALF_WIDTH + 0.55;

        let delta = loop_delta(old_idx[i], idx, n);
        car.track_idx = idx;
        if !car.finished {
            car.progress += delta as f64;
        }

        // Laps completed = floor(progress / n), clamped at zero while on the grid.
        let target_laps = (car.progress / n as f64).floor().max(0.0) as u32;
        if target_laps > car.laps_done && !car.finished {
            car.laps_done = target_laps;
            let lap_time = (race_time - car.lap_start_time).max(0.0);
            car.lap_start_time = race_time;
            car.last_lap = lap_time;
            car.best_lap = Some(match car.best_lap {
                Some(b) => b.min(lap_time),
                None => lap_time,
            });
            if car.laps_done >= TOTAL_LAPS {
                car.finished = true;
                car.finish_time = Some(race_time);
            } else if car.is_player {
                if car.laps_done == TOTAL_LAPS - 1 {
                    race.banner_text = "FINAL LAP".to_string();
                    race.banner_timer = 2.2;
                    sfx.write(SfxEvent::FinalLap);
                } else {
                    race.banner_text = format!("LAP {} / {}", car.laps_done + 1, TOTAL_LAPS);
                    race.banner_timer = 2.2;
                    sfx.write(SfxEvent::Lap);
                }
            }
        }

        // AI recovery if it gets beached or spun around for too long.
        if car.ai.is_some() && !car.finished {
            if car.vel.length() < 2.0 {
                car.stuck_time += dt;
            } else {
                car.stuck_time = 0.0;
            }
            if car.stuck_time > 3.2 {
                car.reset_to_track(&track);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Visual sync
// ---------------------------------------------------------------------------

pub fn sync_car_transforms(mut cars: Query<(&Car, &mut Transform)>) {
    for (car, mut transform) in &mut cars {
        transform.translation = car.pos;
        transform.rotation = Quat::from_rotation_y(car.yaw)
            * Quat::from_rotation_z(car.roll)
            * Quat::from_rotation_x(car.pitch);
    }
}

pub fn sync_wheels(cars: Query<&Car>, mut wheels: Query<(&ChildOf, &Wheel, &mut Transform)>) {
    for (child_of, wheel, mut transform) in &mut wheels {
        let Ok(car) = cars.get(child_of.parent()) else {
            continue;
        };
        let steer = if wheel.front {
            car.steer_vis * 0.48
        } else {
            0.0
        };
        transform.rotation = Quat::from_rotation_y(steer)
            * Quat::from_rotation_z(FRAC_PI_2)
            * Quat::from_rotation_y(car.wheel_spin);
    }
}

pub fn sync_flames(
    time: Res<Time>,
    cars: Query<&Car>,
    mut flames: Query<(&ChildOf, &BoostFlame, &mut Transform)>,
) {
    let t = time.elapsed_secs();
    for (child_of, _, mut transform) in &mut flames {
        let Ok(car) = cars.get(child_of.parent()) else {
            continue;
        };
        let active = car.boosting || car.boost_timer > 0.0;
        if active {
            let flicker = 1.0 + 0.18 * (t * 43.0 + car.slot as f32 * 1.7).sin();
            let base = if car.boosting { 1.0 } else { 0.78 };
            transform.scale = Vec3::new(base, base, base * flicker);
        } else {
            transform.scale = Vec3::splat(0.0001);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_car(track: &Track) -> Car {
        let mut car = Car::new(5, "YOU", true, None);
        car.reset_to_grid(track);
        car
    }

    #[test]
    fn accelerates_and_reaches_top_speed() {
        let track = Track::new();
        let mut car = test_car(&track);
        let dt = 1.0 / 120.0;
        let controls = Controls {
            throttle: 1.0,
            ..default()
        };
        for _ in 0..120 * 12 {
            let _ = integrate_car(&mut car, controls, &track, dt);
            // Keep the test car on the centre line so it never hits a barrier.
            let s = &track.samples[track.nearest_global(car.pos)];
            let lat = (car.pos - s.pos).dot(s.right);
            car.pos -= s.right * lat;
        }
        assert!(car.speed > 60.0, "top speed only {}", car.speed);
    }

    #[test]
    fn steering_right_turns_right() {
        let track = Track::new();
        let mut car = test_car(&track);
        car.yaw = 0.0;
        let (_, pos, _, _) = track.grid_slot(2);
        car.pos = pos;
        let controls = Controls {
            throttle: 1.0,
            steer: 1.0,
            ..default()
        };
        for _ in 0..120 {
            let _ = integrate_car(&mut car, controls, &track, 1.0 / 120.0);
        }
        // Facing -Z, turning right means heading toward +X.
        assert!(car.forward().x > 0.1, "forward {:?}", car.forward());
        assert!(car.yaw < 0.0);
    }

    #[test]
    fn braking_stops_then_reverses() {
        let track = Track::new();
        let mut car = test_car(&track);
        car.vel = car.forward() * 30.0;
        let dt = 1.0 / 120.0;
        for _ in 0..82 {
            let _ = integrate_car(
                &mut car,
                Controls {
                    brake: 1.0,
                    ..default()
                },
                &track,
                dt,
            );
        }
        assert!(car.speed.abs() < 2.0, "speed {}", car.speed);
        for _ in 0..240 {
            let _ = integrate_car(
                &mut car,
                Controls {
                    brake: 1.0,
                    ..default()
                },
                &track,
                dt,
            );
        }
        assert!(car.speed < -5.0, "reverse speed {}", car.speed);
    }
}
