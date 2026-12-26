//! Builds the whole static world: sky, lighting, circuit meshes, barriers, gates,
//! grandstands, trees, hills and mountains. Everything is generated procedurally.

use std::f32::consts::TAU;

use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;

use crate::track::{BottleKind, HALF_WIDTH, NitrousBottles, SHOULDER_WIDTH, Track, WALL_OFFSET};
use crate::util::{MeshBuilder, Rng32, hex, linear, shade};

const SKY_RADIUS: f32 = 2000.0;

/// Direction from the scene toward the setting sun.
pub const SUN_DIR: Vec3 = Vec3::new(-0.54, 0.135, -0.82);

struct Frame {
    pos: Vec3,
    tangent: Vec3,
    right: Vec3,
    yaw: f32,
}

impl Frame {
    fn at(track: &Track, idx: usize) -> Self {
        let s = &track.samples[idx];
        Self {
            pos: s.pos,
            tangent: s.tangent,
            right: s.right,
            yaw: (-s.tangent.x).atan2(-s.tangent.z),
        }
    }

    fn place(&self, lateral: f32, height: f32, along: f32) -> Vec3 {
        self.pos + self.right * lateral + Vec3::Y * height + self.tangent * along
    }
}

/// Add a top-facing strip quad spanning lateral offsets `lat_min..lat_max`
/// between samples `i` and `j` at height `y`.
#[allow(clippy::too_many_arguments)]
fn top_strip(
    mb: &mut MeshBuilder,
    track: &Track,
    i: usize,
    j: usize,
    lat_min: f32,
    lat_max: f32,
    y: f32,
    c_min: [f32; 4],
    c_max: [f32; 4],
) {
    let a = &track.samples[i];
    let b = &track.samples[j];
    let p0 = a.pos + a.right * lat_min + Vec3::Y * y;
    let p1 = a.pos + a.right * lat_max + Vec3::Y * y;
    let p2 = b.pos + b.right * lat_max + Vec3::Y * y;
    let p3 = b.pos + b.right * lat_min + Vec3::Y * y;
    mb.quad_grad(p0, p1, p2, p3, Vec3::Y, c_min, c_max, c_max, c_min);
}

/// Top-facing quad centred on sample `s` covering `lat_min..lat_max` across
/// and `along0..along1` along the tangent.
#[allow(clippy::too_many_arguments)]
fn local_patch(
    mb: &mut MeshBuilder,
    s: &crate::track::TrackSample,
    lat_min: f32,
    lat_max: f32,
    along0: f32,
    along1: f32,
    y: f32,
    color: [f32; 4],
) {
    let up = Vec3::Y * y;
    let p0 = s.pos + s.right * lat_min + s.tangent * along0 + up;
    let p1 = s.pos + s.right * lat_max + s.tangent * along0 + up;
    let p2 = s.pos + s.right * lat_max + s.tangent * along1 + up;
    let p3 = s.pos + s.right * lat_min + s.tangent * along1 + up;
    mb.quad(p0, p1, p2, p3, Vec3::Y, color);
}

pub fn setup_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    track: Res<Track>,
    bottles: Res<NitrousBottles>,
) {
    setup_sky_and_light(&mut commands, &mut meshes, &mut materials, &track);
    setup_ground(&mut commands, &mut meshes, &mut materials);

    let neon_handles = TrackNeon {
        pink: neon(&mut materials, hex("ff2f92"), 7.5),
        cyan: neon(&mut materials, hex("22e6ff"), 7.5),
        orange: neon(&mut materials, hex("ff8a3d"), 7.0),
        yellow: neon(&mut materials, hex("ffd447"), 6.5),
    };

    setup_track_meshes(
        &mut commands,
        &mut meshes,
        &mut materials,
        &track,
        &neon_handles,
    );
    setup_gates_and_stands(
        &mut commands,
        &mut meshes,
        &mut materials,
        &track,
        &neon_handles,
    );
    setup_bottles(&mut commands, &mut meshes, &mut materials, &track, &bottles);
    setup_scenery(&mut commands, &mut meshes, &mut materials, &track);
}

// ---------------------------------------------------------------------------
// Materials
// ---------------------------------------------------------------------------

fn lit(
    materials: &mut Assets<StandardMaterial>,
    color: Color,
    roughness: f32,
    metallic: f32,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: color,
        perceptual_roughness: roughness,
        metallic,
        ..default()
    })
}

fn vertex_lit(
    materials: &mut Assets<StandardMaterial>,
    roughness: f32,
    metallic: f32,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: roughness,
        metallic,
        ..default()
    })
}

fn neon(
    materials: &mut Assets<StandardMaterial>,
    color: Color,
    strength: f32,
) -> Handle<StandardMaterial> {
    let c = color.to_linear();
    materials.add(StandardMaterial {
        base_color: shade(color, 0.35),
        emissive: LinearRgba::new(c.red * strength, c.green * strength, c.blue * strength, 1.0),
        perceptual_roughness: 0.35,
        metallic: 0.1,
        ..default()
    })
}

// ---------------------------------------------------------------------------
// Sky, sun, lighting
// ---------------------------------------------------------------------------

fn sky_color(y01: f32) -> Color {
    // Stops in sRGB: warm sunset horizon climbing through rose and violet to navy.
    const STOPS: &[(f32, (f32, f32, f32))] = &[
        (0.0, (1.0, 0.58, 0.30)),
        (0.07, (1.0, 0.44, 0.42)),
        (0.17, (0.88, 0.30, 0.55)),
        (0.34, (0.52, 0.24, 0.68)),
        (0.56, (0.20, 0.16, 0.58)),
        (0.78, (0.07, 0.09, 0.36)),
        (1.0, (0.025, 0.035, 0.16)),
    ];
    if y01 < 0.0 {
        let t = (-y01 * 3.0).clamp(0.0, 1.0);
        let a = (1.0, 0.70, 0.42);
        let b = (0.28, 0.16, 0.31);
        return Color::srgb(
            a.0 + (b.0 - a.0) * t,
            a.1 + (b.1 - a.1) * t,
            a.2 + (b.2 - a.2) * t,
        );
    }
    let t = y01.clamp(0.0, 1.0);
    for w in STOPS.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t <= t1 {
            let k = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            return Color::srgb(
                c0.0 + (c1.0 - c0.0) * k,
                c0.1 + (c1.1 - c0.1) * k,
                c0.2 + (c1.2 - c0.2) * k,
            );
        }
    }
    Color::srgb(0.035, 0.045, 0.15)
}

fn setup_sky_and_light(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    // Inverted gradient dome, painted with vertex colours.
    let mut dome = Sphere::new(SKY_RADIUS).mesh().uv(64, 32);
    let colors: Vec<[f32; 4]> = match dome.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) => positions
            .iter()
            .map(|p| {
                let y01 = p[1] / SKY_RADIUS;
                linear(sky_color(y01))
            })
            .collect(),
        _ => Vec::new(),
    };
    if !colors.is_empty() {
        dome.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
    let dome_mesh = meshes.add(dome);
    let dome_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Mesh3d(dome_mesh),
        MeshMaterial3d(dome_mat),
        Transform::from_translation(track.center),
        NotShadowCaster,
        NotShadowReceiver,
    ));

    // The sun: a hot emissive disc hanging over the horizon; bloom does the glowing.
    let sun_dir = SUN_DIR.normalize();
    let sun_pos = track.center + sun_dir * (SKY_RADIUS * 0.72);
    let sun_mat = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(7.5, 1.45, 0.11),
        fog_enabled: false,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(70.0).mesh().uv(32, 16))),
        MeshMaterial3d(sun_mat),
        Transform::from_translation(sun_pos),
        NotShadowCaster,
        NotShadowReceiver,
    ));

    // Warm directional sunset light with cascaded shadows around the camera.
    commands.spawn((
        DirectionalLight {
            color: hex("ffd2a1"),
            illuminance: 6_800.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_translation(track.center + sun_dir * 200.0)
            .looking_at(track.center, Vec3::Y),
        CascadeShadowConfigBuilder {
            num_cascades: 4,
            minimum_distance: 1.0,
            maximum_distance: 175.0,
            first_cascade_far_bound: 26.0,
            overlap_proportion: 0.15,
        }
        .build(),
    ));

    // Cool sky-fill from the opposite side of the sunset. It has no shadows and
    // keeps camera-facing surfaces colourful instead of muddy.
    commands.spawn((
        DirectionalLight {
            color: hex("a9b8ff"),
            illuminance: 2_300.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_translation(track.center + Vec3::new(110.0, 150.0, 170.0))
            .looking_at(track.center, Vec3::Y),
    ));

    commands.insert_resource(GlobalAmbientLight {
        color: hex("8a98ff"),
        brightness: 250.0,
        ..default()
    });
}

// ---------------------------------------------------------------------------
// Ground
// ---------------------------------------------------------------------------

fn setup_ground(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let ground_mat = materials.add(StandardMaterial {
        base_color: hex("1c6b5e"),
        perceptual_roughness: 1.0,
        metallic: 0.0,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(4200.0, 4200.0))),
        MeshMaterial3d(ground_mat),
        Transform::from_xyz(0.0, -0.12, 0.0),
    ));
}

// ---------------------------------------------------------------------------
// Circuit surfaces
// ---------------------------------------------------------------------------

fn setup_track_meshes(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
    neon_handles: &TrackNeon,
) {
    let n = track.len();
    let mut rng = Rng32::new(0xC1C1_7A11);

    // --- Road surface (vertex-coloured, slightly crowned) ------------------
    let mut road = MeshBuilder::new();
    let columns = [
        (-HALF_WIDTH, 0.014),
        (-HALF_WIDTH * 0.5, 0.032),
        (0.0, 0.042),
        (HALF_WIDTH * 0.5, 0.032),
        (HALF_WIDTH, 0.014),
    ];
    let column_tint = [1.16, 1.0, 0.93, 1.0, 1.16];
    let road_base = hex("25283a");
    for i in 0..n {
        let j = (i + 1) % n;
        let variation = rng.range(0.94, 1.06);
        for c in 0..4 {
            let (lat_a, y_a) = columns[c];
            let (lat_b, y_b) = columns[c + 1];
            let a = &track.samples[i];
            let b = &track.samples[j];
            let p0 = a.pos + a.right * lat_a + Vec3::Y * y_a;
            let p1 = a.pos + a.right * lat_b + Vec3::Y * y_b;
            let p2 = b.pos + b.right * lat_b + Vec3::Y * y_b;
            let p3 = b.pos + b.right * lat_a + Vec3::Y * y_a;
            let c0 = linear(shade(road_base, variation * column_tint[c]));
            let c1 = linear(shade(road_base, variation * column_tint[c + 1]));
            road.quad_grad(p0, p1, p2, p3, Vec3::Y, c0, c1, c1, c0);
        }
    }
    let road_mat = vertex_lit(materials, 0.82, 0.05);
    commands.spawn((
        Mesh3d(meshes.add(road.build())),
        MeshMaterial3d(road_mat),
        Name::new("Road"),
    ));

    // --- Run-off shoulders --------------------------------------------------
    let mut shoulder = MeshBuilder::new();
    let shoulder_base = hex("4a3144");
    for i in 0..n {
        let j = (i + 1) % n;
        let v = rng.range(0.86, 1.08);
        let col = linear(shade(shoulder_base, v));
        top_strip(
            &mut shoulder,
            track,
            i,
            j,
            -(HALF_WIDTH + SHOULDER_WIDTH),
            -HALF_WIDTH,
            0.008,
            col,
            col,
        );
        let v2 = rng.range(0.86, 1.08);
        let col2 = linear(shade(shoulder_base, v2));
        top_strip(
            &mut shoulder,
            track,
            i,
            j,
            HALF_WIDTH,
            HALF_WIDTH + SHOULDER_WIDTH,
            0.008,
            col2,
            col2,
        );
    }
    let shoulder_mat = vertex_lit(materials, 0.95, 0.0);
    commands.spawn((
        Mesh3d(meshes.add(shoulder.build())),
        MeshMaterial3d(shoulder_mat),
        Name::new("Shoulders"),
    ));

    // --- Lane markings, grid boxes and start/finish checker ----------------
    let mut markings = MeshBuilder::new();
    let edge_col = linear(hex("f4eee2"));
    let dash_col = linear(hex("ffd27a"));
    for i in 0..n {
        let j = (i + 1) % n;
        // Continuous edge lines.
        for (a, b) in [
            (HALF_WIDTH - 0.52, HALF_WIDTH - 0.27),
            (-(HALF_WIDTH - 0.27), -(HALF_WIDTH - 0.52)),
        ] {
            top_strip(&mut markings, track, i, j, a, b, 0.052, edge_col, edge_col);
        }
        // Dashed centre line.
        let s = i as f32 * track.spacing;
        if s % 9.0 < 3.8 {
            top_strip(
                &mut markings,
                track,
                i,
                j,
                -0.11,
                0.11,
                0.055,
                dash_col,
                dash_col,
            );
        }
    }

    // Start/finish checkers: 2 rows along the track x 14 columns across.
    let s0 = &track.samples[0];
    let cols = 14usize;
    let span = (HALF_WIDTH - 0.9) * 2.0;
    let cell_w = span / cols as f32;
    let white = linear(hex("f6f2ea"));
    let black = linear(hex("14141d"));
    for row in 0..2 {
        let along0 = -0.85 + row as f32 * 0.85;
        let along1 = along0 + 0.85;
        for c in 0..cols {
            let lat0 = -(HALF_WIDTH - 0.9) + c as f32 * cell_w;
            let lat1 = lat0 + cell_w;
            let color = if (row + c) % 2 == 0 { white } else { black };
            local_patch(&mut markings, s0, lat0, lat1, along0, along1, 0.062, color);
        }
    }

    // Starting grid boxes.
    for slot in 0..crate::track::NUM_CARS {
        let (idx, pos, _yaw, _) = track.grid_slot(slot);
        let s = &track.samples[idx];
        let lat = track.lateral_at(pos, idx);
        local_patch(
            &mut markings,
            s,
            lat - 1.25,
            lat + 1.25,
            -0.14,
            0.14,
            0.06,
            edge_col,
        );
        // Small side ticks framing the slot.
        for side in [-1.32f32, 1.32] {
            local_patch(
                &mut markings,
                s,
                lat + side - 0.07,
                lat + side + 0.07,
                -0.85,
                0.45,
                0.06,
                edge_col,
            );
        }
    }

    let markings_mat = vertex_lit(materials, 0.55, 0.0);
    commands.spawn((
        Mesh3d(meshes.add(markings.build())),
        MeshMaterial3d(markings_mat),
        Name::new("Markings"),
    ));

    // --- Kerbs on corners --------------------------------------------------
    let mut kerbs = MeshBuilder::new();
    let kerb_red = linear(hex("ff3d52"));
    let kerb_white = linear(hex("f7f3ec"));
    for i in 0..n {
        let j = (i + 1) % n;
        let curved =
            track.samples[i].curvature.abs() > 0.0038 || track.samples[j].curvature.abs() > 0.0038;
        if !curved {
            continue;
        }
        let col = if (i / 2) % 2 == 0 {
            kerb_red
        } else {
            kerb_white
        };
        for (a, b) in [
            (HALF_WIDTH - 0.05, HALF_WIDTH + 0.72),
            (-(HALF_WIDTH + 0.72), -(HALF_WIDTH - 0.05)),
        ] {
            top_strip(&mut kerbs, track, i, j, a, b, 0.066, col, col);
        }
    }
    let kerbs_mat = vertex_lit(materials, 0.5, 0.0);
    commands.spawn((
        Mesh3d(meshes.add(kerbs.build())),
        MeshMaterial3d(kerbs_mat),
        Name::new("Kerbs"),
    ));

    // --- Barriers: dark wall body + neon rails ------------------------------
    let mut wall_body = MeshBuilder::new();
    let mut wall_neon_left = MeshBuilder::new();
    let mut wall_neon_right = MeshBuilder::new();
    let wall_tints = [hex("1b1c42"), hex("22234f"), hex("171834")];
    let white_v = [1.0, 1.0, 1.0, 1.0];

    for side in [-1.0f32, 1.0f32] {
        let wall_lat = side * WALL_OFFSET;
        let face_lat = side * (WALL_OFFSET - 0.18);
        for i in 0..n {
            let j = (i + 1) % n;
            let a = &track.samples[i];
            let b = &track.samples[j];
            let inward = -a.right * side;

            // Main dark barrier face.
            let col = linear(wall_tints[(i / 3) % wall_tints.len()]);
            let p0 = a.pos + a.right * face_lat + Vec3::Y * 0.0;
            let p1 = a.pos + a.right * face_lat + Vec3::Y * 1.04;
            let p2 = b.pos + b.right * face_lat + Vec3::Y * 1.04;
            let p3 = b.pos + b.right * face_lat + Vec3::Y * 0.0;
            wall_body.quad_grad(p0, p1, p2, p3, inward, col, col, col, col);

            // Top cap (dark).
            let cap = linear(hex("101128"));
            top_strip(
                &mut wall_body,
                track,
                i,
                j,
                wall_lat - 0.2,
                wall_lat + 0.2,
                1.05,
                cap,
                cap,
            );

            // Neon rail along the top edge.
            let (neon_mb, lat_min, lat_max) = if side < 0.0 {
                (&mut wall_neon_left, wall_lat - 0.16, wall_lat + 0.12)
            } else {
                (&mut wall_neon_right, wall_lat - 0.12, wall_lat + 0.16)
            };
            top_strip(
                neon_mb, track, i, j, lat_min, lat_max, 1.075, white_v, white_v,
            );

            // A thin glowing line lower down on the barrier face.
            let lp0 = a.pos + a.right * (face_lat - side * 0.015) + Vec3::Y * 0.42;
            let lp1 = a.pos + a.right * (face_lat - side * 0.015) + Vec3::Y * 0.56;
            let lp2 = b.pos + b.right * (face_lat - side * 0.015) + Vec3::Y * 0.56;
            let lp3 = b.pos + b.right * (face_lat - side * 0.015) + Vec3::Y * 0.42;
            neon_mb.quad(lp0, lp1, lp2, lp3, inward, white_v);
        }
    }

    let wall_mat = vertex_lit(materials, 0.55, 0.35);
    commands.spawn((
        Mesh3d(meshes.add(wall_body.build())),
        MeshMaterial3d(wall_mat),
        Name::new("Barriers"),
    ));

    commands.spawn((
        Mesh3d(meshes.add(wall_neon_left.build())),
        MeshMaterial3d(neon_handles.pink.clone()),
        Name::new("Neon Rail Left"),
    ));
    commands.spawn((
        Mesh3d(meshes.add(wall_neon_right.build())),
        MeshMaterial3d(neon_handles.cyan.clone()),
        Name::new("Neon Rail Right"),
    ));
}

// ---------------------------------------------------------------------------
// Nitrous bottles
// ---------------------------------------------------------------------------

const BOTTLE_SCALE: f32 = 0.9;
const BOTTLE_HOVER: f32 = 0.30;
const BOTTLE_BOB: f32 = 0.12;

#[derive(Resource)]
pub struct BottleMaterials {
    blue: Handle<StandardMaterial>,
    yellow: Handle<StandardMaterial>,
}

/// Root marker on a pick-up bottle entity.
#[derive(Component)]
pub struct BottleVisual {
    index: usize,
}

/// Marker on the bottle parts that share the blue/yellow skin.
#[derive(Component)]
pub struct BottlePaint {
    index: usize,
}

fn setup_bottles(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
    bottles: &NitrousBottles,
) {
    let blue = neon(materials, hex("2f8bff"), 5.5);
    let yellow = neon(materials, hex("ffd23f"), 5.5);
    let label = neon(materials, hex("f2fbff"), 2.4);
    let cap = lit(materials, hex("181b2b"), 0.4, 0.6);

    // Procedural bottle: body, shoulder, neck, valve cap and a bright label band.
    let body = meshes.add(Cylinder::new(0.28, 0.95));
    let shoulder = meshes.add(Cone::new(0.29, 0.32));
    let neck = meshes.add(Cylinder::new(0.13, 0.24));
    let valve = meshes.add(Cylinder::new(0.165, 0.14));
    let band = meshes.add(Cylinder::new(0.295, 0.30));

    for (index, spawn) in track.bottle_spawns.iter().enumerate() {
        let s = &track.samples[spawn.sample];
        let base_pos = s.pos + s.right * spawn.lateral;
        let slot = bottles.slots.get(index);
        let active = slot.is_some_and(|slot| slot.active);
        let skin = match slot.map(|slot| slot.kind).unwrap_or(BottleKind::Blue) {
            BottleKind::Blue => blue.clone(),
            BottleKind::Yellow => yellow.clone(),
        };
        commands
            .spawn((
                BottleVisual { index },
                Transform::from_translation(base_pos + Vec3::Y * BOTTLE_HOVER)
                    .with_scale(Vec3::splat(BOTTLE_SCALE)),
                if active {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                },
                Name::new("Nitrous Bottle"),
            ))
            .with_children(|bottle| {
                bottle.spawn((
                    Mesh3d(body.clone()),
                    MeshMaterial3d(skin.clone()),
                    Transform::from_xyz(0.0, 0.95, 0.0),
                    BottlePaint { index },
                ));
                bottle.spawn((
                    Mesh3d(shoulder.clone()),
                    MeshMaterial3d(skin.clone()),
                    Transform::from_xyz(0.0, 1.585, 0.0),
                    BottlePaint { index },
                ));
                bottle.spawn((
                    Mesh3d(neck.clone()),
                    MeshMaterial3d(skin),
                    Transform::from_xyz(0.0, 1.80, 0.0),
                    BottlePaint { index },
                ));
                bottle.spawn((
                    Mesh3d(valve.clone()),
                    MeshMaterial3d(cap.clone()),
                    Transform::from_xyz(0.0, 1.95, 0.0),
                ));
                bottle.spawn((
                    Mesh3d(band.clone()),
                    MeshMaterial3d(label.clone()),
                    Transform::from_xyz(0.0, 0.98, 0.0),
                ));
            });
    }

    commands.insert_resource(BottleMaterials { blue, yellow });
}

/// Show/hide bottles as they are collected and recolour respawned ones.
pub fn sync_bottles(
    bottles: Res<NitrousBottles>,
    mats: Res<BottleMaterials>,
    mut roots: Query<(&BottleVisual, &mut Visibility)>,
    mut paints: Query<(&BottlePaint, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    for (visual, mut visibility) in &mut roots {
        let active = bottles
            .slots
            .get(visual.index)
            .is_some_and(|slot| slot.active);
        let next = if active {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visibility != next {
            *visibility = next;
        }
    }
    for (paint, mut material) in &mut paints {
        let Some(slot) = bottles.slots.get(paint.index) else {
            continue;
        };
        let target = match slot.kind {
            BottleKind::Blue => &mats.blue,
            BottleKind::Yellow => &mats.yellow,
        };
        if material.0 != *target {
            material.0 = target.clone();
        }
    }
}

/// Spin and bob the bottles above their pick-up spots.
pub fn animate_bottles(
    time: Res<Time>,
    track: Res<Track>,
    mut roots: Query<(&BottleVisual, &mut Transform)>,
) {
    let t = time.elapsed_secs();
    for (visual, mut transform) in &mut roots {
        let Some(spawn) = track.bottle_spawns.get(visual.index) else {
            continue;
        };
        let s = &track.samples[spawn.sample];
        let phase = visual.index as f32 * 1.7;
        transform.translation = s.pos
            + s.right * spawn.lateral
            + Vec3::Y * (BOTTLE_HOVER + (t * 2.1 + phase).sin() * BOTTLE_BOB);
        transform.rotation = Quat::from_rotation_y(t * 1.5 + phase * 0.6);
    }
}

struct TrackNeon {
    pink: Handle<StandardMaterial>,
    cyan: Handle<StandardMaterial>,
    orange: Handle<StandardMaterial>,
    yellow: Handle<StandardMaterial>,
}

// ---------------------------------------------------------------------------
// Gates and grandstands
// ---------------------------------------------------------------------------

fn setup_gates_and_stands(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
    neon_handles: &TrackNeon,
) {
    let dark_metal = lit(materials, hex("1a1c3a"), 0.45, 0.65);
    let pillar_mesh = meshes.add(Cuboid::new(0.8, 8.2, 0.8));
    let beam_mesh = meshes.add(Cuboid::new(1.0, 0.85, 0.95));
    let glow_mesh = meshes.add(Cuboid::new(1.0, 0.16, 0.2));
    let white_mesh = meshes.add(Cuboid::new(1.0, 0.58, 0.06));
    let gate_colors = [
        neon_handles.cyan.clone(),
        neon_handles.pink.clone(),
        neon_handles.orange.clone(),
        neon_handles.cyan.clone(),
        neon_handles.yellow.clone(),
    ];

    let n = track.len();
    for (k, color) in gate_colors.iter().enumerate() {
        let idx = ((k as f32 + 1.0) / 6.0 * n as f32) as usize % n;
        let frame = Frame::at(track, idx);
        let pillar_off = WALL_OFFSET + 1.15;
        let span = pillar_off * 2.0;
        let root_transform = Transform {
            translation: frame.pos,
            rotation: Quat::from_rotation_y(frame.yaw),
            scale: Vec3::ONE,
        };
        commands
            .spawn((
                root_transform,
                Visibility::default(),
                Name::new("Neon Gate"),
            ))
            .with_children(|p| {
                for side in [-1.0f32, 1.0] {
                    p.spawn((
                        Mesh3d(pillar_mesh.clone()),
                        MeshMaterial3d(dark_metal.clone()),
                        Transform::from_xyz(side * pillar_off, 4.1, 0.0),
                    ));
                    // Glowing cap on each pillar.
                    p.spawn((
                        Mesh3d(glow_mesh.clone()),
                        MeshMaterial3d(color.clone()),
                        Transform::from_xyz(side * pillar_off, 8.25, 0.0)
                            .with_scale(Vec3::new(0.95, 1.0, 1.0)),
                    ));
                }
                // Top beam.
                p.spawn((
                    Mesh3d(beam_mesh.clone()),
                    MeshMaterial3d(dark_metal.clone()),
                    Transform::from_xyz(0.0, 8.0, 0.0).with_scale(Vec3::new(span + 0.8, 1.0, 1.0)),
                ));
                // Neon strips on both faces of the beam.
                for z in [-0.32f32, 0.32] {
                    p.spawn((
                        Mesh3d(glow_mesh.clone()),
                        MeshMaterial3d(color.clone()),
                        Transform::from_xyz(0.0, 7.94, z).with_scale(Vec3::new(
                            span - 0.5,
                            1.0,
                            1.0,
                        )),
                    ));
                }
            });
    }

    // Start/finish gantry.
    let frame = Frame::at(track, 0);
    let pillar_off = WALL_OFFSET + 1.75;
    let gantry_transform = Transform {
        translation: frame.pos,
        rotation: Quat::from_rotation_y(frame.yaw),
        scale: Vec3::ONE,
    };
    let checker_white = lit(materials, hex("f4f1ea"), 0.6, 0.0);
    let checker_black = lit(materials, hex("14141d"), 0.6, 0.0);
    let gantry_pillar = meshes.add(Cuboid::new(0.9, 9.6, 0.9));
    let gantry_beam = meshes.add(Cuboid::new(1.0, 1.5, 1.25));
    let gantry_glow = meshes.add(Cuboid::new(1.0, 0.16, 0.2));
    let side_strip = meshes.add(Cuboid::new(0.32, 7.4, 0.07));

    commands
        .spawn((
            gantry_transform,
            Visibility::default(),
            Name::new("Start Gantry"),
        ))
        .with_children(|p| {
            for side in [-1.0f32, 1.0] {
                p.spawn((
                    Mesh3d(gantry_pillar.clone()),
                    MeshMaterial3d(dark_metal.clone()),
                    Transform::from_xyz(side * pillar_off, 4.8, 0.0),
                ));
                for z in [-0.47f32, 0.47] {
                    p.spawn((
                        Mesh3d(side_strip.clone()),
                        MeshMaterial3d(neon_handles.cyan.clone()),
                        Transform::from_xyz(side * pillar_off, 4.6, z),
                    ));
                }
            }
            // Beam.
            p.spawn((
                Mesh3d(gantry_beam.clone()),
                MeshMaterial3d(dark_metal.clone()),
                Transform::from_xyz(0.0, 9.15, 0.0).with_scale(Vec3::new(
                    pillar_off * 2.0 + 0.9,
                    1.0,
                    1.0,
                )),
            ));
            // Checker panels on both faces.
            let cols = 16usize;
            for face in [-1.0f32, 1.0] {
                for row in 0..2 {
                    for c in 0..cols {
                        let x = -8.0 + (c as f32 + 0.5) * 1.0;
                        let y = 9.15 + (row as f32 - 0.5) * 0.6;
                        let mat = if (row + c) % 2 == 0 {
                            checker_white.clone()
                        } else {
                            checker_black.clone()
                        };
                        p.spawn((
                            Mesh3d(white_mesh.clone()),
                            MeshMaterial3d(mat),
                            Transform::from_xyz(x, y, face * 0.65)
                                .with_scale(Vec3::new(1.0, 1.0, 1.0)),
                        ));
                    }
                }
            }
            // Glowing trim above and below the beam.
            for y in [8.34f32, 9.98] {
                for z in [-0.34f32, 0.34] {
                    p.spawn((
                        Mesh3d(gantry_glow.clone()),
                        MeshMaterial3d(neon_handles.orange.clone()),
                        Transform::from_xyz(0.0, y, z).with_scale(Vec3::new(
                            pillar_off * 2.0 + 0.2,
                            1.0,
                            1.0,
                        )),
                    ));
                }
            }
        });

    // Two grandstands flanking the start straight.
    let stand_base = meshes.add(Cuboid::new(9.6, 5.0, 26.0));
    let stand_roof = meshes.add(Cuboid::new(11.2, 0.4, 27.0));
    let stand_fascia = meshes.add(Cuboid::new(0.18, 0.5, 27.0));
    let stand_tier = meshes.add(Cuboid::new(0.14, 0.34, 25.0));
    let stand_mat = lit(materials, hex("1d2546"), 0.6, 0.3);
    let stand_roof_mat = lit(materials, hex("12142c"), 0.5, 0.5);
    let tier_mats = [
        neon(materials, hex("ff8a3d"), 2.2),
        neon(materials, hex("22e6ff"), 2.2),
        neon(materials, hex("ff2f92"), 2.2),
    ];

    // Kept clear of the showreel camera that orbits outside the grid.
    let stands = [(-46isize, 1.0f32), (30, -1.0), (58, 1.0)];
    for (offset, side) in stands {
        let idx = track.wrap(offset);
        let frame = Frame::at(track, idx);
        let center = frame.place(side * (WALL_OFFSET + 1.9 + 5.0), 0.0, 0.0);
        let facing_track_x = -side * 5.0;
        commands
            .spawn((
                Transform {
                    translation: center,
                    rotation: Quat::from_rotation_y(frame.yaw),
                    scale: Vec3::ONE,
                },
                Visibility::default(),
                Name::new("Grandstand"),
            ))
            .with_children(|p| {
                p.spawn((
                    Mesh3d(stand_base.clone()),
                    MeshMaterial3d(stand_mat.clone()),
                    Transform::from_xyz(0.0, 2.5, 0.0),
                ));
                p.spawn((
                    Mesh3d(stand_roof.clone()),
                    MeshMaterial3d(stand_roof_mat.clone()),
                    Transform::from_xyz(0.0, 6.35, 0.0),
                ));
                p.spawn((
                    Mesh3d(stand_fascia.clone()),
                    MeshMaterial3d(neon_handles.orange.clone()),
                    Transform::from_xyz(facing_track_x - side * 0.62, 6.05, 0.0),
                ));
                for (row, mat) in tier_mats.iter().enumerate() {
                    p.spawn((
                        Mesh3d(stand_tier.clone()),
                        MeshMaterial3d(mat.clone()),
                        Transform::from_xyz(
                            facing_track_x - side * 0.30,
                            1.9 + row as f32 * 1.35,
                            0.0,
                        ),
                    ));
                }
            });
    }
}

// ---------------------------------------------------------------------------
// Trees, rocks, hills and mountains
// ---------------------------------------------------------------------------

fn distance_to_track(track: &Track, p: Vec3) -> f32 {
    let mut best = f32::INFINITY;
    let n = track.len();
    // Checking every third sample is plenty for clearance.
    for i in (0..n).step_by(3) {
        let d = (track.samples[i].pos - p).length_squared();
        if d < best {
            best = d;
        }
    }
    best.sqrt()
}

fn setup_scenery(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    track: &Track,
) {
    let n = track.len();
    let mut rng = Rng32::new(0x5CE7_E2E5);

    // Shared meshes.
    let trunk_mesh = meshes.add(Cylinder::new(0.3, 2.8));
    let cone_mesh = meshes.add(Cone::new(1.0, 1.0));
    let blob_mesh = meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap());
    let rock_mesh = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());

    let trunk_mat = lit(materials, hex("6b4334"), 0.9, 0.0);
    let foliage_mats = [
        lit(materials, hex("12594e"), 0.85, 0.0),
        lit(materials, hex("1a7357"), 0.85, 0.0),
        lit(materials, hex("258a5f"), 0.85, 0.0),
        lit(materials, hex("34a56d"), 0.85, 0.0),
    ];
    let blossom_mats = [
        lit(materials, hex("ff5f95"), 0.8, 0.0),
        lit(materials, hex("e056c1"), 0.8, 0.0),
        lit(materials, hex("ff9558"), 0.8, 0.0),
    ];
    let rock_mats = [
        lit(materials, hex("6c6485"), 0.95, 0.0),
        lit(materials, hex("544e6d"), 0.95, 0.0),
    ];

    // --- Trees and rocks along both sides of the circuit -------------------
    let mut placed = 0usize;
    for i in (4..n).step_by(5) {
        for side in [-1.0f32, 1.0] {
            if placed >= 150 || !rng.chance(0.58) {
                continue;
            }
            let s = &track.samples[i];
            let lateral = side * rng.range(17.5, 58.0);
            let along = rng.range(-2.5, 2.5);
            let pos = s.pos + s.right * lateral + s.tangent * along;
            if distance_to_track(track, pos) < 15.5 {
                continue;
            }
            // Keep the start grid / gantry area open.
            let near_start = pos.distance(track.samples[0].pos) < 28.0
                || pos.distance(track.samples[track.wrap(-20)].pos) < 24.0;
            if near_start {
                continue;
            }
            let scale = rng.range(0.85, 1.38);
            let yaw = rng.range(0.0, TAU);
            let root = commands
                .spawn((
                    Transform {
                        translation: pos,
                        rotation: Quat::from_rotation_y(yaw),
                        scale: Vec3::splat(scale),
                    },
                    Visibility::default(),
                    Name::new("Tree"),
                ))
                .id();
            let _ = root;

            if rng.chance(0.58) {
                // Conifer: trunk + three stacked cones.
                let fol = rng.pick(&foliage_mats).clone();
                let layers = [(2.35, 3.7, 3.85), (1.8, 3.1, 5.55), (1.25, 2.5, 7.0)];
                commands.entity(root).with_children(|p| {
                    p.spawn((
                        Mesh3d(trunk_mesh.clone()),
                        MeshMaterial3d(trunk_mat.clone()),
                        Transform::from_xyz(0.0, 1.4, 0.0),
                    ));
                    for (r, h, y) in layers {
                        p.spawn((
                            Mesh3d(cone_mesh.clone()),
                            MeshMaterial3d(fol.clone()),
                            Transform::from_xyz(0.0, y, 0.0).with_scale(Vec3::new(r, h, r)),
                        ));
                    }
                });
            } else {
                // Broadleaf with chunky low-poly canopy; some are sunset-pink.
                let fol = if rng.chance(0.42) {
                    rng.pick(&blossom_mats).clone()
                } else {
                    rng.pick(&foliage_mats[1..]).clone()
                };
                let blobs = [
                    (Vec3::new(0.0, 5.3, 0.0), Vec3::new(2.5, 2.2, 2.5)),
                    (Vec3::new(1.5, 4.5, 0.5), Vec3::new(1.7, 1.5, 1.7)),
                    (Vec3::new(-1.3, 4.7, -0.6), Vec3::new(1.8, 1.6, 1.8)),
                ];
                commands.entity(root).with_children(|p| {
                    p.spawn((
                        Mesh3d(trunk_mesh.clone()),
                        MeshMaterial3d(trunk_mat.clone()),
                        Transform::from_xyz(0.0, 1.7, 0.0).with_scale(Vec3::new(1.15, 1.25, 1.15)),
                    ));
                    for (at, size) in blobs {
                        p.spawn((
                            Mesh3d(blob_mesh.clone()),
                            MeshMaterial3d(fol.clone()),
                            Transform::from_translation(at).with_scale(size),
                        ));
                    }
                });
            }
            placed += 1;
        }
    }

    // Rocks.
    let mut rocks = 0usize;
    for i in (9..n).step_by(11) {
        for side in [-1.0f32, 1.0] {
            if rocks >= 34 || !rng.chance(0.45) {
                continue;
            }
            let s = &track.samples[i];
            let lateral = side * rng.range(14.8, 38.0);
            let pos = s.pos + s.right * lateral + s.tangent * rng.range(-3.0, 3.0);
            if distance_to_track(track, pos) < 14.0 {
                continue;
            }
            let sx = rng.range(1.1, 2.9);
            let sy = rng.range(0.7, 1.7);
            let sz = rng.range(1.1, 2.9);
            commands.spawn((
                Mesh3d(rock_mesh.clone()),
                MeshMaterial3d(rng.pick(&rock_mats).clone()),
                Transform::from_translation(pos + Vec3::Y * (sy * 0.35))
                    .with_rotation(Quat::from_euler(
                        EulerRot::XYZ,
                        rng.range(-0.3, 0.3),
                        rng.range(0.0, TAU),
                        rng.range(-0.3, 0.3),
                    ))
                    .with_scale(Vec3::new(sx, sy, sz)),
                Name::new("Rock"),
            ));
            rocks += 1;
        }
    }

    // --- Flattened rolling hills in the mid-distance -----------------------
    let hill_mats = [
        lit(materials, hex("1d5e59"), 1.0, 0.0),
        lit(materials, hex("277064"), 1.0, 0.0),
        lit(materials, hex("315e76"), 1.0, 0.0),
        lit(materials, hex("484988"), 1.0, 0.0),
    ];
    for k in 0..16 {
        let angle = k as f32 / 16.0 * TAU + rng.range(-0.14, 0.14);
        let radius = rng.range(38.0, 78.0);
        let distance = 295.0 + radius + rng.range(0.0, 95.0);
        let height = radius * rng.range(0.42, 0.72);
        let dir = Vec3::new(angle.cos(), 0.0, angle.sin());
        let pos = track.center + dir * distance + Vec3::Y * (height * 0.5 - 2.0);
        commands.spawn((
            Mesh3d(cone_mesh.clone()),
            MeshMaterial3d(rng.pick(&hill_mats).clone()),
            Transform::from_translation(pos)
                .with_rotation(Quat::from_rotation_y(rng.range(0.0, TAU)))
                .with_scale(Vec3::new(radius, height, radius * rng.range(0.85, 1.25))),
            Name::new("Hill"),
        ));
    }

    // --- Distant mountains silhouetted against the sunset ------------------
    let mountain_mats = [
        lit(materials, hex("4a437f"), 1.0, 0.0),
        lit(materials, hex("5a4d92"), 1.0, 0.0),
        lit(materials, hex("6b5aa5"), 1.0, 0.0),
        lit(materials, hex("3f3b77"), 1.0, 0.0),
    ];
    for k in 0..20 {
        let angle = k as f32 / 20.0 * TAU + rng.range(-0.10, 0.10);
        let radius = rng.range(72.0, 128.0);
        let distance = 640.0 + radius + rng.range(0.0, 380.0);
        let mut height = radius * rng.range(0.60, 0.95);
        let dir = Vec3::new(angle.cos(), 0.0, angle.sin());
        // Leave a low saddle where the sun sets so it stays visible above the ridge.
        let sun_az = Vec3::new(SUN_DIR.x, 0.0, SUN_DIR.z).normalize();
        let near_sun = dir.dot(sun_az) > 0.965;
        if near_sun {
            height *= 0.45;
        }
        let perp = Vec3::new(-angle.sin(), 0.0, angle.cos());
        let pos = track.center + dir * distance + Vec3::Y * (height * 0.5 - 3.0);
        let mat = rng.pick(&mountain_mats).clone();
        commands.spawn((
            Mesh3d(cone_mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(pos)
                .with_rotation(Quat::from_rotation_y(rng.range(0.0, TAU)))
                .with_scale(Vec3::new(radius, height, radius * rng.range(0.9, 1.3))),
            Name::new("Mountain"),
        ));
        // A smaller shoulder peak makes the silhouette less uniform.
        if !near_sun && rng.chance(0.75) {
            let r2 = radius * rng.range(0.55, 0.78);
            let h2 = height * rng.range(0.55, 0.82);
            let off = perp * rng.range(-0.85, 0.85) * radius + dir * rng.range(-0.2, 0.25) * radius;
            commands.spawn((
                Mesh3d(cone_mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(
                    track.center + dir * distance + off + Vec3::Y * (h2 * 0.5 - 3.0),
                )
                .with_rotation(Quat::from_rotation_y(rng.range(0.0, TAU)))
                .with_scale(Vec3::new(r2, h2, r2)),
                Name::new("Mountain Shoulder"),
            ));
        }
    }
}
