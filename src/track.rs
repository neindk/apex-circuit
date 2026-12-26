//! Circuit geometry: a closed spline, arc-length resampled into evenly spaced frames.
//! Everything here is pure math so it can be unit tested without a GPU.

use bevy::prelude::*;

use crate::util::Rng32;

pub const HALF_WIDTH: f32 = 7.5;
pub const SHOULDER_WIDTH: f32 = 4.0;
/// Lateral offset of the barrier centre line.
pub const WALL_OFFSET: f32 = HALF_WIDTH + SHOULDER_WIDTH + 0.45;
/// How far a car's centre may stray before it touches the barrier.
pub const CAR_LATERAL_LIMIT: f32 = WALL_OFFSET - 1.05;
pub const NUM_CARS: usize = 6;

/// Control points (x, z) in metres, ordered clockwise on a top-down map.
/// The first section is the main start/finish straight, heading +X.
const CONTROL_POINTS: &[(f32, f32)] = &[
    (-100.0, 185.0),
    (-25.0, 184.0),
    (65.0, 182.0),
    (132.0, 158.0),
    (168.0, 104.0),
    (163.0, 45.0),
    (124.0, 0.0),
    (66.0, -16.0),
    (16.0, -56.0),
    (-40.0, -85.0),
    (-105.0, -75.0),
    (-160.0, -40.0),
    (-195.0, 10.0),
    (-196.0, 72.0),
    (-166.0, 122.0),
    (-138.0, 160.0),
];

/// The start/finish line sits where the spline crosses x = 0 on the bottom straight.
const START_X: f32 = 0.0;
const START_Z: f32 = 184.0;

#[derive(Clone, Debug)]
pub struct TrackSample {
    pub pos: Vec3,
    pub tangent: Vec3,
    pub right: Vec3,
    /// Signed curvature: positive means the track bends to the right.
    pub curvature: f32,
    /// Suggested lateral offset for an AI racing line.
    pub racing_line: f32,
}

/// A pick-up spot for a nitrous bottle on the circuit.
#[derive(Clone, Copy, Debug)]
pub struct BottleSpawn {
    pub sample: usize,
    pub lateral: f32,
}

/// Blue bottles restore a fixed share of the tank; yellow bottles fill it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BottleKind {
    Blue,
    Yellow,
}

/// How much of the nitro tank a blue bottle restores (2 seconds of boost).
pub const BLUE_BOTTLE_REFILL: f32 = 0.40;
/// Chance that a bottle spawns as the full-refill yellow variant.
pub const YELLOW_BOTTLE_CHANCE: f32 = 1.0 / 3.0;

#[derive(Clone, Copy, Debug)]
pub struct BottleSlot {
    pub kind: BottleKind,
    pub active: bool,
}

/// Runtime state of the nitrous bottles around the lap. Shared by all cars;
/// collected bottles stay gone until the player completes a lap.
#[derive(Resource, Debug)]
pub struct NitrousBottles {
    pub slots: Vec<BottleSlot>,
    rng: Rng32,
}

impl NitrousBottles {
    pub fn new(count: usize) -> Self {
        let mut bottles = Self {
            slots: Vec::new(),
            rng: Rng32::new(0x9E37_79B9_7F4A_7C15),
        };
        bottles.reset(count);
        bottles
    }

    /// Respawn every bottle and reroll its kind (about 1 in 3 are yellow).
    pub fn reset(&mut self, count: usize) {
        self.slots.clear();
        for _ in 0..count {
            let slot = self.roll_slot();
            self.slots.push(slot);
        }
    }

    /// Respawn all existing bottles for the next lap, rerolling their kinds.
    pub fn respawn_all(&mut self) {
        for i in 0..self.slots.len() {
            self.slots[i] = self.roll_slot();
        }
    }

    fn roll_slot(&mut self) -> BottleSlot {
        let kind = if self.rng.chance(YELLOW_BOTTLE_CHANCE) {
            BottleKind::Yellow
        } else {
            BottleKind::Blue
        };
        BottleSlot { kind, active: true }
    }
}

#[derive(Resource, Debug)]
pub struct Track {
    pub samples: Vec<TrackSample>,
    pub spacing: f32,
    pub center: Vec3,
    pub bounds_min: Vec2,
    pub bounds_max: Vec2,
    pub bottle_spawns: Vec<BottleSpawn>,
}

impl Track {
    pub fn new() -> Self {
        let n_control = CONTROL_POINTS.len();
        let raw_per_segment = 96usize;

        // 1. Sample the closed Catmull-Rom spline densely.
        let mut raw: Vec<Vec2> = Vec::with_capacity(n_control * raw_per_segment);
        for i in 0..n_control {
            let p0 = Vec2::from(CONTROL_POINTS[(i + n_control - 1) % n_control]);
            let p1 = Vec2::from(CONTROL_POINTS[i]);
            let p2 = Vec2::from(CONTROL_POINTS[(i + 1) % n_control]);
            let p3 = Vec2::from(CONTROL_POINTS[(i + 2) % n_control]);
            for k in 0..raw_per_segment {
                let t = k as f32 / raw_per_segment as f32;
                raw.push(catmull_rom(p0, p1, p2, p3, t));
            }
        }

        // 2. Arc-length resample at a uniform spacing.
        let mut raw_cum = Vec::with_capacity(raw.len() + 1);
        raw_cum.push(0.0f32);
        for i in 0..raw.len() {
            let a = raw[i];
            let b = raw[(i + 1) % raw.len()];
            raw_cum.push(raw_cum[i] + a.distance(b));
        }
        let total_raw = *raw_cum.last().unwrap();
        let n = ((total_raw / 1.55).round() as usize).max(240);
        let spacing = total_raw / n as f32;

        let mut uniform: Vec<Vec2> = Vec::with_capacity(n);
        let mut cursor = 0usize;
        for i in 0..n {
            let target = i as f32 * spacing;
            while cursor + 1 < raw_cum.len() - 1 && raw_cum[cursor + 1] < target {
                cursor += 1;
            }
            let seg_len = (raw_cum[cursor + 1] - raw_cum[cursor]).max(1e-5);
            let alpha = ((target - raw_cum[cursor]) / seg_len).clamp(0.0, 1.0);
            let a = raw[cursor % raw.len()];
            let b = raw[(cursor + 1) % raw.len()];
            uniform.push(a.lerp(b, alpha));
        }

        // 3. Rotate the loop so sample 0 is the start/finish line.
        let start = Vec2::new(START_X, START_Z);
        let start_i = uniform
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                a.distance_squared(start)
                    .partial_cmp(&b.distance_squared(start))
                    .unwrap()
            })
            .map(|(i, _)| i)
            .unwrap();
        uniform.rotate_left(start_i);

        // 4. Build frames, curvature and a smooth racing line.
        let mut raw_samples: Vec<TrackSample> = Vec::with_capacity(n);
        for i in 0..n {
            let prev = uniform[(i + n - 1) % n];
            let next = uniform[(i + 1) % n];
            let pos2 = uniform[i];
            let tangent2 = (next - prev).normalize_or_zero();
            let tangent = Vec3::new(tangent2.x, 0.0, tangent2.y);
            let right = Vec3::new(-tangent.z, 0.0, tangent.x);
            raw_samples.push(TrackSample {
                pos: Vec3::new(pos2.x, 0.0, pos2.y),
                tangent,
                right,
                curvature: 0.0,
                racing_line: 0.0,
            });
        }
        for i in 0..n {
            let prev_t = raw_samples[(i + n - 1) % n].tangent;
            let next_t = raw_samples[(i + 1) % n].tangent;
            let d = (next_t - prev_t) / (2.0 * spacing);
            let right = raw_samples[i].right;
            raw_samples[i].curvature = d.dot(right);
        }

        // Racing line: aim for the inside of the corner a few samples ahead,
        // smoothed so the line flows naturally from corner to corner.
        let mut curvature_smooth = vec![0.0f32; n];
        for i in 0..n {
            let mut acc = 0.0;
            for k in -4isize..=4 {
                acc += raw_samples[wrap(i as isize + k, n)].curvature;
            }
            curvature_smooth[i] = acc / 9.0;
        }
        for i in 0..n {
            let k = curvature_smooth[wrap(i as isize + 8, n)];
            raw_samples[i].racing_line = (k * 240.0).clamp(-3.3, 3.3);
        }

        // 5. Bounds, centre, nitrous bottle spawns.
        let mut min = Vec2::splat(f32::INFINITY);
        let mut max = Vec2::splat(f32::NEG_INFINITY);
        let mut center = Vec2::ZERO;
        for s in &raw_samples {
            let p = Vec2::new(s.pos.x, s.pos.z);
            min = min.min(p);
            max = max.max(p);
            center += p;
        }
        center /= n as f32;

        let mut bottle_spawns = Vec::new();
        for fraction in [0.13f32, 0.36, 0.57, 0.80] {
            let base = (fraction * n as f32) as isize;
            // Pick the straightest sample within a small window.
            let mut best = wrap(base, n);
            let mut best_k = f32::INFINITY;
            for d in -18isize..=18 {
                let idx = wrap(base + d, n);
                let mut k = 0.0;
                for j in -5isize..=5 {
                    k += raw_samples[wrap(idx as isize + j, n)].curvature.abs();
                }
                if k < best_k {
                    best_k = k;
                    best = idx;
                }
            }
            bottle_spawns.push(BottleSpawn {
                sample: best,
                lateral: 0.0,
            });
        }

        Self {
            samples: raw_samples,
            spacing,
            center: Vec3::new(center.x, 0.0, center.y),
            bounds_min: min,
            bounds_max: max,
            bottle_spawns,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    #[inline]
    pub fn wrap(&self, i: isize) -> usize {
        wrap(i, self.samples.len())
    }

    /// Find the closest sample near `hint` (local search, wraps around the loop).
    pub fn nearest(&self, pos: Vec3, hint: usize, window: isize) -> usize {
        let mut best = hint;
        let mut best_d = f32::INFINITY;
        for d in -window..=window {
            let idx = self.wrap(hint as isize + d);
            let dist = self.samples[idx].pos.distance_squared(pos);
            if dist < best_d {
                best_d = dist;
                best = idx;
            }
        }
        best
    }

    /// Find the closest sample on the whole loop (used when teleporting).
    pub fn nearest_global(&self, pos: Vec3) -> usize {
        let mut best = 0;
        let mut best_d = f32::INFINITY;
        for (i, s) in self.samples.iter().enumerate() {
            let dist = s.pos.distance_squared(pos);
            if dist < best_d {
                best_d = dist;
                best = i;
            }
        }
        best
    }

    /// Lateral offset of a world position from the track centre at sample `idx`.
    pub fn lateral_at(&self, pos: Vec3, idx: usize) -> f32 {
        let s = &self.samples[idx];
        (pos - s.pos).dot(s.right)
    }

    /// Yaw that points an object's local -Z along the track tangent.
    pub fn yaw_of(&self, idx: usize) -> f32 {
        let t = self.samples[idx].tangent;
        (-t.x).atan2(-t.z)
    }

    /// Position on the starting grid. `slot` 0 is pole position, front-left.
    pub fn grid_slot(&self, slot: usize) -> (usize, Vec3, f32, f64) {
        let row = slot / 2;
        let col = slot % 2;
        let behind = 8.0 + row as f32 * 8.0;
        let lateral = if col == 0 { -2.35 } else { 2.35 };
        let samples_back = (behind / self.spacing).round() as isize;
        let idx = self.wrap(-samples_back);
        let s = &self.samples[idx];
        let pos = s.pos + s.right * lateral;
        let yaw = (-s.tangent.x).atan2(-s.tangent.z);
        // Continuous progress relative to the start line (negative = behind it).
        (idx, pos, yaw, -(behind / self.spacing) as f64)
    }
}

fn wrap(i: isize, n: usize) -> usize {
    i.rem_euclid(n as isize) as usize
}

fn catmull_rom(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f32) -> Vec2 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

/// Signed shortest step from sample `from` to sample `to` on a loop of size `n`.
#[inline]
pub fn loop_delta(from: usize, to: usize, n: usize) -> i32 {
    let mut d = to as i32 - from as i32;
    let half = (n / 2) as i32;
    if d > half {
        d -= n as i32;
    } else if d < -half {
        d += n as i32;
    }
    d
}

/// Smallest absolute distance between two sample indices on the loop.
#[inline]
pub fn loop_distance(a: usize, b: usize, n: usize) -> usize {
    loop_delta(a, b, n).unsigned_abs() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_is_sane() {
        let track = Track::new();
        let length = track.spacing * track.len() as f32;
        assert!(
            length > 800.0 && length < 1800.0,
            "unexpected length {length}"
        );
        assert!(track.len() >= 240);
        // Start line heads roughly +X.
        let s0 = &track.samples[0];
        assert!(s0.tangent.x > 0.85, "start tangent {:?}", s0.tangent);
        // Every sample is evenly spaced from its neighbours.
        for i in 0..track.len() {
            let a = track.samples[i].pos;
            let b = track.samples[(i + 1) % track.len()].pos;
            let d = a.distance(b);
            assert!(
                (d - track.spacing).abs() < 0.05,
                "spacing mismatch at {i}: {d} vs {}",
                track.spacing
            );
        }
        // No two distant parts of the track overlap.
        let n = track.len();
        for i in 0..n {
            for j in (i + 60)..n {
                if n - j + i < 60 {
                    continue;
                }
                let d = track.samples[i].pos.distance(track.samples[j].pos);
                assert!(d > 16.0, "track overlaps itself at {i} and {j}: {d}");
            }
        }
        assert_eq!(track.bottle_spawns.len(), 4);
    }

    #[test]
    fn bottles_respawn_and_reroll_with_about_one_in_three_yellow() {
        let mut bottles = NitrousBottles::new(300);
        assert_eq!(bottles.slots.len(), 300);
        assert!(bottles.slots.iter().all(|s| s.active));
        let yellow = bottles
            .slots
            .iter()
            .filter(|s| s.kind == BottleKind::Yellow)
            .count();
        let blue = 300 - yellow;
        assert!(blue > 0, "there should be blue bottles");
        assert!(yellow > 60 && yellow < 160, "yellow count {yellow}");
        // Collected bottles stay gone until the next lap.
        bottles.slots[0].active = false;
        bottles.slots[1].active = false;
        bottles.respawn_all();
        assert!(bottles.slots.iter().all(|s| s.active));
    }

    #[test]
    fn grid_slots_are_behind_the_line() {
        let track = Track::new();
        for slot in 0..NUM_CARS {
            let (idx, pos, _yaw, progress) = track.grid_slot(slot);
            assert!(progress < 0.0);
            assert!(idx > track.len() / 2);
            let lat = track.lateral_at(pos, idx);
            assert!(lat.abs() < 3.0);
        }
    }
}
