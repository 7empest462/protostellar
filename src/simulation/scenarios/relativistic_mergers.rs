//! Relativistic compact binary merger scenarios (Milestone 18):
//! - [`spawn_binary_white_dwarf_type_ia_scenario`]: Double-degenerate CO white dwarf binary
//!   ($0.85\,M_\odot + 0.72\,M_\odot > 1.44\,M_\odot$ Chandrasekhar limit) inspiraling via Peters
//!   gravitational-wave decay with active Roche-lobe mass transfer culminating in a complete
//!   zero-remnant **Type Ia thermonuclear detonation**.
//! - [`spawn_ns_bh_merger_scenario`]: Magnetized $1.45\,M_\odot$ neutron star inspiraling into a
//!   rapidly spinning $7.5\,M_\odot$ prograde Kerr black hole ($a_* = 0.88$), undergoing tidal
//!   disruption outside ISCO with a glowing accretion stream, **short-GRB polar jets**, and a
//!   lanthanide-rich **r-process kilonova** fireball.

use bevy::math::DVec3;
use bevy::prelude::*;

use crate::simulation::accretion::RocheLobeOverflow;
use crate::simulation::components::*;
use crate::simulation::neutron_stars::PulsarGlitchState;
use crate::simulation::relativity::{
    KerrBlackHole, RelativisticState, calculate_schwarzschild_radius,
};
use crate::simulation::resources::*;
use crate::utils::constants::*;

/// Spawns the Double-Degenerate Binary White Dwarf Type Ia Supernova scenario.
///
/// Places a $0.85\,M_\odot$ CO white dwarf primary and a larger $0.72\,M_\odot$ CO white dwarf
/// donor ($M_{\text{tot}} = 1.57\,M_\odot > 1.44\,M_\odot$) at $a = 1.32 \times 10^{-4}\,\text{AU}$
/// with active Roche-lobe overflow and Peters GW orbital decay into a zero-remnant Type Ia detonation.
pub fn spawn_binary_white_dwarf_type_ia_scenario(
    commands: &mut Commands,
    disk_params: &mut DiskParameters,
) -> (Entity, Entity) {
    disk_params.central_star_mass = 0.85;
    disk_params.inner_radius_au = 2.0e-5;
    disk_params.outer_radius_au = 4.0e-4;
    disk_params.disk_mass = 0.0;

    let m1 = 0.85; // Primary CO White Dwarf (M_sun)
    let m2 = 0.72; // Companion CO White Dwarf donor (M_sun; total 1.57 M_sun > 1.44 M_Ch)
    let r1 = 0.0085 * SOLAR_RADIUS_AU; // ~5,913 km
    let r2 = 0.0108 * SOLAR_RADIUS_AU; // ~7,513 km (lower-mass WD is physically larger: R ~ M^-1/3)
    let a_au = 1.32e-4; // ~19,750 km: donor fills Eggleton Roche lobe (a_roche ~ 1.375e-4 AU)
    let ecc = 0.06;

    let r_p = a_au * (1.0 - ecc);
    let mu = G_ASTRO * (m1 + m2);
    let v_p = (mu * (2.0 / r_p - 1.0 / a_au)).sqrt();

    let co_wd_comp = Composition {
        silicate_frac: 0.45,
        metal_frac: 0.45,
        organics_frac: 0.10,
        ice_frac: 0.0,
        gas_frac: 0.0,
    };

    let primary_ent = commands
        .spawn((
            CelestialBody {
                name: "CO White Dwarf Primary (0.85 M☉)".to_string(),
                body_type: BodyType::WhiteDwarf,
            },
            CentralStar,
            Mass(m1),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            SimAcceleration::default(),
            Radius(r1),
            Temperature(32_000.0),
            Luminosity(0.045),
            AngularMomentum(DVec3::ZERO),
            co_wd_comp,
            {
                let mut spin = SpinState::default();
                spin.set_period_and_tilt(0.025, 4.0, m1, r1);
                spin
            },
            RelativisticState::compact_binary(m1, m2, a_au, ecc),
        ))
        .id();

    let pos_donor = DVec3::new(r_p, 0.0, 0.0);
    // Counter-clockwise orbit viewed from +Y so h = r × v points along +Y
    let vel_donor = DVec3::new(0.0, 0.0, -v_p);

    let donor_ent = commands
        .spawn((
            CelestialBody {
                name: "CO White Dwarf Donor (0.72 M☉)".to_string(),
                body_type: BodyType::WhiteDwarf,
            },
            Mass(m2),
            SimPosition(pos_donor),
            SimVelocity(vel_donor),
            SimAcceleration::default(),
            Radius(r2),
            Temperature(24_000.0),
            Luminosity(0.025),
            AngularMomentum(pos_donor.cross(vel_donor) * m2),
            co_wd_comp,
            {
                let mut spin = SpinState::default();
                spin.set_period_and_tilt(0.032, 6.0, m2, r2);
                spin
            },
            RocheLobeOverflow {
                companion: primary_ent,
                mass_transfer_rate: 1.5e-5,
                l1_distance_au: a_au * 0.48,
            },
            RelativisticState::compact_binary(m1, m2, a_au, ecc),
        ))
        .id();

    (primary_ent, donor_ent)
}

/// Spawns the Neutron Star–Spinning Kerr Black Hole Tidal Disruption Merger scenario.
///
/// Places a rapidly spinning prograde $7.5\,M_\odot$ Kerr black hole ($a_* = 0.88$,
/// $r_{\text{ISCO}} \approx 2.45\,r_g < r_{\text{tidal}}$) and a magnetized $1.45\,M_\odot$
/// neutron star at $a = 3.6 \times 10^{-5}\,\text{AU}$ with an active glowing tidal accretion
/// stream, rapid Peters GW inspiral chirp, tidal disruption outside ISCO, collimated short-GRB
/// polar jets, and a lanthanide-rich r-process kilonova fireball.
pub fn spawn_ns_bh_merger_scenario(
    commands: &mut Commands,
    disk_params: &mut DiskParameters,
) -> (Entity, Entity) {
    disk_params.central_star_mass = 7.5;
    disk_params.inner_radius_au = 2.0e-7;
    disk_params.outer_radius_au = 4.0e-4;
    disk_params.disk_mass = 0.0;

    let m_bh = 7.5; // Spinning Kerr Black Hole (M_sun)
    let m_ns = 1.45; // Magnetized Neutron Star (M_sun)
    let r_bh = calculate_schwarzschild_radius(m_bh).max(1e-8); // ~22.15 km (~1.48e-7 AU)
    let r_ns = 12.0 * 1000.0 / AU_TO_METERS; // 12 km (~8.02e-8 AU)
    let a_au = 1.2e-4; // ~18,000 km: smooth 13.9 s orbit at Real-Time (tau_merge ~ 222 d)
    let ecc = 0.14;

    let r_p = a_au * (1.0 - ecc);
    let mu = G_ASTRO * (m_bh + m_ns);
    let v_p = (mu * (2.0 / r_p - 1.0 / a_au)).sqrt();

    let mut bh_jet = RelativisticJetState::black_hole(m_bh);
    bh_jet.jet_length_au = 2.6e-4;
    bh_jet.opening_angle_rad = 0.035;
    bh_jet.is_accreting = true;

    let bh_ent = commands
        .spawn((
            CelestialBody {
                name: "Kerr Black Hole Primary (7.5 M☉)".to_string(),
                body_type: BodyType::BlackHole,
            },
            CentralStar,
            Mass(m_bh),
            SimPosition(DVec3::ZERO),
            SimVelocity(DVec3::ZERO),
            SimAcceleration::default(),
            Radius(r_bh),
            Temperature(10.0),
            Luminosity(0.0),
            AngularMomentum(DVec3::ZERO),
            Composition::metal_rich(),
            KerrBlackHole::new(m_bh, 0.88, DVec3::Y),
            bh_jet,
            RelativisticState::compact_binary(m_bh, m_ns, a_au, ecc),
        ))
        .id();

    let pos_ns = DVec3::new(r_p, 0.0, 0.0);
    // Counter-clockwise orbit viewed from +Y so h = r × v aligns with Kerr spin axis (+Y, prograde)
    let vel_ns = DVec3::new(0.0, 0.0, -v_p);

    let ns_ent = commands
        .spawn((
            CelestialBody {
                name: "Magnetized Neutron Star (1.45 M☉)".to_string(),
                body_type: BodyType::Pulsar,
            },
            Mass(m_ns),
            SimPosition(pos_ns),
            SimVelocity(vel_ns),
            SimAcceleration::default(),
            Radius(r_ns),
            Temperature(950_000.0),
            Luminosity(0.03),
            AngularMomentum(pos_ns.cross(vel_ns) * m_ns),
            Composition::metal_rich(),
            {
                let mut spin = SpinState::default();
                spin.set_period_and_tilt(0.028 / 3600.0, 18.0, m_ns, r_ns);
                spin
            },
            ElectromagneticFieldState {
                magnetic_field_gauss: 2.5e12,
                rotation_period_sec: 0.028,
                magnetic_inclination_rad: 0.32,
                jet_length_au: 4.5e-5,
                synchrotron_intensity: 1.4,
            },
            PulsarGlitchState::default(),
            RelativisticState::compact_binary(m_bh, m_ns, a_au, ecc),
        ))
        .insert((
            RocheLobeOverflow {
                companion: bh_ent,
                mass_transfer_rate: 8.5e-5,
                l1_distance_au: a_au * 0.30,
            },
            {
                let mut ns_jet = RelativisticJetState::pulsar(0.028);
                ns_jet.jet_length_au = 4.5e-5;
                ns_jet.opening_angle_rad = 0.038;
                ns_jet
            },
        ))
        .id();

    (bh_ent, ns_ent)
}
