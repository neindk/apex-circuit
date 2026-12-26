//! Small shared helpers: deterministic RNG, colours and a procedural mesh builder.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::Indices;
use bevy::prelude::*;
use bevy::render::render_resource::PrimitiveTopology;

/// Tiny deterministic xorshift RNG so the world looks the same every run.
#[derive(Debug)]
pub struct Rng32(u64);

impl Rng32 {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 16) as u32
    }

    /// Uniform float in `[0, 1)`.
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() as f32) / (u32::MAX as f32 + 1.0)
    }

    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.f32()
    }

    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[(self.next_u32() as usize) % items.len()]
    }
}

/// Parse an sRGB hex colour (RRGGBB or RRGGBBAA).
pub fn hex(value: &str) -> Color {
    Srgba::hex(value)
        .unwrap_or_else(|_| panic!("invalid colour literal: {value}"))
        .into()
}

/// Convert a colour to linear RGBA components for vertex colours.
pub fn linear(color: Color) -> [f32; 4] {
    let l = color.to_linear();
    [l.red, l.green, l.blue, l.alpha]
}

/// Adjust the brightness of a colour in sRGB space.
pub fn shade(color: Color, factor: f32) -> Color {
    let s = color.to_srgba();
    Color::srgb(
        (s.red * factor).clamp(0.0, 1.0),
        (s.green * factor).clamp(0.0, 1.0),
        (s.blue * factor).clamp(0.0, 1.0),
    )
}

/// Accumulates flat-shaded triangles with per-vertex colours.
pub struct MeshBuilder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl MeshBuilder {
    pub fn new() -> Self {
        Self {
            positions: Vec::new(),
            normals: Vec::new(),
            colors: Vec::new(),
            indices: Vec::new(),
        }
    }

    /// Add a quad. Vertices must be supplied counter-clockwise when seen from the front.
    pub fn quad(&mut self, p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, normal: Vec3, color: [f32; 4]) {
        self.quad_grad(p0, p1, p2, p3, normal, color, color, color, color);
    }

    /// Add a quad with a colour per corner.
    #[allow(clippy::too_many_arguments)]
    pub fn quad_grad(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        p3: Vec3,
        normal: Vec3,
        c0: [f32; 4],
        c1: [f32; 4],
        c2: [f32; 4],
        c3: [f32; 4],
    ) {
        let base = self.positions.len() as u32;
        let n = normal.normalize_or_zero().to_array();
        self.positions
            .extend([p0.to_array(), p1.to_array(), p2.to_array(), p3.to_array()]);
        self.normals.extend([n, n, n, n]);
        self.colors.extend([c0, c1, c2, c3]);
        self.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    pub fn build(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}
