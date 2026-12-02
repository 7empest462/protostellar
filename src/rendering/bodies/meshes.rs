use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use std::f32::consts::PI;

use crate::simulation::components::{BodyType, CelestialBody};

use super::VisualAssets;

/// Recomputes smooth vertex normals for procedural meshes.
pub fn recompute_mesh_normals(mesh: &mut Mesh) {
    if let (Some(VertexAttributeValues::Float32x3(pos)), Some(Indices::U32(indices))) =
        (mesh.attribute(Mesh::ATTRIBUTE_POSITION), mesh.indices())
    {
        let mut normals = vec![Vec3::ZERO; pos.len()];
        for chunk in indices.chunks(3) {
            if let [c0, c1, c2] = chunk {
                let i0 = *c0 as usize;
                let i1 = *c1 as usize;
                let i2 = *c2 as usize;
                if let (Some(&p0), Some(&p1), Some(&p2)) = (pos.get(i0), pos.get(i1), pos.get(i2)) {
                    let v0 = Vec3::from_array(p0);
                    let v1 = Vec3::from_array(p1);
                    let v2 = Vec3::from_array(p2);
                    let normal = (v1 - v0).cross(v2 - v0);
                    if let Some(n) = normals.get_mut(i0) {
                        *n += normal;
                    }
                    if let Some(n) = normals.get_mut(i1) {
                        *n += normal;
                    }
                    if let Some(n) = normals.get_mut(i2) {
                        *n += normal;
                    }
                }
            }
        }
        let normalized: Vec<[f32; 3]> = normals
            .into_iter()
            .map(|n| n.normalize_or_zero().to_array())
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normalized);
    }
}

/// Specialized morphological features for procedural asteroids and comets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinorBodyMorphology {
    /// Classical elongated / potato triaxial ellipsoid (Eros / Ida / Gaspra).
    Potato,
    /// Top-shaped / diamond rubble pile with pronounced equatorial ridge (Bennu / Ryugu / Didymos).
    SpinningTopRubble,
    /// Sharp angular collisional fragment with planar cleavage facets (collisional debris).
    FacetedShard,
    /// Heavily cratered sub-hydrostatic irregular sphere with massive impact basins (Vesta / Pallas).
    CrateredSpheroid,
    /// Dumbbell / peanut contact binary with deep neck constriction (Kleopatra / Itokawa).
    ContactBinary,
    /// Flattened oblate disk / loaf with jagged irregular edge (Psyche / Hector).
    OblatePancake,
    /// Asymmetric dual-lobe comet with unequal lobes (67P / Churyumov-Gerasimenko, Arrokoth).
    CometBilobate,
    /// Smooth-waisted elongated bowling pin with rounded lobes (103P/Hartley 2, Borrelly).
    CometBowlingPin,
    /// Rugged pitted nucleus with steep-walled sublimation pit sinkholes (1P/Halley, Tempel 1).
    CometCrateredNucleus,
    /// Hyper-elongated razor splinter / interstellar needle (Shoemaker-Levy 9 fragments, Borisov).
    CometJaggedSplinter,
    /// Craggy tumbling multi-faceted irregular block (81P/Wild 2).
    CometIrregularEllipsoid,
}

/// Procedurally generates an irregular, non-spherical 3D minor body mesh with triaxial elongation,
/// multi-octave harmonic noise displacement, and specialized morphological features.
pub fn generate_irregular_minor_body_mesh(morphology: MinorBodyMorphology, seed: f32) -> Mesh {
    let mut sphere = Sphere::new(1.0)
        .mesh()
        .ico(4)
        .unwrap_or_else(|_| Sphere::new(1.0).mesh().uv(16, 10));
    let Some(VertexAttributeValues::Float32x3(positions)) =
        sphere.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return sphere;
    };

    let (elongation, noise_strength) = match morphology {
        MinorBodyMorphology::Potato => (Vec3::new(1.55, 0.95, 0.72), 0.28),
        MinorBodyMorphology::SpinningTopRubble => (Vec3::new(1.20, 1.30, 1.20), 0.24),
        MinorBodyMorphology::FacetedShard => (Vec3::new(1.40, 0.85, 0.90), 0.32),
        MinorBodyMorphology::CrateredSpheroid => (Vec3::new(1.08, 0.96, 1.02), 0.16),
        MinorBodyMorphology::ContactBinary => (Vec3::new(1.85, 0.82, 0.78), 0.22),
        MinorBodyMorphology::OblatePancake => (Vec3::new(1.45, 0.58, 1.25), 0.26),
        MinorBodyMorphology::CometBilobate => (Vec3::new(1.85, 0.82, 0.75), 0.22),
        MinorBodyMorphology::CometBowlingPin => (Vec3::new(0.85, 0.85, 1.95), 0.20),
        MinorBodyMorphology::CometCrateredNucleus => (Vec3::new(1.35, 0.95, 0.80), 0.34),
        MinorBodyMorphology::CometJaggedSplinter => (Vec3::new(0.50, 0.55, 2.30), 0.28),
        MinorBodyMorphology::CometIrregularEllipsoid => (Vec3::new(1.35, 1.10, 0.90), 0.28),
    };

    let mut new_positions = Vec::with_capacity(positions.len());
    let craters = [
        (Vec3::new(0.6, 0.7, 0.3).normalize(), 0.55f32, 0.18f32),
        (Vec3::new(-0.7, 0.2, 0.65).normalize(), 0.45f32, 0.14f32),
        (Vec3::new(0.1, -0.9, 0.4).normalize(), 0.60f32, 0.20f32),
        (Vec3::new(-0.4, -0.4, -0.8).normalize(), 0.38f32, 0.12f32),
    ];

    for p in positions {
        let v = Vec3::from_array(*p).normalize();

        let n1 = (v.x * 2.1 + seed).sin() * (v.y * 2.3).cos() * (v.z * 1.9 + seed * 0.5).sin();
        let n2 = (v.x * 4.7 - seed).cos() * (v.y * 5.1 + seed).sin() * (v.z * 4.3).cos();
        let n3 = (v.x * 9.3).sin() * (v.y * 8.7 - seed).cos() * (v.z * 9.8 + seed).sin();
        let noise = n1 * 0.55 + n2 * 0.30 + n3 * 0.15;

        let mut r = 1.0 + noise * noise_strength;

        match morphology {
            MinorBodyMorphology::SpinningTopRubble => {
                let eq_factor = (-v.y * v.y / 0.08).exp();
                r *= 0.85 + eq_factor * 0.40;
            }
            MinorBodyMorphology::FacetedShard => {
                let planes = [
                    Vec3::new(0.65, 0.75, 0.10).normalize(),
                    Vec3::new(-0.70, 0.30, 0.65).normalize(),
                    Vec3::new(0.20, -0.80, -0.55).normalize(),
                ];
                for pl in planes {
                    let d = v.dot(pl);
                    if d > 0.45 {
                        r *= 1.0 - (d - 0.45) * 0.65;
                    }
                }
            }
            MinorBodyMorphology::CrateredSpheroid => {
                let sp_dir = Vec3::new(0.05, -0.98, 0.10).normalize();
                let sp_ang = v.dot(sp_dir).clamp(-1.0, 1.0).acos();
                if sp_ang < 0.85 {
                    let sp_dist = sp_ang / 0.85;
                    let sp_basin = (1.0 - sp_dist * sp_dist).powf(1.8) * 0.28;
                    let central_peak = if sp_dist < 0.35 {
                        (1.0 - sp_dist / 0.35).powi(2) * 0.12
                    } else {
                        0.0
                    };
                    r -= sp_basin;
                    r += central_peak;
                }
            }
            MinorBodyMorphology::ContactBinary => {
                let waist = (v.x * PI).cos().abs();
                let neck = 1.0 - 0.50 * (1.0 - waist).powi(2);
                r *= neck;
            }
            MinorBodyMorphology::OblatePancake => {
                let azimuth = v.z.atan2(v.x);
                let edge_wave = (azimuth * 5.0 + seed).sin() * 0.12;
                r += edge_wave * (1.0 - v.y.abs());
            }
            MinorBodyMorphology::CometBilobate => {
                let neck = (-((v.z - 0.12).powi(2)) / 0.09).exp();
                r *= 1.0 - neck * 0.42;
                if v.z > 0.12 {
                    r *= 1.15;
                } else {
                    r *= 0.95;
                }
            }
            MinorBodyMorphology::CometBowlingPin => {
                let waist = (v.z * 1.5 * PI).sin().abs();
                r *= 0.78 + 0.32 * waist;
            }
            MinorBodyMorphology::CometCrateredNucleus => {
                let pit_vents = [
                    (Vec3::new(0.4, 0.8, 0.4).normalize(), 0.45f32, 0.28f32),
                    (Vec3::new(-0.6, -0.3, 0.7).normalize(), 0.50f32, 0.25f32),
                    (Vec3::new(0.2, -0.8, -0.5).normalize(), 0.40f32, 0.24f32),
                ];
                for (pv_dir, pv_rad, pv_depth) in pit_vents {
                    let ang = v.dot(pv_dir).clamp(-1.0, 1.0).acos();
                    if ang < pv_rad {
                        let norm_d = ang / pv_rad;
                        let pit = (1.0 - norm_d * norm_d).sqrt() * pv_depth;
                        r -= pit;
                    }
                }
            }
            MinorBodyMorphology::CometJaggedSplinter => {
                let fluting = (v.y.atan2(v.x) * 6.0 + seed).cos() * 0.16;
                r += fluting;
            }
            MinorBodyMorphology::CometIrregularEllipsoid | MinorBodyMorphology::Potato => {
                for (c_dir, c_rad, c_depth) in craters {
                    let angle = v.dot(c_dir).clamp(-1.0, 1.0).acos();
                    if angle < c_rad {
                        let norm_dist = angle / c_rad;
                        let bowl = (1.0 - norm_dist * norm_dist).powf(1.5);
                        let rim = if norm_dist > 0.75 {
                            ((norm_dist - 0.75) / 0.25 * PI).sin() * 0.05
                        } else {
                            0.0
                        };
                        r -= bowl * c_depth;
                        r += rim;
                    }
                }
            }
        }

        let shaped = v * elongation * r;
        new_positions.push(shaped.to_array());
    }

    sphere.insert_attribute(Mesh::ATTRIBUTE_POSITION, new_positions);
    recompute_mesh_normals(&mut sphere);
    sphere
}

/// Backwards-compatible asteroid generator forwarding to `generate_irregular_minor_body_mesh`.
pub fn generate_irregular_asteroid_mesh(
    _elongation: Vec3,
    _noise_strength: f32,
    is_bilobate: bool,
    seed: f32,
) -> Mesh {
    if is_bilobate {
        generate_irregular_minor_body_mesh(MinorBodyMorphology::CometBilobate, seed)
    } else {
        generate_irregular_minor_body_mesh(MinorBodyMorphology::Potato, seed)
    }
}

/// Procedurally generates a volumetric conical lighthouse beam mesh for the Pulsar.
pub fn generate_pulsar_beam_mesh() -> Mesh {
    let rings = 32;
    let sectors = 48;
    let base_radius = 0.0004;
    let max_radius = 6.5;
    let total_length = 50.0;

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for i in 0..=rings {
        let t = i as f32 / rings as f32;
        let y = t * total_length;
        let r = base_radius + (max_radius - base_radius) * t.powf(1.10);

        let axial_fade = if t < 0.04 {
            0.65 + (t / 0.04) * 0.35
        } else {
            ((1.0 - t) / 0.96).powf(1.4)
        };

        for j in 0..=sectors {
            let u = j as f32 / sectors as f32;
            let theta = u * 2.0 * PI;

            let x = theta.cos() * r;
            let z = theta.sin() * r;

            positions.push([x, y, z]);
            normals.push([theta.cos(), 0.1, theta.sin()]);
            uvs.push([u, t]);

            let ray_striation = (theta * 8.0).cos().powi(2) * 0.4 + 0.6;
            let alpha = (axial_fade * ray_striation * 0.75).clamp(0.0, 1.0);
            colors.push([1.0, 1.0, 1.0, alpha]);
        }
    }

    for i in 0..rings {
        for j in 0..sectors {
            let row1 = (i * (sectors + 1) + j) as u32;
            let row2 = ((i + 1) * (sectors + 1) + j) as u32;

            indices.push(row1);
            indices.push(row2);
            indices.push(row1 + 1);

            indices.push(row1 + 1);
            indices.push(row2);
            indices.push(row2 + 1);
        }
    }

    let core_steps = 32;
    let core_subdivisions = 16;
    for i in 0..=core_steps {
        let t = i as f32 / core_steps as f32;
        let y = t * total_length * 0.85;
        let r = 0.00015 + 0.14 * t;
        let alpha = (1.0 - t).powi(2) * 0.95;

        for j in 0..=core_subdivisions {
            let u = j as f32 / core_subdivisions as f32;
            let theta = u * 2.0 * PI;
            let x = theta.cos() * r;
            let z = theta.sin() * r;

            positions.push([x, y, z]);
            normals.push([theta.cos(), 0.0, theta.sin()]);
            uvs.push([u, t]);
            colors.push([1.0, 1.0, 1.0, alpha]);
        }
    }

    let core_offset = ((rings + 1) * (sectors + 1)) as u32;
    for i in 0..core_steps {
        for j in 0..core_subdivisions {
            let row1 = core_offset + (i * (core_subdivisions + 1) + j) as u32;
            let row2 = core_offset + ((i + 1) * (core_subdivisions + 1) + j) as u32;

            indices.push(row1);
            indices.push(row2);
            indices.push(row1 + 1);

            indices.push(row1 + 1);
            indices.push(row2);
            indices.push(row2 + 1);
        }
    }

    let fan_offset = positions.len() as u32;
    positions.push([0.0, 0.0, 0.0]);
    normals.push([0.0, -1.0, 0.0]);
    uvs.push([0.5, 0.5]);
    colors.push([1.0, 1.0, 1.0, 0.9]);

    for j in 0..sectors {
        let theta = (j as f32 / sectors as f32) * 2.0 * PI;
        let p_end = [
            theta.cos() * max_radius * 1.05,
            total_length,
            theta.sin() * max_radius * 1.05,
        ];
        positions.push(p_end);
        normals.push([theta.cos(), 0.2, theta.sin()]);
        uvs.push([j as f32 / sectors as f32, 1.0]);
        colors.push([1.0, 1.0, 1.0, 0.15]);
    }

    for j in 0..sectors {
        let v1 = fan_offset;
        let v2 = fan_offset + 1 + j as u32;
        let v3 = fan_offset + 1 + ((j + 1) % sectors) as u32;
        indices.push(v1);
        indices.push(v2);
        indices.push(v3);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Procedurally generates a razor-thin equatorial plasma ring mesh for active Magnetars.
pub fn generate_magnetar_ring_mesh() -> Mesh {
    let r_inner = 0.045f32;
    let r_outer = 0.420f32;
    let segments = 64;

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity((segments + 1) * 2);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity((segments + 1) * 2);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity((segments + 1) * 2);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity((segments + 1) * 2);
    let mut indices: Vec<u32> = Vec::with_capacity(segments * 6);

    for i in 0..=segments {
        let theta = (i as f32 / segments as f32) * 2.0 * PI;
        let cos_t = theta.cos();
        let sin_t = theta.sin();

        positions.push([cos_t * r_inner, 0.0, sin_t * r_inner]);
        positions.push([cos_t * r_outer, 0.0, sin_t * r_outer]);

        normals.push([0.0, 1.0, 0.0]);
        normals.push([0.0, 1.0, 0.0]);

        uvs.push([0.0, i as f32 / segments as f32]);
        uvs.push([1.0, i as f32 / segments as f32]);

        colors.push([1.0, 1.0, 1.0, 0.95]);
        colors.push([1.0, 1.0, 1.0, 0.10]);

        if i < segments {
            let base = (i * 2) as u32;
            indices.push(base);
            indices.push(base + 1);
            indices.push(base + 2);

            indices.push(base + 1);
            indices.push(base + 3);
            indices.push(base + 2);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Procedurally generates a 3D magnetic field loop mesh (poloidal magnetic flux tube bundle).
/// Constructed as an axisymmetric dipole field with multiple concentric radial L-shell tiers
/// evenly distributed around all azimuths, ensuring balanced magnetic symmetry in all directions.
pub fn generate_magnetar_field_loops_mesh() -> Mesh {
    let tiers: [f32; 4] = [1.2, 2.4, 3.8, 5.5];
    let num_azimuths = 8;
    let points_per_loop = 64;
    let ribbon_width = 0.012;

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for (tier_idx, &l_max) in tiers.iter().enumerate() {
        let tier_fraction = tier_idx as f32 / (tiers.len() - 1) as f32;
        let loop_fade = (1.0 - tier_fraction * 0.45).clamp(0.4, 1.0);

        for a in 0..num_azimuths {
            let phi = (a as f32 / num_azimuths as f32) * 2.0 * PI;
            let cos_phi = phi.cos();
            let sin_phi = phi.sin();

            let loop_start_idx = positions.len() as u32;

            for p in 0..=points_per_loop {
                let t = p as f32 / points_per_loop as f32;
                let theta = t * PI;

                let sin_t = theta.sin();
                let cos_t = theta.cos();

                let r = (l_max * sin_t.powi(2)).max(0.015);
                let y = r * cos_t;
                let rho = r * sin_t;

                let x = rho * cos_phi;
                let z = rho * sin_phi;

                let binormal_x = -sin_phi * ribbon_width;
                let binormal_z = cos_phi * ribbon_width;

                positions.push([x - binormal_x, y, z - binormal_z]);
                positions.push([x + binormal_x, y, z + binormal_z]);

                normals.push([cos_phi * sin_t, cos_t, sin_phi * sin_t]);
                normals.push([cos_phi * sin_t, cos_t, sin_phi * sin_t]);

                uvs.push([0.0, t]);
                uvs.push([1.0, t]);

                let footpoint_bright = if t < 0.15 {
                    1.0 + (1.0 - t / 0.15) * 2.5
                } else if t > 0.85 {
                    1.0 + ((t - 0.85) / 0.15) * 2.5
                } else {
                    1.0
                };

                let alpha = (0.75 * footpoint_bright * loop_fade).clamp(0.05, 1.0);
                colors.push([1.0, 1.0, 1.0, alpha]);
                colors.push([1.0, 1.0, 1.0, alpha]);

                if p < points_per_loop {
                    let base = loop_start_idx + (p * 2) as u32;
                    indices.push(base);
                    indices.push(base + 1);
                    indices.push(base + 2);

                    indices.push(base + 1);
                    indices.push(base + 3);
                    indices.push(base + 2);
                }
            }
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Procedurally generates a smooth 3D flared conical envelope mesh for volumetric comet tails.
/// The mesh begins as a closed apex at (0, 0, 0) right on the nucleus, eliminating open circular holes,
/// and smoothly flares outward to r = 1.0 at y = 1.0.
pub fn generate_comet_tail_envelope_mesh() -> Mesh {
    let rings = 32;
    let sectors = 32;

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity((rings + 1) * (sectors + 1));
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity((rings + 1) * (sectors + 1));
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity((rings + 1) * (sectors + 1));
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity((rings + 1) * (sectors + 1));
    let mut indices: Vec<u32> = Vec::with_capacity(rings * sectors * 6);

    for i in 0..=rings {
        let t = i as f32 / rings as f32;
        let y = t;
        let r = t.powf(0.75);

        let slope = if t > 0.001 {
            (0.75 * t.powf(-0.25)).min(3.0)
        } else {
            1.5
        };

        for j in 0..=sectors {
            let theta = (j as f32 / sectors as f32) * 2.0 * PI;
            let cos_t = theta.cos();
            let sin_t = theta.sin();

            positions.push([cos_t * r, y, sin_t * r]);

            let n = Vec3::new(cos_t, -slope, sin_t).normalize_or_zero();
            normals.push([n.x, n.y, n.z]);

            uvs.push([j as f32 / sectors as f32, t]);
            colors.push([1.0, 1.0, 1.0, 1.0]);
        }
    }

    let ring_stride = (sectors + 1) as u32;
    for i in 0..rings as u32 {
        for j in 0..sectors as u32 {
            let v0 = i * ring_stride + j;
            let v1 = (i + 1) * ring_stride + j;
            let v2 = (i + 1) * ring_stride + (j + 1);
            let v3 = i * ring_stride + (j + 1);

            indices.push(v0);
            indices.push(v1);
            indices.push(v2);

            indices.push(v0);
            indices.push(v2);
            indices.push(v3);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Initializes shared visual assets and caches procedural geometries.
pub fn setup_visual_assets(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let star_mesh = meshes.add(
        Sphere::new(1.0)
            .mesh()
            .ico(16)
            .unwrap_or_else(|_| Sphere::new(1.0).mesh().uv(48, 32)),
    );
    let star_mesh_hires = meshes.add(
        Sphere::new(1.0)
            .mesh()
            .ico(48)
            .unwrap_or_else(|_| Sphere::new(1.0).mesh().uv(96, 64)),
    );
    let planet_mesh = meshes.add(
        Sphere::new(1.0)
            .mesh()
            .ico(16)
            .unwrap_or_else(|_| Sphere::new(1.0).mesh().uv(48, 32)),
    );
    let planet_mesh_hires = meshes.add(
        Sphere::new(1.0)
            .mesh()
            .ico(48)
            .unwrap_or_else(|_| Sphere::new(1.0).mesh().uv(96, 64)),
    );
    let particle_mesh = meshes.add(
        Sphere::new(1.0)
            .mesh()
            .ico(1)
            .unwrap_or_else(|_| Sphere::new(1.0).mesh().uv(6, 4)),
    );
    let asteroid_potato = meshes.add(generate_irregular_minor_body_mesh(
        MinorBodyMorphology::Potato,
        1.337,
    ));
    let asteroid_rubble = meshes.add(generate_irregular_minor_body_mesh(
        MinorBodyMorphology::SpinningTopRubble,
        4.242,
    ));
    let asteroid_faceted_shard = meshes.add(generate_irregular_minor_body_mesh(
        MinorBodyMorphology::FacetedShard,
        8.818,
    ));
    let asteroid_cratered_spheroid = meshes.add(generate_irregular_minor_body_mesh(
        MinorBodyMorphology::CrateredSpheroid,
        3.841,
    ));
    let asteroid_contact_binary = meshes.add(generate_irregular_minor_body_mesh(
        MinorBodyMorphology::ContactBinary,
        6.483,
    ));
    let asteroid_oblate_pancake = meshes.add(generate_irregular_minor_body_mesh(
        MinorBodyMorphology::OblatePancake,
        9.999,
    ));

    let comet_bilobate = meshes.add(generate_irregular_minor_body_mesh(
        MinorBodyMorphology::CometBilobate,
        7.777,
    ));
    let comet_bowling_pin = meshes.add(generate_irregular_minor_body_mesh(
        MinorBodyMorphology::CometBowlingPin,
        2.918,
    ));
    let comet_cratered_nucleus = meshes.add(generate_irregular_minor_body_mesh(
        MinorBodyMorphology::CometCrateredNucleus,
        5.555,
    ));
    let comet_jagged_splinter = meshes.add(generate_irregular_minor_body_mesh(
        MinorBodyMorphology::CometJaggedSplinter,
        1.618,
    ));
    let comet_irregular_ellipsoid = meshes.add(generate_irregular_minor_body_mesh(
        MinorBodyMorphology::CometIrregularEllipsoid,
        9.123,
    ));

    let ring_mesh = meshes.add(Mesh::from(Plane3d::default().mesh().size(1.0, 1.0)));
    let beam_core_mesh = meshes.add(Cylinder::new(1.0, 1.0).mesh().resolution(16));
    let beam_sheath_mesh = meshes.add(Cylinder::new(1.0, 1.0).mesh().resolution(24));
    let accretion_disk_mesh = meshes.add(Mesh::from(Plane3d::default().mesh().size(1.0, 1.0)));
    let atmosphere_mesh = meshes.add(
        Sphere::new(1.0)
            .mesh()
            .ico(16)
            .unwrap_or_else(|_| Sphere::new(1.0).mesh().uv(32, 24)),
    );
    let pulsar_beam_mesh = meshes.add(generate_pulsar_beam_mesh());
    let magnetar_ring_mesh = meshes.add(generate_magnetar_ring_mesh());
    let magnetar_field_loops_mesh = meshes.add(generate_magnetar_field_loops_mesh());
    let comet_tail_mesh = meshes.add(generate_comet_tail_envelope_mesh());
    let comet_coma_mesh = meshes.add(
        Sphere::new(1.0)
            .mesh()
            .ico(4)
            .unwrap_or_else(|_| Sphere::new(1.0).mesh().uv(24, 16)),
    );

    commands.insert_resource(VisualAssets {
        star_mesh,
        star_mesh_hires,
        planet_mesh,
        planet_mesh_hires,
        atmosphere_mesh,
        asteroid_potato_mesh: asteroid_potato,
        asteroid_rubble_mesh: asteroid_rubble,
        asteroid_faceted_shard_mesh: asteroid_faceted_shard,
        asteroid_cratered_spheroid_mesh: asteroid_cratered_spheroid,
        asteroid_contact_binary_mesh: asteroid_contact_binary,
        asteroid_oblate_pancake_mesh: asteroid_oblate_pancake,
        comet_bilobate_mesh: comet_bilobate,
        comet_bowling_pin_mesh: comet_bowling_pin,
        comet_cratered_nucleus_mesh: comet_cratered_nucleus,
        comet_jagged_splinter_mesh: comet_jagged_splinter,
        comet_irregular_ellipsoid_mesh: comet_irregular_ellipsoid,
        particle_mesh,
        ring_mesh,
        beam_core_mesh,
        beam_sheath_mesh,
        accretion_disk_mesh,
        pulsar_beam_mesh,
        magnetar_ring_mesh,
        magnetar_field_loops_mesh,
        comet_tail_mesh,
        comet_coma_mesh,
    });
}

/// Selects an asteroid mesh based on canonical astronomical morphology or deterministic name hash.
pub fn select_asteroid_mesh(name: &str, visual_assets: &VisualAssets) -> Handle<Mesh> {
    use crate::utils::math::contains_any_ignore_ascii_case;
    if contains_any_ignore_ascii_case(name, &["vesta", "pallas", "hygiea", "ceres"]) {
        visual_assets.asteroid_cratered_spheroid_mesh.clone()
    } else if contains_any_ignore_ascii_case(name, &["psyche", "hector"]) {
        visual_assets.asteroid_oblate_pancake_mesh.clone()
    } else if contains_any_ignore_ascii_case(name, &["bennu", "ryugu", "mathilde", "didymos"]) {
        visual_assets.asteroid_rubble_mesh.clone()
    } else if contains_any_ignore_ascii_case(name, &["kleopatra", "itokawa", "castalia"]) {
        visual_assets.asteroid_contact_binary_mesh.clone()
    } else if contains_any_ignore_ascii_case(name, &["eros", "ida", "gaspra"]) {
        visual_assets.asteroid_potato_mesh.clone()
    } else {
        let hash: usize = name.bytes().fold(0usize, |acc, b| {
            acc.wrapping_mul(31).wrapping_add(b as usize)
        });
        match hash % 6 {
            0 => visual_assets.asteroid_potato_mesh.clone(),
            1 => visual_assets.asteroid_rubble_mesh.clone(),
            2 => visual_assets.asteroid_faceted_shard_mesh.clone(),
            3 => visual_assets.asteroid_cratered_spheroid_mesh.clone(),
            4 => visual_assets.asteroid_contact_binary_mesh.clone(),
            _ => visual_assets.asteroid_oblate_pancake_mesh.clone(),
        }
    }
}

/// Selects a comet nucleus mesh based on canonical astronomical morphology or deterministic name hash.
pub fn select_comet_mesh(name: &str, visual_assets: &VisualAssets) -> Handle<Mesh> {
    use crate::utils::math::contains_any_ignore_ascii_case;
    if contains_any_ignore_ascii_case(name, &["67p", "churyumov", "arrokoth"]) {
        visual_assets.comet_bilobate_mesh.clone()
    } else if contains_any_ignore_ascii_case(name, &["encke", "hartley", "borrelly"]) {
        visual_assets.comet_bowling_pin_mesh.clone()
    } else if contains_any_ignore_ascii_case(name, &["halley", "tempel", "hale-bopp"]) {
        visual_assets.comet_cratered_nucleus_mesh.clone()
    } else if contains_any_ignore_ascii_case(name, &["borisov", "oumuamua", "shoemaker"]) {
        visual_assets.comet_jagged_splinter_mesh.clone()
    } else if contains_any_ignore_ascii_case(name, &["wild", "swift"]) {
        visual_assets.comet_irregular_ellipsoid_mesh.clone()
    } else {
        let hash: usize = name.bytes().fold(0usize, |acc, b| {
            acc.wrapping_mul(31).wrapping_add(b as usize)
        });
        match hash % 5 {
            0 => visual_assets.comet_bilobate_mesh.clone(),
            1 => visual_assets.comet_bowling_pin_mesh.clone(),
            2 => visual_assets.comet_cratered_nucleus_mesh.clone(),
            3 => visual_assets.comet_jagged_splinter_mesh.clone(),
            _ => visual_assets.comet_irregular_ellipsoid_mesh.clone(),
        }
    }
}

/// Selects visual mesh for any celestial body type, enforcing spherical geometry above hydrostatic equilibrium (> 450 km).
pub fn select_body_mesh(
    body: &CelestialBody,
    radius_au: f64,
    visual_assets: &VisualAssets,
) -> Handle<Mesh> {
    use crate::utils::math::{
        contains_any_ignore_ascii_case, contains_ignore_ascii_case, starts_with_ignore_ascii_case,
    };
    if body.body_type.is_star_or_remnant() {
        visual_assets.star_mesh.clone()
    } else if body.body_type == BodyType::Moon || contains_ignore_ascii_case(&body.name, "moon") {
        if contains_ignore_ascii_case(&body.name, "phobos") {
            visual_assets.asteroid_potato_mesh.clone()
        } else if contains_ignore_ascii_case(&body.name, "deimos") {
            visual_assets.asteroid_rubble_mesh.clone()
        } else if contains_any_ignore_ascii_case(&body.name, &["enceladus", "mimas", "miranda"]) {
            // Icy mid-sized moons (~200-250 km) reach hydrostatic equilibrium and are spherical.
            visual_assets.planet_mesh.clone()
        } else if radius_au > 0.0 && radius_au < 0.000_000_8 {
            // Sub-hydrostatic irregular/captured moons (< ~120 km) keep lumpy asteroid shapes.
            select_asteroid_mesh(&body.name, visual_assets)
        } else {
            visual_assets.planet_mesh.clone()
        }
    } else {
        let is_explicit_minor = matches!(
            body.body_type,
            BodyType::Asteroid
                | BodyType::Comet
                | BodyType::Planetesimal
                | BodyType::DustGrain
                | BodyType::DebrisRing
        );

        // Any planet, embryo, or massive body exceeding hydrostatic equilibrium (> 450 km) is spherical.
        // Minor bodies below hydrostatic equilibrium always retain irregular meshes.
        let is_spherical_planet = !is_explicit_minor
            && (radius_au >= 0.000_003
                || body.body_type.is_planet()
                || starts_with_ignore_ascii_case(&body.name, "planet ")
                || starts_with_ignore_ascii_case(&body.name, "planet-")
                || starts_with_ignore_ascii_case(&body.name, "planet_")
                || body.name.eq_ignore_ascii_case("planet")
                || starts_with_ignore_ascii_case(&body.name, "embryo")
                || starts_with_ignore_ascii_case(&body.name, "protoplanet")
                || starts_with_ignore_ascii_case(&body.name, "proto-")
                || contains_ignore_ascii_case(&body.name, "earth")
                || contains_ignore_ascii_case(&body.name, "ceres"));

        let is_hydrostatic_minor = is_explicit_minor && radius_au >= 0.000_003;

        if is_spherical_planet || is_hydrostatic_minor {
            visual_assets.planet_mesh.clone()
        } else {
            let is_comet_name = contains_any_ignore_ascii_case(
                &body.name,
                &[
                    "comet",
                    "halley",
                    "encke",
                    "67p",
                    "churyumov",
                    "bopp",
                    "borisov",
                    "oumuamua",
                    "wild",
                ],
            );

            if body.body_type == BodyType::Comet || is_comet_name {
                select_comet_mesh(&body.name, visual_assets)
            } else if body.body_type == BodyType::Asteroid
                || body.body_type == BodyType::Planetesimal
            {
                if contains_any_ignore_ascii_case(&body.name, &["icy", "ice"]) {
                    select_comet_mesh(&body.name, visual_assets)
                } else {
                    select_asteroid_mesh(&body.name, visual_assets)
                }
            } else if body.body_type == BodyType::DustGrain {
                visual_assets.particle_mesh.clone()
            } else {
                visual_assets.planet_mesh.clone()
            }
        }
    }
}

/// Dynamically upgrades the focused/selected celestial body to a higher-subdivision `ico(48)`
/// mesh (24,012 vertices / 48,020 triangles) for smooth circular silhouettes on close-up and
/// surface worlds, while preserving lightweight `ico(16)` meshes (5,780 triangles) for distant worlds.
pub fn sync_selected_body_mesh_lod(
    player_state: Option<Res<crate::simulation::resources::PlayerInteractionState>>,
    visual_assets: Option<Res<VisualAssets>>,
    camera_query: Query<&crate::rendering::camera::PanOrbitCamera>,
    probes_query: Query<&crate::simulation::probes::FlightComputer>,
    mut bodies_query: Query<(Entity, &CelestialBody, &mut Mesh3d)>,
) {
    let (Some(player_state), Some(visual_assets)) = (player_state, visual_assets) else {
        return;
    };
    let raw_selected = player_state
        .selected_entity
        .or_else(|| camera_query.iter().next().and_then(|c| c.target_entity));
    let selected_host = raw_selected.and_then(|ent| {
        probes_query
            .get(ent)
            .ok()
            .map_or(Some(ent), |fc| Some(fc.target_entity))
    });

    for (entity, body, mut mesh) in bodies_query.iter_mut() {
        let is_selected = raw_selected == Some(entity) || selected_host == Some(entity);
        if is_selected {
            if body.body_type.is_star_or_remnant() {
                if mesh.0 != visual_assets.star_mesh_hires {
                    mesh.0 = visual_assets.star_mesh_hires.clone();
                }
            } else if (body.body_type.is_planet() || body.body_type == BodyType::Moon)
                && mesh.0 == visual_assets.planet_mesh
            {
                mesh.0 = visual_assets.planet_mesh_hires.clone();
            }
        } else if mesh.0 == visual_assets.planet_mesh_hires {
            mesh.0 = visual_assets.planet_mesh.clone();
        } else if mesh.0 == visual_assets.star_mesh_hires {
            mesh.0 = visual_assets.star_mesh.clone();
        }
    }
}
