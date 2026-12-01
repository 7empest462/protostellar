//! Pure helper functions for GPU disk nucleation promotion.

use crate::simulation::components::*;
use crate::utils::constants::*;
pub(super) fn sanitize_gpu_nucleation_composition(raw: [f32; 4]) -> Composition {
    let sil = f64::from(raw[0].clamp(0.0, 1.0));
    let ice = f64::from(raw[1].clamp(0.0, 1.0));
    let met = f64::from(raw[2].clamp(0.0, 1.0));
    let gas = f64::from(raw[3].clamp(0.0, 1.0));
    let sum = sil + ice + met + gas;
    if sum > 1.0 && sum.is_finite() {
        Composition {
            silicate_frac: sil / sum,
            ice_frac: ice / sum,
            metal_frac: met / sum,
            organics_frac: 0.0,
            gas_frac: gas / sum,
        }
    } else if sum > 1e-4 && sum.is_finite() {
        Composition {
            silicate_frac: sil,
            ice_frac: ice,
            metal_frac: met,
            organics_frac: (1.0 - sum).max(0.0),
            gas_frac: gas,
        }
    } else {
        Composition::carbonaceous()
    }
}

/// Tighter exclusion spacing for minor belt clumps so asteroid belts can pack densely.
pub(super) fn effective_nucleation_separation_sq(
    is_massive_disk: bool,
    mass: f64,
    zone_kind: u32,
    r_au: f64,
    snow_line_au: f64,
    default_sq: f64,
) -> f64 {
    let belt_scale = (snow_line_au / 2.7).clamp(0.25, 4.0);
    let is_minor_belt_clump = !is_massive_disk
        && mass < 0.004 * EARTH_MASS_SOLAR
        && (zone_kind == 3
            || (1.85 * belt_scale..=3.85 * belt_scale).contains(&r_au)
            || r_au >= 15.0 * belt_scale);
    if is_minor_belt_clump {
        0.024 * 0.024
    } else {
        default_sq
    }
}
