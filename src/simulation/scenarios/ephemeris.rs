//! Real-Date Solar System Ephemeris Engine (Phase 6 — JPL/Standish J2000 Mean Elements).
//!
//! Computes accurate heliocentric 3D positions and velocities for Mercury through Neptune + Pluto
//! for any Gregorian date (`1800–2200 CE`), plus curated historical/future astronomical presets
//! (Voyager 2 Grand Tour, 2020 Great Conjunction, 2024 Total Solar Eclipse, 2029 Apophis Flyby).

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::game::ui::NotificationToast;
use crate::simulation::components::{
    CelestialBody, CentralStar, Mass, SatelliteOf, SimPosition, SimVelocity,
};
use crate::utils::constants::G_ASTRO;

/// Julian Date of the J2000.0 astronomical epoch (`2000-01-01 12:00:00 TT`).
pub const JD_J2000: f64 = 2_451_545.0;

/// Converts a Gregorian calendar date `(year, month 1..=12, day 1..=31, hour_utc 0..24)` to Julian Date.
#[must_use]
pub fn gregorian_to_julian_date(year: i32, month: u32, day: u32, hour_utc: f64) -> f64 {
    let mut y = i64::from(year);
    let mut m = i64::from(month);
    if m <= 2 {
        y -= 1;
        m += 12;
    }
    let a = y / 100;
    let b = 2 - a + (a / 4);
    let jd_day = ((365.25 * (y + 4716) as f64).floor())
        + ((30.6001 * (m + 1) as f64).floor())
        + f64::from(day)
        + (b as f64)
        - 1524.5;
    jd_day + hour_utc / 24.0
}

/// Curated real-world astronomical event dates for the Solar Almanac quick-jump tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistoricalEphemerisPreset {
    #[default]
    J2000Epoch,
    Voyager2Launch,
    Voyager2NeptuneFlyby,
    GreatConjunction2020,
    TotalSolarEclipse2024,
    ApophisFlyby2029,
}

impl HistoricalEphemerisPreset {
    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::J2000Epoch => Self::Voyager2Launch,
            Self::Voyager2Launch => Self::Voyager2NeptuneFlyby,
            Self::Voyager2NeptuneFlyby => Self::GreatConjunction2020,
            Self::GreatConjunction2020 => Self::TotalSolarEclipse2024,
            Self::TotalSolarEclipse2024 => Self::ApophisFlyby2029,
            Self::ApophisFlyby2029 => Self::J2000Epoch,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::J2000Epoch => "J2000.0 Epoch (2000-01-01)",
            Self::Voyager2Launch => "Voyager 2 Grand Tour (1977-08-20)",
            Self::Voyager2NeptuneFlyby => "Voyager 2 Neptune Flyby (1989-08-25)",
            Self::GreatConjunction2020 => "Great Conjunction Jup-Sat (2020-12-21)",
            Self::TotalSolarEclipse2024 => "Total Solar Eclipse (2024-04-08)",
            Self::ApophisFlyby2029 => "Apophis Close Approach (2029-04-13)",
        }
    }

    #[must_use]
    pub fn julian_date(self) -> f64 {
        match self {
            Self::J2000Epoch => gregorian_to_julian_date(2000, 1, 1, 12.0),
            Self::Voyager2Launch => gregorian_to_julian_date(1977, 8, 20, 14.5),
            Self::Voyager2NeptuneFlyby => gregorian_to_julian_date(1989, 8, 25, 3.93),
            Self::GreatConjunction2020 => gregorian_to_julian_date(2020, 12, 21, 18.33),
            Self::TotalSolarEclipse2024 => gregorian_to_julian_date(2024, 4, 8, 18.3),
            Self::ApophisFlyby2029 => gregorian_to_julian_date(2029, 4, 13, 21.77),
        }
    }
}

/// Standish/JPL Table 1 J2000 mean orbital elements + rates per Julian century (1800–2050+ CE).
#[derive(Debug, Clone, Copy)]
pub struct JplOrbitalElements {
    pub name: &'static str,
    pub a0: f64,
    pub a_dot: f64,
    pub e0: f64,
    pub e_dot: f64,
    pub i0_deg: f64,
    pub i_dot_deg: f64,
    pub l0_deg: f64,
    pub l_dot_deg: f64,
    pub varpi0_deg: f64,
    pub varpi_dot_deg: f64,
    pub omega0_deg: f64,
    pub omega_dot_deg: f64,
}

/// JPL Table 1 J2000 orbital elements for Mercury through Neptune + Pluto.
pub const JPL_SOLAR_SYSTEM_ELEMENTS: &[JplOrbitalElements] = &[
    JplOrbitalElements {
        name: "Mercury",
        a0: 0.387_099_27,
        a_dot: 0.000_000_37,
        e0: 0.205_635_93,
        e_dot: 0.000_019_06,
        i0_deg: 7.004_979_02,
        i_dot_deg: -0.005_947_49,
        l0_deg: 252.250_323_50,
        l_dot_deg: 149_472.674_111_75,
        varpi0_deg: 77.457_796_28,
        varpi_dot_deg: 0.160_476_89,
        omega0_deg: 48.330_765_93,
        omega_dot_deg: -0.125_340_81,
    },
    JplOrbitalElements {
        name: "Venus",
        a0: 0.723_335_66,
        a_dot: 0.000_003_90,
        e0: 0.006_776_72,
        e_dot: -0.000_041_07,
        i0_deg: 3.394_676_05,
        i_dot_deg: -0.000_788_90,
        l0_deg: 181.979_099_50,
        l_dot_deg: 58_517.815_387_29,
        varpi0_deg: 131.602_467_18,
        varpi_dot_deg: 0.002_683_29,
        omega0_deg: 76.679_842_55,
        omega_dot_deg: -0.277_694_18,
    },
    JplOrbitalElements {
        name: "Earth",
        a0: 1.000_002_61,
        a_dot: 0.000_005_62,
        e0: 0.016_711_23,
        e_dot: -0.000_043_92,
        i0_deg: -0.000_015_31,
        i_dot_deg: -0.012_946_68,
        l0_deg: 100.464_571_66,
        l_dot_deg: 35_999.372_449_81,
        varpi0_deg: 102.937_681_93,
        varpi_dot_deg: 0.323_273_64,
        omega0_deg: 0.0,
        omega_dot_deg: 0.0,
    },
    JplOrbitalElements {
        name: "Mars",
        a0: 1.523_710_34,
        a_dot: 0.000_018_47,
        e0: 0.093_394_10,
        e_dot: 0.000_078_82,
        i0_deg: 1.849_691_42,
        i_dot_deg: -0.008_131_31,
        l0_deg: -4.553_432_05,
        l_dot_deg: 19_140.302_684_99,
        varpi0_deg: -23.943_629_59,
        varpi_dot_deg: 0.444_410_88,
        omega0_deg: 49.559_538_91,
        omega_dot_deg: -0.292_573_43,
    },
    JplOrbitalElements {
        name: "Jupiter",
        a0: 5.202_887_00,
        a_dot: -0.000_116_07,
        e0: 0.048_386_24,
        e_dot: -0.000_132_53,
        i0_deg: 1.304_396_95,
        i_dot_deg: -0.001_837_14,
        l0_deg: 34.396_440_51,
        l_dot_deg: 3_034.746_127_75,
        varpi0_deg: 14.728_479_83,
        varpi_dot_deg: 0.212_526_68,
        omega0_deg: 100.473_909_09,
        omega_dot_deg: 0.204_691_06,
    },
    JplOrbitalElements {
        name: "Saturn",
        a0: 9.536_675_94,
        a_dot: -0.001_250_60,
        e0: 0.053_861_79,
        e_dot: -0.000_509_91,
        i0_deg: 2.485_991_87,
        i_dot_deg: 0.001_936_09,
        l0_deg: 49.954_244_23,
        l_dot_deg: 1_222.493_622_01,
        varpi0_deg: 92.598_878_31,
        varpi_dot_deg: -0.418_972_16,
        omega0_deg: 113.662_424_48,
        omega_dot_deg: -0.288_677_94,
    },
    JplOrbitalElements {
        name: "Uranus",
        a0: 19.189_164_64,
        a_dot: -0.001_961_76,
        e0: 0.047_257_44,
        e_dot: -0.000_043_97,
        i0_deg: 0.772_637_83,
        i_dot_deg: -0.002_429_39,
        l0_deg: 313.238_104_51,
        l_dot_deg: 428.482_027_85,
        varpi0_deg: 170.954_276_30,
        varpi_dot_deg: 0.408_052_81,
        omega0_deg: 74.016_925_03,
        omega_dot_deg: 0.042_405_89,
    },
    JplOrbitalElements {
        name: "Neptune",
        a0: 30.069_922_76,
        a_dot: 0.000_262_91,
        e0: 0.008_590_48,
        e_dot: 0.000_051_05,
        i0_deg: 1.770_043_47,
        i_dot_deg: 0.000_353_72,
        l0_deg: -55.120_029_69,
        l_dot_deg: 218.459_453_25,
        varpi0_deg: 44.964_762_27,
        varpi_dot_deg: -0.322_414_64,
        omega0_deg: 131.784_225_74,
        omega_dot_deg: -0.005_086_64,
    },
    JplOrbitalElements {
        name: "Pluto",
        a0: 39.482_116_75,
        a_dot: -0.000_315_96,
        e0: 0.248_827_30,
        e_dot: 0.000_051_70,
        i0_deg: 17.140_012_06,
        i_dot_deg: 0.000_048_18,
        l0_deg: 238.929_038_33,
        l_dot_deg: 145.207_805_15,
        varpi0_deg: 224.068_916_29,
        varpi_dot_deg: -0.040_629_42,
        omega0_deg: 110.303_936_84,
        omega_dot_deg: -0.011_834_82,
    },
];

/// Computes heliocentric 3D `(pos_au, vel_au_yr)` in Protostellar's Y-up ecliptic frame for a
/// JPL planet entry at Julian Date `jd`.
#[must_use]
pub fn compute_jpl_ephemeris_state(
    el: &JplOrbitalElements,
    jd: f64,
    star_mass_solar: f64,
) -> (DVec3, DVec3) {
    let t = (jd - JD_J2000) / 36_525.0; // Julian centuries since J2000.0
    let a = (el.a0 + el.a_dot * t).max(0.05);
    let e = (el.e0 + el.e_dot * t).clamp(0.0, 0.95);
    let inc = (el.i0_deg + el.i_dot_deg * t).to_radians();
    let l_deg = el.l0_deg + el.l_dot_deg * t;
    let varpi_deg = el.varpi0_deg + el.varpi_dot_deg * t;
    let omega = (el.omega0_deg + el.omega_dot_deg * t).to_radians();
    let arg_p = (varpi_deg - (el.omega0_deg + el.omega_dot_deg * t)).to_radians();
    let m_rad = (l_deg - varpi_deg)
        .to_radians()
        .rem_euclid(std::f64::consts::TAU);

    // Solve Kepler's equation M = E - e sin(E) via Newton-Raphson.
    let mut ea = m_rad + e * m_rad.sin();
    for _ in 0..8 {
        let f = ea - e * ea.sin() - m_rad;
        let fp = 1.0 - e * ea.cos();
        ea -= f / fp.max(1e-12);
    }

    let cos_e = ea.cos();
    let sin_e = ea.sin();
    let sqrt_1_e2 = (1.0 - e * e).max(1e-12).sqrt();
    let x_orb = a * (cos_e - e);
    let y_orb = a * sqrt_1_e2 * sin_e;

    let mu = G_ASTRO * star_mass_solar.max(0.1);
    let n_rad_yr = (mu / a.powi(3)).sqrt();
    let edot = n_rad_yr / (1.0 - e * cos_e).max(1e-12);
    let vx_orb = -a * sin_e * edot;
    let vy_orb = a * sqrt_1_e2 * cos_e * edot;

    let (sw, cw) = arg_p.sin_cos();
    let (so, co) = omega.sin_cos();
    let (si, ci) = inc.sin_cos();

    let p1x = cw * co - sw * so * ci;
    let p1y = cw * so + sw * co * ci;
    let p1z = sw * si;
    let p2x = -sw * co - cw * so * ci;
    let p2y = -sw * so + cw * co * ci;
    let p2z = cw * si;

    // Ecliptic (X, Y_ecl, Z_north) -> Protostellar Y-up (X, Z_north, Y_ecl)
    let pos = DVec3::new(
        p1x * x_orb + p2x * y_orb,
        p1z * x_orb + p2z * y_orb,
        p1y * x_orb + p2y * y_orb,
    );
    let vel = DVec3::new(
        p1x * vx_orb + p2x * vy_orb,
        p1z * vx_orb + p2z * vy_orb,
        p1y * vx_orb + p2y * vy_orb,
    );
    (pos, vel)
}

/// Converts Unix timestamp seconds since 1970-01-01 into UTC `(year, month, day)` using
/// Howard Hinnant's exact civil-from-days algorithm (zero external crate dependencies).
#[must_use]
pub fn unix_secs_to_gregorian(secs: u64) -> (i32, u32, u32) {
    let z = (secs / 86_400).cast_signed() + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe.cast_signed() + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + i64::from(m <= 2)) as i32;
    (year, m as u32, d as u32)
}

/// Global Solar Almanac state tracking drawer visibility, custom calendar date, and active preset.
#[derive(Resource, Debug, Clone)]
pub struct SolarAlmanacState {
    pub is_open: bool,
    pub active_preset: HistoricalEphemerisPreset,
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Default for SolarAlmanacState {
    fn default() -> Self {
        Self {
            is_open: false,
            active_preset: HistoricalEphemerisPreset::J2000Epoch,
            year: 2000,
            month: 1,
            day: 1,
        }
    }
}

impl SolarAlmanacState {
    #[must_use]
    pub fn julian_date(&self) -> f64 {
        gregorian_to_julian_date(self.year, self.month, self.day, 12.0)
    }

    pub fn set_from_preset(&mut self, preset: HistoricalEphemerisPreset) {
        self.active_preset = preset;
        let (y, m, d) = match preset {
            HistoricalEphemerisPreset::J2000Epoch => (2000, 1, 1),
            HistoricalEphemerisPreset::Voyager2Launch => (1977, 8, 20),
            HistoricalEphemerisPreset::Voyager2NeptuneFlyby => (1989, 8, 25),
            HistoricalEphemerisPreset::GreatConjunction2020 => (2020, 12, 21),
            HistoricalEphemerisPreset::TotalSolarEclipse2024 => (2024, 4, 8),
            HistoricalEphemerisPreset::ApophisFlyby2029 => (2029, 4, 13),
        };
        self.year = y;
        self.month = m;
        self.day = d;
    }

    pub fn step_months(&mut self, delta_months: i32) {
        let total = self.year * 12 + (self.month.cast_signed() - 1) + delta_months;
        self.year = total.div_euclid(12).clamp(1800, 2200);
        self.month = (total.rem_euclid(12) + 1) as u32;
        self.day = self.day.clamp(1, 28);
    }

    pub fn set_today(&mut self) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let (y, m, d) = unix_secs_to_gregorian(secs);
        self.year = y.clamp(1800, 2200);
        self.month = m;
        self.day = d;
    }
}

/// Request event to align matching Solar System planets to a real calendar date.
#[derive(Message, Debug, Clone, Copy)]
pub struct ApplyEphemerisPresetEvent(pub HistoricalEphemerisPreset);

/// Request event to align Solar System planets to an arbitrary Gregorian calendar date.
#[derive(Message, Debug, Clone)]
pub struct ApplyCustomEphemerisDateEvent {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

/// Matches a Solar System body name to its exact JPL orbital element entry without false
/// substring collisions (e.g., `"Planet Nine (Super-Earth / Ice Giant)"` must NOT match `"Earth"`).
#[must_use]
pub fn match_jpl_planet_elements(body_name: &str) -> Option<&'static JplOrbitalElements> {
    let base = body_name
        .split('(')
        .next()
        .unwrap_or(body_name)
        .trim()
        .to_ascii_lowercase();
    let canonical = base.strip_prefix("proto-").unwrap_or(&base).trim();
    JPL_SOLAR_SYSTEM_ELEMENTS
        .iter()
        .find(|el| el.name.eq_ignore_ascii_case(canonical))
}

fn align_solar_system_to_jd(
    jd: f64,
    label: &str,
    star_pos: DVec3,
    star_vel: DVec3,
    star_mass: f64,
    planets: &mut Query<
        (
            Entity,
            &CelestialBody,
            &mut SimPosition,
            &mut SimVelocity,
            Option<&SatelliteOf>,
        ),
        Without<CentralStar>,
    >,
    toast: &mut Option<ResMut<NotificationToast>>,
) {
    let mut aligned = 0_u32;
    let mut moons_carried = 0_u32;
    let mut aligned_shifts: Vec<(Entity, DVec3, DVec3)> = Vec::new();

    for (ent, body, mut pos, mut vel, opt_sat) in planets.iter_mut() {
        if opt_sat.is_some() {
            continue;
        }
        if let Some(el) = match_jpl_planet_elements(&body.name) {
            let (rel_p, rel_v) = compute_jpl_ephemeris_state(el, jd, star_mass);
            let new_p = star_pos + rel_p;
            let new_v = star_vel + rel_v;
            let dp = new_p - pos.0;
            let dv = new_v - vel.0;
            pos.0 = new_p;
            vel.0 = new_v;
            aligned_shifts.push((ent, dp, dv));
            aligned += 1;
        }
    }

    if !aligned_shifts.is_empty() {
        for (_, _, mut pos, mut vel, opt_sat) in planets.iter_mut() {
            if let Some(sat) = opt_sat
                && let Some(&(_, dp, dv)) = aligned_shifts
                    .iter()
                    .find(|(parent, _, _)| *parent == sat.parent)
            {
                pos.0 += dp;
                vel.0 += dv;
                moons_carried += 1;
            }
        }
    }

    if let Some(t) = toast {
        t.message = if aligned == 0 {
            format!(
                "📅 Solar Almanac ({label}) requires Solar System planets — load Modern Solar System first"
            )
        } else {
            format!(
                "📅 Solar Almanac → {label} ({aligned} planets, {moons_carried} moons aligned to JPL ephemeris)"
            )
        };
        t.timer = 4.0;
    }
}

/// Snaps matching Solar System planets (`Mercury`..`Pluto`) to their real-world J2000 positions
/// and velocities for preset or custom calendar dates, carrying bound `SatelliteOf` moons in lockstep.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Aligns host planets to JPL ephemeris and translates bound SatelliteOf moons in lockstep"
)]
pub fn handle_apply_ephemeris_preset_events_system(
    mut events: MessageReader<ApplyEphemerisPresetEvent>,
    mut custom_events: Option<MessageReader<ApplyCustomEphemerisDateEvent>>,
    mut almanac: ResMut<SolarAlmanacState>,
    mut toast: Option<ResMut<NotificationToast>>,
    stars: Query<(&SimPosition, &SimVelocity, &Mass), With<CentralStar>>,
    mut planets: Query<
        (
            Entity,
            &CelestialBody,
            &mut SimPosition,
            &mut SimVelocity,
            Option<&SatelliteOf>,
        ),
        Without<CentralStar>,
    >,
) {
    let (star_pos, star_vel, star_mass) = stars
        .iter()
        .next()
        .map_or((DVec3::ZERO, DVec3::ZERO, 1.0), |(p, v, m)| {
            (p.0, v.0, m.0.max(0.1))
        });

    for ev in events.read() {
        almanac.set_from_preset(ev.0);
        align_solar_system_to_jd(
            ev.0.julian_date(),
            ev.0.label(),
            star_pos,
            star_vel,
            star_mass,
            &mut planets,
            &mut toast,
        );
    }

    if let Some(ref mut cevs) = custom_events {
        for ev in cevs.read() {
            almanac.year = ev.year.clamp(1800, 2200);
            almanac.month = ev.month.clamp(1, 12);
            almanac.day = ev.day.clamp(1, 31);
            let jd = almanac.julian_date();
            let label = format!(
                "{:04}-{:02}-{:02}",
                almanac.year, almanac.month, almanac.day
            );
            align_solar_system_to_jd(
                jd,
                &label,
                star_pos,
                star_vel,
                star_mass,
                &mut planets,
                &mut toast,
            );
        }
    }
}
