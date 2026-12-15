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

/// One real navigation star with J2000 equatorial coordinates (`ra_deg`, `dec_deg`)
/// and apparent visual magnitude (`mag_v` — lower is brighter).
#[derive(Debug, Clone, Copy)]
pub struct BrightStarEntry {
    pub name: &'static str,
    pub ra_deg: f32,
    pub dec_deg: f32,
    pub mag_v: f32,
}

/// Curated bright navigation stars forming 12 iconic constellations (J2000 RA/Dec + magnitude).
pub const BRIGHT_STAR_CATALOG: &[BrightStarEntry] = &[
    // Orion (0..7)
    BrightStarEntry {
        name: "Betelgeuse",
        ra_deg: 88.79,
        dec_deg: 7.41,
        mag_v: 0.5,
    },
    BrightStarEntry {
        name: "Bellatrix",
        ra_deg: 81.28,
        dec_deg: 6.35,
        mag_v: 1.6,
    },
    BrightStarEntry {
        name: "Mintaka",
        ra_deg: 83.00,
        dec_deg: -0.30,
        mag_v: 2.2,
    },
    BrightStarEntry {
        name: "Alnilam",
        ra_deg: 84.05,
        dec_deg: -1.20,
        mag_v: 1.7,
    },
    BrightStarEntry {
        name: "Alnitak",
        ra_deg: 85.19,
        dec_deg: -1.94,
        mag_v: 1.8,
    },
    BrightStarEntry {
        name: "Saiph",
        ra_deg: 86.94,
        dec_deg: -9.67,
        mag_v: 2.1,
    },
    BrightStarEntry {
        name: "Rigel",
        ra_deg: 78.63,
        dec_deg: -8.20,
        mag_v: 0.1,
    },
    // Ursa Major / Big Dipper (7..14)
    BrightStarEntry {
        name: "Dubhe",
        ra_deg: 165.93,
        dec_deg: 61.75,
        mag_v: 1.8,
    },
    BrightStarEntry {
        name: "Merak",
        ra_deg: 165.46,
        dec_deg: 56.38,
        mag_v: 2.4,
    },
    BrightStarEntry {
        name: "Phecda",
        ra_deg: 178.46,
        dec_deg: 53.69,
        mag_v: 2.4,
    },
    BrightStarEntry {
        name: "Megrez",
        ra_deg: 183.86,
        dec_deg: 57.03,
        mag_v: 3.3,
    },
    BrightStarEntry {
        name: "Alioth",
        ra_deg: 193.51,
        dec_deg: 55.96,
        mag_v: 1.8,
    },
    BrightStarEntry {
        name: "Mizar",
        ra_deg: 200.98,
        dec_deg: 54.93,
        mag_v: 2.2,
    },
    BrightStarEntry {
        name: "Alkaid",
        ra_deg: 206.89,
        dec_deg: 49.31,
        mag_v: 1.9,
    },
    // Cassiopeia (14..19)
    BrightStarEntry {
        name: "Caph",
        ra_deg: 2.29,
        dec_deg: 59.15,
        mag_v: 2.3,
    },
    BrightStarEntry {
        name: "Shedar",
        ra_deg: 10.13,
        dec_deg: 56.54,
        mag_v: 2.2,
    },
    BrightStarEntry {
        name: "Gamma Cas",
        ra_deg: 14.18,
        dec_deg: 60.72,
        mag_v: 2.4,
    },
    BrightStarEntry {
        name: "Ruchbah",
        ra_deg: 21.45,
        dec_deg: 60.24,
        mag_v: 2.7,
    },
    BrightStarEntry {
        name: "Segin",
        ra_deg: 28.60,
        dec_deg: 63.67,
        mag_v: 3.4,
    },
    // Cygnus / Northern Cross (19..24)
    BrightStarEntry {
        name: "Deneb",
        ra_deg: 310.36,
        dec_deg: 45.28,
        mag_v: 1.3,
    },
    BrightStarEntry {
        name: "Sadr",
        ra_deg: 305.56,
        dec_deg: 40.26,
        mag_v: 2.2,
    },
    BrightStarEntry {
        name: "Albireo",
        ra_deg: 292.68,
        dec_deg: 27.96,
        mag_v: 3.1,
    },
    BrightStarEntry {
        name: "Gienah Cyg",
        ra_deg: 311.55,
        dec_deg: 33.97,
        mag_v: 2.5,
    },
    BrightStarEntry {
        name: "Fawaris",
        ra_deg: 296.24,
        dec_deg: 45.13,
        mag_v: 2.9,
    },
    // Scorpius (24..30)
    BrightStarEntry {
        name: "Graffias",
        ra_deg: 241.36,
        dec_deg: -19.81,
        mag_v: 2.6,
    },
    BrightStarEntry {
        name: "Dschubba",
        ra_deg: 240.08,
        dec_deg: -22.62,
        mag_v: 2.3,
    },
    BrightStarEntry {
        name: "Antares",
        ra_deg: 247.35,
        dec_deg: -26.43,
        mag_v: 1.0,
    },
    BrightStarEntry {
        name: "Epsilon Sco",
        ra_deg: 252.54,
        dec_deg: -34.29,
        mag_v: 2.3,
    },
    BrightStarEntry {
        name: "Sargas",
        ra_deg: 264.33,
        dec_deg: -43.00,
        mag_v: 1.9,
    },
    BrightStarEntry {
        name: "Shaula",
        ra_deg: 263.40,
        dec_deg: -37.10,
        mag_v: 1.6,
    },
    // Leo (30..36)
    BrightStarEntry {
        name: "Regulus",
        ra_deg: 152.09,
        dec_deg: 11.97,
        mag_v: 1.4,
    },
    BrightStarEntry {
        name: "Algieba",
        ra_deg: 154.99,
        dec_deg: 19.84,
        mag_v: 2.0,
    },
    BrightStarEntry {
        name: "Adhafera",
        ra_deg: 154.17,
        dec_deg: 23.42,
        mag_v: 3.4,
    },
    BrightStarEntry {
        name: "Zosma",
        ra_deg: 168.53,
        dec_deg: 20.52,
        mag_v: 2.6,
    },
    BrightStarEntry {
        name: "Chertan",
        ra_deg: 168.56,
        dec_deg: 15.43,
        mag_v: 3.3,
    },
    BrightStarEntry {
        name: "Denebola",
        ra_deg: 177.26,
        dec_deg: 14.57,
        mag_v: 2.1,
    },
    // Gemini (36..41)
    BrightStarEntry {
        name: "Castor",
        ra_deg: 113.65,
        dec_deg: 31.89,
        mag_v: 1.6,
    },
    BrightStarEntry {
        name: "Pollux",
        ra_deg: 116.33,
        dec_deg: 28.03,
        mag_v: 1.1,
    },
    BrightStarEntry {
        name: "Alhena",
        ra_deg: 99.43,
        dec_deg: 16.40,
        mag_v: 1.9,
    },
    BrightStarEntry {
        name: "Wasat",
        ra_deg: 110.03,
        dec_deg: 21.98,
        mag_v: 3.5,
    },
    BrightStarEntry {
        name: "Mebsuta",
        ra_deg: 100.98,
        dec_deg: 25.13,
        mag_v: 3.1,
    },
    // Taurus (41..46)
    BrightStarEntry {
        name: "Aldebaran",
        ra_deg: 68.98,
        dec_deg: 16.51,
        mag_v: 0.9,
    },
    BrightStarEntry {
        name: "Elnath",
        ra_deg: 81.57,
        dec_deg: 28.61,
        mag_v: 1.7,
    },
    BrightStarEntry {
        name: "Zeta Tau",
        ra_deg: 84.41,
        dec_deg: 21.14,
        mag_v: 3.0,
    },
    BrightStarEntry {
        name: "Ain",
        ra_deg: 67.15,
        dec_deg: 19.18,
        mag_v: 3.5,
    },
    BrightStarEntry {
        name: "Hyadum I",
        ra_deg: 64.95,
        dec_deg: 15.63,
        mag_v: 3.6,
    },
    // Lyra (46..50)
    BrightStarEntry {
        name: "Vega",
        ra_deg: 279.23,
        dec_deg: 38.78,
        mag_v: 0.0,
    },
    BrightStarEntry {
        name: "Sheliak",
        ra_deg: 282.52,
        dec_deg: 33.36,
        mag_v: 3.5,
    },
    BrightStarEntry {
        name: "Sulafat",
        ra_deg: 284.74,
        dec_deg: 32.69,
        mag_v: 3.2,
    },
    BrightStarEntry {
        name: "Delta2 Lyr",
        ra_deg: 283.63,
        dec_deg: 36.90,
        mag_v: 4.2,
    },
    // Aquila (50..54)
    BrightStarEntry {
        name: "Altair",
        ra_deg: 297.70,
        dec_deg: 8.87,
        mag_v: 0.8,
    },
    BrightStarEntry {
        name: "Tarazed",
        ra_deg: 296.56,
        dec_deg: 10.61,
        mag_v: 2.7,
    },
    BrightStarEntry {
        name: "Alshain",
        ra_deg: 298.83,
        dec_deg: 6.41,
        mag_v: 3.7,
    },
    BrightStarEntry {
        name: "Okab",
        ra_deg: 286.35,
        dec_deg: 13.86,
        mag_v: 3.0,
    },
    // Crux / Southern Cross (54..58)
    BrightStarEntry {
        name: "Acrux",
        ra_deg: 186.65,
        dec_deg: -63.10,
        mag_v: 0.8,
    },
    BrightStarEntry {
        name: "Gacrux",
        ra_deg: 187.79,
        dec_deg: -57.11,
        mag_v: 1.6,
    },
    BrightStarEntry {
        name: "Mimosa",
        ra_deg: 191.93,
        dec_deg: -59.69,
        mag_v: 1.3,
    },
    BrightStarEntry {
        name: "Imai",
        ra_deg: 183.79,
        dec_deg: -58.75,
        mag_v: 2.8,
    },
    // Canis Major (58..63)
    BrightStarEntry {
        name: "Sirius",
        ra_deg: 101.29,
        dec_deg: -16.72,
        mag_v: -1.46,
    },
    BrightStarEntry {
        name: "Mirzam",
        ra_deg: 95.67,
        dec_deg: -17.96,
        mag_v: 2.0,
    },
    BrightStarEntry {
        name: "Wezen",
        ra_deg: 107.10,
        dec_deg: -26.39,
        mag_v: 1.8,
    },
    BrightStarEntry {
        name: "Adhara",
        ra_deg: 104.66,
        dec_deg: -28.97,
        mag_v: 1.5,
    },
    BrightStarEntry {
        name: "Aludra",
        ra_deg: 111.02,
        dec_deg: -29.30,
        mag_v: 2.4,
    },
];

/// Pairs of indices into [`BRIGHT_STAR_CATALOG`] defining stick-figure constellation segments
/// across 12 iconic constellations.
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
    // Leo
    (30, 31),
    (31, 32),
    (31, 33),
    (33, 35),
    (35, 34),
    (34, 30),
    // Gemini
    (36, 37),
    (36, 40),
    (37, 39),
    (39, 38),
    // Taurus (Hyades V + horns)
    (41, 45),
    (45, 44),
    (44, 42),
    (41, 43),
    // Lyra
    (46, 49),
    (49, 48),
    (48, 47),
    (47, 46),
    // Aquila
    (51, 50),
    (50, 52),
    (50, 53),
    // Crux
    (54, 55),
    (56, 57),
    // Canis Major
    (58, 59),
    (58, 60),
    (60, 61),
    (60, 62),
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
        let mag_scale = (1.65 - star.mag_v * 0.24).clamp(0.55, 2.2);
        gizmos.sphere(
            Isometry3d::from_translation(p),
            2_800.0 * mag_scale,
            star_col,
        );
    }
}
