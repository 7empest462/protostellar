//! Deterministic 3D inflationary Gaussian perturbation field ($P(k) \propto k^{n_s} T_{\text{BBKS}}^2(k)$),
//! spherical-collapse halo peak finder, Lyman–Werner $J_{21}$ flux evaluation, and early SMBH seeding.

use bevy::math::DVec3;

use super::friedmann::linear_growth_factor;
use super::types::{
    COSMOLOGY_BOX_HALF_EXTENT, COSMOLOGY_MODE_COUNT, CosmologyConfig, CosmologyHaloNode,
    CosmologyMode, CosmologyState, SmhbSeedChannel,
};

/// Critical linear overdensity for spherical collapse ($\delta_c \approx 1.686$).
pub const SPHERICAL_COLLAPSE_DELTA_C: f64 = 1.686;

/// Critical Lyman–Werner UV flux $J_{21,\text{crit}}$ for atomic-cooling $\text{H}_2$ suppression
/// leading to Direct-Collapse Black Hole (DCBH) formation.
pub const LYMAN_WERNER_J21_CRIT: f64 = 30.0;

/// BBKS cold-dark-matter transfer function $T(q)$ approximation (Bardeen et al. 1986).
#[must_use]
pub fn bbks_transfer(k_cmpc: f64, omega_m_h2: f64) -> f64 {
    let gamma = omega_m_h2.max(0.02);
    let q = (k_cmpc / (gamma * 2.5)).max(1.0e-4);
    let ln_term = (1.0 + 2.34 * q).ln() / (2.34 * q);
    let poly = 1.0 + 3.89 * q + (16.1 * q).powi(2) + (5.46 * q).powi(3) + (6.71 * q).powi(4);
    (ln_term * poly.powf(-0.25)).clamp(0.01, 1.0)
}

/// Generates the deterministic 24-mode 3D Fourier spectrum shared by CPU halo detection and
/// the GPU Zel'dovich Cosmic Web compute shader.
#[must_use]
pub fn generate_fourier_modes(config: &CosmologyConfig) -> Vec<CosmologyMode> {
    let mut rng = fastrand::Rng::with_seed(config.seed ^ 0x9E37_79B9_7F4A_7C15);
    let om_h2 = config.omega_m * config.little_h() * config.little_h();
    let mut modes = Vec::with_capacity(COSMOLOGY_MODE_COUNT);

    for i in 0..COSMOLOGY_MODE_COUNT {
        // Stratified k-shells from large filament waves (k ~ 1.2) to halo peaks (k ~ 4.5)
        let shell = 1.15 + (i as f64 / COSMOLOGY_MODE_COUNT as f64) * 3.2;
        let cos_theta = rng.f64() * 2.0 - 1.0;
        let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
        let phi = rng.f64() * std::f64::consts::TAU;

        let kx = shell * sin_theta * phi.cos();
        let ky = shell * cos_theta;
        let kz = shell * sin_theta * phi.sin();

        let k_mag = shell.max(0.5);
        let transfer = bbks_transfer(k_mag * 0.628, om_h2);
        let pk_sqrt = k_mag.powf(0.5 * (config.spectral_index_ns - 1.0)) * transfer;
        let amp = (pk_sqrt * 0.42 * config.fluctuation_amp_mult.clamp(0.1, 6.0)) as f32;
        let phase = (rng.f64() * std::f64::consts::TAU) as f32;

        modes.push(CosmologyMode {
            wavevector: [kx as f32, ky as f32, kz as f32],
            amplitude: amp,
            phase,
        });
    }
    modes
}

/// Evaluates the dimensionless primordial overdensity field $\delta(\mathbf{x})$ at comoving
/// position `pos` inside `[-COSMOLOGY_BOX_HALF_EXTENT, +COSMOLOGY_BOX_HALF_EXTENT]^3`.
#[must_use]
pub fn sample_overdensity_field(pos: DVec3, modes: &[CosmologyMode]) -> f64 {
    let inv_box = std::f64::consts::PI / COSMOLOGY_BOX_HALF_EXTENT;
    let mut delta = 0.0_f64;
    for m in modes {
        let dot = (f64::from(m.wavevector[0]) * pos.x
            + f64::from(m.wavevector[1]) * pos.y
            + f64::from(m.wavevector[2]) * pos.z)
            * inv_box;
        delta += f64::from(m.amplitude) * (dot + f64::from(m.phase)).cos();
    }
    delta
}

/// Generates the deterministic set of 24 cosmological halo nodes at local peaks of the
/// 3D inflationary density field, assigning spherical-collapse virialization redshifts and
/// initial astrophysical SMBH seeding pathways.
#[must_use]
pub fn generate_cosmology_halos(
    config: &CosmologyConfig,
    modes: &[CosmologyMode],
) -> Vec<CosmologyHaloNode> {
    let mut octants: [Vec<(DVec3, f64)>; 8] = std::array::from_fn(|_| Vec::with_capacity(64));
    let grid_n = 9i32;
    let span = COSMOLOGY_BOX_HALF_EXTENT * 0.84;

    for ix in 0..grid_n {
        for iy in 0..grid_n {
            for iz in 0..grid_n {
                let fx = (f64::from(ix) / f64::from(grid_n - 1)) * 2.0 - 1.0;
                let fy = (f64::from(iy) / f64::from(grid_n - 1)) * 2.0 - 1.0;
                let fz = (f64::from(iz) / f64::from(grid_n - 1)) * 2.0 - 1.0;
                let pos = DVec3::new(fx * span, fy * span * 0.82, fz * span);
                let r = pos.length();
                if r < COSMOLOGY_BOX_HALF_EXTENT * 0.14 || r > COSMOLOGY_BOX_HALF_EXTENT * 0.86 {
                    continue;
                }
                let delta = sample_overdensity_field(pos, modes);
                let oct = usize::from(pos.x >= 0.0)
                    | (usize::from(pos.y >= 0.0) << 1)
                    | (usize::from(pos.z >= 0.0) << 2);
                if let Some(bucket) = octants.get_mut(oct) {
                    bucket.push((pos, delta));
                }
            }
        }
    }

    for bucket in &mut octants {
        bucket.sort_by(|a, b| b.1.total_cmp(&a.1));
    }

    // Round-robin across all 8 octants (3 waves = 24 nodes) so Little Red Dots, SMBHs,
    // and Pop-III galaxies span the ENTIRE 3D Cosmic Web sphere instead of clustering in one lobe.
    let min_sep = COSMOLOGY_BOX_HALF_EXTENT * 0.21;
    let mut selected: Vec<(DVec3, f64)> = Vec::with_capacity(24);
    for _wave in 0..3 {
        for bucket in &octants {
            if selected.len() >= 24 {
                break;
            }
            if let Some(&(pos, delta)) = bucket
                .iter()
                .find(|&&(p, _)| selected.iter().all(|(s, _)| s.distance(p) >= min_sep))
            {
                selected.push((pos, delta.max(0.22)));
            }
        }
    }

    // Fallback deterministic Fibonacci sphere if extreme config left fewer than 16 nodes
    if selected.len() < 16 {
        let golden_angle = std::f64::consts::PI * (3.0 - 5.0_f64.sqrt());
        for i in selected.len()..24 {
            let y_unit = 1.0 - (i as f64 + 0.5) / 12.0;
            let r_xz = (1.0 - y_unit * y_unit).max(0.0).sqrt();
            let theta = golden_angle * (i as f64);
            let rad = COSMOLOGY_BOX_HALF_EXTENT * (0.35 + ((i % 3) as f64) * 0.20);
            selected.push((
                DVec3::new(
                    rad * r_xz * theta.cos(),
                    rad * y_unit * 0.8,
                    rad * r_xz * theta.sin(),
                ),
                0.45 + 0.05 * (24 - i) as f64,
            ));
        }
    }

    let max_delta = selected.iter().map(|(_, d)| *d).fold(0.25_f64, f64::max);

    let mut halos = Vec::with_capacity(selected.len());
    for (idx, (pos, delta)) in selected.into_iter().enumerate() {
        let norm_rank = (delta / max_delta).clamp(0.25, 1.0);
        let sigma_peak = (2.1 + 2.6 * norm_rank) * config.fluctuation_amp_mult.clamp(0.2, 5.0);

        // Assign channel hierarchy across the 24 full-web cosmic nodes:
        // - Top 6 multi-octant junctions: candidate Heavy Direct-Collapse BH -> LRD
        //   (or Primordial BH if fluctuation_amp_mult >= 2.8)
        // - Next 6 secondary junctions: Runaway Cluster Medium Seeds
        // - Remaining 12 minihalos: Pop-III Cosmic Dawn stars -> Light-Seed BHs
        let (seed_channel, base_z_vir, host_halo_mass_solar) =
            if idx < 2 && config.fluctuation_amp_mult >= 2.8 {
                (
                    SmhbSeedChannel::PrimordialBlackHole,
                    4500.0 + (2 - idx) as f64 * 1200.0,
                    2.5e7 * norm_rank,
                )
            } else if idx < 6 {
                (
                    SmhbSeedChannel::LymanWernerDirectCollapse,
                    12.8 - idx as f64 * 0.55,
                    (1.2e8 + 2.8e8 * norm_rank) * (config.omega_m / 0.315).clamp(0.2, 3.0),
                )
            } else if idx < 12 {
                (
                    SmhbSeedChannel::ClusterRunawayMedium,
                    16.2 - (idx - 6) as f64 * 0.75,
                    (1.8e7 + 2.2e7 * norm_rank) * (config.omega_m / 0.315).clamp(0.2, 3.0),
                )
            } else {
                (
                    SmhbSeedChannel::PopIIILightSeed,
                    25.5 - (idx - 12) as f64 * 0.85,
                    (8.0e5 + 3.5e6 * norm_rank) * (config.omega_m / 0.315).clamp(0.2, 3.0),
                )
            };

        // Modulate collapse redshift by linear growth amplitude (higher sigma collapses earlier)
        let amp_shift = config.fluctuation_amp_mult.clamp(0.2, 5.0).powf(0.45);
        let collapse_redshift = if seed_channel == SmhbSeedChannel::PrimordialBlackHole {
            base_z_vir
        } else {
            (base_z_vir * amp_shift).clamp(5.0, 38.0)
        };

        halos.push(CosmologyHaloNode {
            node_id: idx as u32,
            comoving_pos: pos,
            sigma_peak,
            collapse_redshift,
            host_halo_mass_solar,
            seed_channel,
            lyman_werner_j21: 0.0,
            has_spawned: false,
            has_collapsed_to_bh: false,
            entity: None,
        });
    }

    halos
}

/// Evaluates whether a halo node has crossed spherical-collapse virialization at the current
/// scale factor `a`, accounting for Dark Energy suppression of $D(a)$.
#[must_use]
pub fn is_halo_virialized(
    node: &CosmologyHaloNode,
    scale_factor: f64,
    redshift: f64,
    config: &CosmologyConfig,
) -> bool {
    if node.seed_channel == SmhbSeedChannel::PrimordialBlackHole {
        return redshift <= node.collapse_redshift;
    }
    // Check both redshift threshold and actual linear growth D(a) vs Planck reference D_ref
    let d_now = linear_growth_factor(scale_factor, config);
    let a_vir_ref = 1.0 / (1.0 + node.collapse_redshift);
    let planck = CosmologyConfig::planck_2018();
    let d_req = linear_growth_factor(a_vir_ref, &planck) * (SPHERICAL_COLLAPSE_DELTA_C / 1.686)
        / config.fluctuation_amp_mult.clamp(0.2, 5.0);
    redshift <= node.collapse_redshift && d_now >= d_req * 0.85
}

/// Computes the local Lyman–Werner ($11.2\text{–}13.6\text{ eV}$) UV background intensity $J_{21}$
/// at `target_pos` produced by already-ignited neighboring Pop-III halos.
#[must_use]
pub fn evaluate_local_lyman_werner_j21(
    target_id: u32,
    target_pos: DVec3,
    halos: &[CosmologyHaloNode],
    config: &CosmologyConfig,
) -> f64 {
    if config.lyman_werner_efficiency <= 0.001 {
        return 0.0;
    }
    let mut flux = 0.0_f64;
    for h in halos {
        if h.node_id == target_id || !h.has_spawned {
            continue;
        }
        if matches!(
            h.seed_channel,
            SmhbSeedChannel::PopIIILightSeed | SmhbSeedChannel::ClusterRunawayMedium
        ) {
            let d_units = h
                .comoving_pos
                .distance(target_pos)
                .max(COSMOLOGY_BOX_HALF_EXTENT * 0.13);
            // Normalized so 2–3 nearby Pop-III starbursts within ~0.35 box half-width
            // yield J_21 ~ 40–120 (> J_crit = 30), triggering H2 photodissociation -> DCBH.
            let dist_norm = d_units / (COSMOLOGY_BOX_HALF_EXTENT * 0.55);
            flux += 22.0 / (dist_norm * dist_norm);
        }
    }
    flux * config.lyman_werner_efficiency.clamp(0.0, 5.0)
}

/// Populates (or regenerates) `modes` and `halos` on `CosmologyState` from `CosmologyConfig`.
pub fn rebuild_cosmology_field(state: &mut CosmologyState, config: &CosmologyConfig) {
    state.modes = generate_fourier_modes(config);
    state.halos = generate_cosmology_halos(config, &state.modes);
    state.field_generation = state.field_generation.wrapping_add(1);
    state.pbh_count = 0;
    state.pop3_count = 0;
    state.light_seed_bh_count = 0;
    state.medium_seed_bh_count = 0;
    state.lrd_count = 0;
    state.max_smbh_mass_solar = 0.0;
    state.reionized_fraction = 0.0;
}
