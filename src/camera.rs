//! Menu showreel camera, arcade chase camera and bumper/hood camera.

use bevy::camera::{Exposure, Hdr};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;

use crate::car::Car;
use crate::race::{GameState, Paused, RacePhase, RaceState};
use crate::track::Track;
use crate::util::hex;

#[derive(Component)]
pub struct MainCamera;

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CameraView {
    #[default]
    Chase,
    Close,
}

#[derive(Resource, Default)]
pub struct CameraRig {
    pos: Vec3,
    look: Vec3,
    fov: f32,
    yaw: f32,
    initialized: bool,
}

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

pub fn setup_camera(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        Hdr,
        Exposure { ev100: 9.0 },
        Tonemapping::TonyMcMapface,
        Bloom {
            intensity: 0.17,
            low_frequency_boost: 0.6,
            ..Bloom::NATURAL
        },
        DistanceFog {
            color: hex("e8958a"),
            falloff: FogFalloff::Linear {
                start: 230.0,
                end: 1380.0,
            },
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: 50f32.to_radians(),
            near: 0.1,
            far: 5000.0,
            ..default()
        }),
        Transform::from_xyz(0.0, 20.0, 210.0).looking_at(Vec3::new(0.0, 1.0, 180.0), Vec3::Y),
        MainCamera,
    ));
}

#[allow(clippy::too_many_arguments)]
pub fn update_camera(
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut race: ResMut<RaceState>,
    paused: Res<Paused>,
    track: Res<Track>,
    cars: Query<&Car>,
    keys: Res<ButtonInput<KeyCode>>,
    mut rig: ResMut<CameraRig>,
    mut view: ResMut<CameraView>,
    mut menu_time: Local<f32>,
    mut last_view: Local<Option<CameraView>>,
    camera: Single<(&mut Transform, &mut Projection), With<MainCamera>>,
) {
    let (mut transform, mut projection) = camera.into_inner();
    let dt = time.delta_secs().min(0.1);
    let elapsed = time.elapsed_secs();

    if state.is_changed() {
        *menu_time = 0.0;
        rig.initialized = false;
    }

    // --- Menu: gentle showreel arc around the starting grid ----------------
    if *state.get() == GameState::Menu {
        *menu_time += dt;
        let t = *menu_time;
        let grid_sample = &track.samples[track.wrap(-10)];
        let focus = grid_sample.pos + Vec3::Y * 1.05;
        let tangent = grid_sample.tangent;
        // Camera sits outside the circuit, looking across the grid toward the
        // sunset. A cool fill light from this side keeps the cars vivid.
        let right = grid_sample.right;
        let angle = 0.14 + (t * 0.07).sin() * 0.11;
        let radius = 27.5;
        let cam_pos = focus
            + tangent * (angle.sin() * radius * 0.95)
            + right * (angle.cos() * radius)
            + Vec3::Y * (5.1 + (t * 0.13).sin() * 0.4);
        // Aim to the left of the grid so the cars sit in the open right-hand
        // side of the screen, opposite the menu panel.
        let look = focus - tangent * 6.4 + Vec3::Y * 0.55;
        transform.translation = cam_pos;
        transform.look_at(look, Vec3::Y);
        rig.fov = 44.0;
        if let Projection::Perspective(p) = &mut *projection {
            p.fov = rig.fov.to_radians();
        }
        return;
    }

    // --- Racing ------------------------------------------------------------
    let Some(car) = cars.iter().find(|c| c.is_player) else {
        return;
    };
    if paused.0 {
        return;
    }

    if keys.just_pressed(KeyCode::KeyC) {
        *view = match *view {
            CameraView::Chase => CameraView::Close,
            CameraView::Close => CameraView::Chase,
        };
    }
    let view_changed = *last_view != Some(*view);
    *last_view = Some(*view);

    let speed_ratio = (car.speed.max(0.0) / 66.0).clamp(0.0, 1.4);
    let boosting = car.boosting || car.boost_timer > 0.0;

    // Camera rig parameters for the active view.
    let (dist, height, lateral_gain, look_dist, look_height, target_fov, yaw_rate) = match *view {
        CameraView::Chase => (
            6.5 + speed_ratio * 0.9 + if boosting { 0.6 } else { 0.0 },
            2.8 + speed_ratio * 0.3 + if boosting { 0.1 } else { 0.0 },
            0.3,
            5.2 + speed_ratio * 4.6,
            1.1,
            52.0 + speed_ratio * 4.5 + if boosting { 6.5 } else { 0.0 },
            5.5,
        ),
        CameraView::Close => (
            4.5 + speed_ratio * 0.55 + if boosting { 0.35 } else { 0.0 },
            2.05 + speed_ratio * 0.2,
            0.22,
            5.4 + speed_ratio * 5.4,
            1.15,
            56.0 + speed_ratio * 4.5 + if boosting { 6.5 } else { 0.0 },
            7.0,
        ),
    };

    let snap = !rig.initialized || race.snap_camera || view_changed;
    // The rig's yaw follows the car smoothly, while its distance is rigidly
    // tied to the current car position. That keeps the player's car framed
    // even under hard acceleration or nitro, while corners and drifts still
    // play out with a natural camera swing.
    let target_yaw = car.yaw;
    if snap {
        rig.yaw = target_yaw;
        rig.look = car.pos
            + Vec3::new(-rig.yaw.sin(), 0.0, -rig.yaw.cos()) * look_dist
            + Vec3::Y * look_height;
        rig.fov = target_fov;
        rig.initialized = true;
        race.snap_camera = false;
    } else {
        rig.yaw += wrap_angle(target_yaw - rig.yaw) * (1.0 - (-yaw_rate * dt).exp());
    }
    let cam_fwd = Vec3::new(-rig.yaw.sin(), 0.0, -rig.yaw.cos());
    let cam_right = Vec3::new(rig.yaw.cos(), 0.0, -rig.yaw.sin());
    let desired_pos =
        car.pos - cam_fwd * dist + Vec3::Y * height + cam_right * (car.steer_vis * lateral_gain);
    let desired_look = car.pos + cam_fwd * look_dist + Vec3::Y * look_height;
    rig.pos = desired_pos;
    if !snap {
        let k_look = 1.0 - (-8.0 * dt).exp();
        let k_fov = 1.0 - (-5.0 * dt).exp();
        rig.look = rig.look.lerp(desired_look, k_look);
        rig.fov += (target_fov - rig.fov) * k_fov;
    }
    rig.fov = rig.fov.clamp(40.0, 100.0);

    // Shake from impacts, off-road rumble and boost.
    let amp = race.shake
        + if car.offroad && race.phase == RacePhase::Racing {
            0.042
        } else {
            0.0
        }
        + if boosting { 0.018 } else { 0.0 };
    let shake = Vec3::new(
        (elapsed * 71.3).sin() + 0.5 * (elapsed * 37.1).sin(),
        (elapsed * 63.7 + 1.3).sin(),
        (elapsed * 53.1 + 2.1).sin(),
    ) * amp;

    let shake_look = Vec3::new(
        (elapsed * 67.9 + 0.7).sin(),
        (elapsed * 59.3 + 2.4).sin(),
        (elapsed * 47.7 + 1.1).sin(),
    ) * amp
        * 1.4;

    transform.translation = rig.pos + shake;
    transform.look_at(rig.look + shake_look, Vec3::Y);
    if let Projection::Perspective(p) = &mut *projection {
        p.fov = rig.fov.to_radians();
    }

    race.shake *= (-dt * 4.0).exp();
}
