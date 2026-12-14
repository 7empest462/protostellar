//! Real Hipparcos/Gaia Bright Star Catalog & Constellation Skybox Overlay (Phase 6).
//!
//! Draws camera-locked celestial-sphere constellation stick figures (Orion, Ursa Major,
//! Cassiopeia, Cygnus, Scorpius) at skybox distance (zero parallax) using real J2000
//! Right Ascension and Declination coordinates.

use bevy::prelude::*;

use crate::rendering::effects::GravityWellGizmoGroup;

/// Distance (AU) on the celestial sphere inside the 1,000,000 AU skybox.
const CONSTELLATION_SPHERE_AU: f32 = 880_000.0;

/// Toggleable configuration for the celestial-sphere Constellation Lines overlay.
#[derive(Resource, Debug, Clone, Default)]
pub struct ConstellationOverlayConfig {
    pub enabled: bool,
}

/// One real navigation star with J2000 equatorial coordinates (`ra_deg`, `dec_deg`).
#[derive(Debug, Clone, Copy)]
pub struct BrightStarEntry {
    pub name: &'static str,
    pub ra_deg: f32,
    pub dec_deg: f32,
}

/// Curated bright navigation stars forming 5 iconic constellations (J2000 RA/Dec).
pub const BRIGHT_STAR_CATALOG: &[BrightStarEntry] = &[
    // Orion (0..7)
    BrightStarEntry {
        name: "Betelgeuse",
        ra_deg: 88.79,
        dec_deg: 7.41,
    },
    BrightStarEntry {
        name: "Bellatrix",
        ra_deg: 81.28,
        dec_deg: 6.35,
    },
    BrightStarEntry {
        name: "Mintaka",
        ra_deg: 83.00,
        dec_deg: -0.30,
    },
    BrightStarEntry {
        name: "Alnilam",
        ra_deg: 84.05,
        dec_deg: -1.20,
    },
    BrightStarEntry {
        name: "Alnitak",
        ra_deg: 85.19,
        dec_deg: -1.94,
    },
    BrightStarEntry {
        name: "Saiph",
        ra_deg: 86.94,
        dec_deg: -9.67,
    },
    BrightStarEntry {
        name: "Rigel",
        ra_deg: 78.63,
        dec_deg: -8.20,
    },
    // Ursa Major / Big Dipper (7..14)
    BrightStarEntry {
        name: "Dubhe",
        ra_deg: 165.93,
        dec_deg: 61.75,
    },
    BrightStarEntry {
        name: "Merak",
        ra_deg: 165.46,
        dec_deg: 56.38,
    },
    BrightStarEntry {
        name: "Phecda",
        ra_deg: 178.46,
        dec_deg: 53.69,
    },
    BrightStarEntry {
        name: "Megrez",
        ra_deg: 183.86,
        dec_deg: 57.03,
    },
    BrightStarEntry {
        name: "Alioth",
        ra_deg: 193.51,
        dec_deg: 55.96,
    },
    BrightStarEntry {
        name: "Mizar",
        ra_deg: 200.98,
        dec_deg: 54.93,
    },
    BrightStarEntry {
        name: "Alkaid",
        ra_deg: 206.89,
        dec_deg: 49.31,
    },
    // Cassiopeia (14..19)
    BrightStarEntry {
        name: "Caph",
        ra_deg: 2.29,
        dec_deg: 59.15,
    },
    BrightStarEntry {
        name: "Shedar",
        ra_deg: 10.13,
        dec_deg: 56.54,
    },
    BrightStarEntry {
        name: "Gamma Cas",
        ra_deg: 14.18,
        dec_deg: 60.72,
    },
    BrightStarEntry {
        name: "Ruchbah",
        ra_deg: 21.45,
        dec_deg: 60.24,
    },
    BrightStarEntry {
        name: "Segin",
        ra_deg: 28.60,
        dec_deg: 63.67,
    },
    // Cygnus / Northern Cross (19..24)
    BrightStarEntry {
        name: "Deneb",
        ra_deg: 310.36,
        dec_deg: 45.28,
    },
    BrightStarEntry {
        name: "Sadr",
        ra_deg: 305.56,
        dec_deg: 40.26,
    },
    BrightStarEntry {
        name: "Albireo",
        ra_deg: 292.68,
        dec_deg: 27.96,
    },
    BrightStarEntry {
        name: "Gienah Cyg",
        ra_deg: 311.55,
        dec_deg: 33.97,
    },
    BrightStarEntry {
        name: "Fawaris",
        ra_deg: 296.24,
        dec_deg: 45.13,
    },
    // Scorpius (24..30)
    BrightStarEntry {
        name: "Graffias",
        ra_deg: 241.36,
        dec_deg: -19.81,
    },
    BrightStarEntry {
        name: "Dschubba",
        ra_deg: 240.08,
        dec_deg: -22.62,
    },
    BrightStarEntry {
        name: "Antares",
        ra_deg: 247.35,
        dec_deg: -26.43,
    },
    BrightStarEntry {
        name: "Epsilon Sco",
        ra_deg: 252.54,
        dec_deg: -34.29,
    },
    BrightStarEntry {
        name: "Sargas",
        ra_deg: 264.33,
        dec_deg: -43.00,
    },
    BrightStarEntry {
        name: "Shaula",
        ra_deg: 263.40,
        dec_deg: -37.10,
    },
];

/// Pairs of indices into [`BRIGHT_STAR_CATALOG`] defining stick-figure constellation segments.
pub const CONSTELLATION_SEGMENTS: &[(usize, usize)] = &[
    // Orion
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 4),
    (4, 0),
    (2, 6),
    (4, 5),
    (5, 6),
    // Ursa Major (Big Dipper)
    (7, 8),
    (8, 9),
    (9, 10),
    (10, 7),
    (10, 11),
    (11, 12),
    (12, 13),
    // Cassiopeia
    (14, 15),
    (15, 16),
    (16, 17),
    (17, 18),
    // Cygnus
    (19, 20),
    (20, 21),
    (22, 20),
    (20, 23),
    // Scorpius
    (24, 25),
    (25, 26),
    (26, 27),
    (27, 28),
    (28, 29),
];

/// Converts J2000 equatorial `(ra_deg, dec_deg)` into a Y-up unit direction on the celestial sphere.
#[must_use]
pub fn equatorial_ra_dec_to_unit_dir(ra_deg: f32, dec_deg: f32) -> Vec3 {
    let ra = ra_deg.to_radians();
    let dec = dec_deg.to_radians();
    let cos_d = dec.cos();
    Vec3::new(cos_d * ra.cos(), dec.sin(), cos_d * ra.sin()).normalize_or_zero()
}

/// Renders camera-locked celestial-sphere constellation stick lines when enabled.
pub fn draw_constellations_system(
    mut gizmos: Gizmos<GravityWellGizmoGroup>,
    cfg: Option<Res<ConstellationOverlayConfig>>,
    camera_q: Query<&Transform, With<Camera3d>>,
) {
    if !cfg.as_deref().is_some_and(|c| c.enabled) {
        return;
    }
    let Ok(cam_tf) = camera_q.single() else {
        return;
    };
    let line_col = Color::srgba(0.45, 0.72, 1.0, 0.42);
    let star_col = Color::srgba(1.0, 0.92, 0.72, 0.78);

    for &(i, j) in CONSTELLATION_SEGMENTS {
        if let (Some(a), Some(b)) = (BRIGHT_STAR_CATALOG.get(i), BRIGHT_STAR_CATALOG.get(j)) {
            let pa = cam_tf.translation
                + equatorial_ra_dec_to_unit_dir(a.ra_deg, a.dec_deg) * CONSTELLATION_SPHERE_AU;
            let pb = cam_tf.translation
                + equatorial_ra_dec_to_unit_dir(b.ra_deg, b.dec_deg) * CONSTELLATION_SPHERE_AU;
            gizmos.line(pa, pb, line_col);
        }
    }
    for star in BRIGHT_STAR_CATALOG {
        let p = cam_tf.translation
            + equatorial_ra_dec_to_unit_dir(star.ra_deg, star.dec_deg) * CONSTELLATION_SPHERE_AU;
        gizmos.sphere(Isometry3d::from_translation(p), 3_200.0, star_col);
    }
}
