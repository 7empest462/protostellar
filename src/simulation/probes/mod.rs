use bevy::math::DVec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::game::ui::NotificationToast;
use crate::simulation::components::*;
use crate::simulation::resources::SimulationConfig;

mod arrival;
pub mod comms;
mod gizmos;
pub mod health;
mod meshes;
pub mod missions;
pub mod navigation;
pub mod transfer;

pub use comms::*;
pub use gizmos::draw_probe_navigation_gizmos;
pub use health::*;
pub use missions::*;
pub use transfer::snap_landed_probes_to_adaptive_surface;

use meshes::spawn_probe_mesh_hierarchy;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ProbeGuidanceMode {
    #[default]
    FastKinematic,
    BallisticTransfer,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProbeType {
    Orbiter,
    Rover,
    /// Interplanetary O'Neill rotating-habitat Colony Ark that establishes off-world civilizations.
    ColonyArk,
    /// Orbital Terraformer Vanguard carrying atmospheric processors and solar mirror arrays.
    TerraformerShip,
    /// Interstellar Generation / Laser-Sail Ark capable of multi-system jumps with persistent lineage.
    InterstellarArk,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProbeStatus {
    Transit,
    InOrbit,
    Landed,
}

#[derive(Component, Debug, Clone, Serialize, Deserialize)]
pub struct SpaceProbe {
    pub probe_type: ProbeType,
    pub status: ProbeStatus,
    pub id: usize,
    pub orientation: bevy::math::DQuat,
    pub landed_unspun_pos: Option<bevy::math::DVec3>,
    pub orbit_axis: Option<bevy::math::DVec3>,
    pub arrival_time: Option<f64>,
    /// Unspun tangent heading vector for autonomous surface rover geodesic traversal
    pub rover_heading_unspun: Option<bevy::math::DVec3>,
    /// Cumulative distance driven across the planetary surface (km)
    pub distance_driven_km: f64,
    /// Number of crustal core / astrobiological samples collected
    pub samples_collected: u32,
    /// Recent surface traverse trail unit normals in the planet's unspun body frame
    pub traverse_trail_unspun: Vec<bevy::math::DVec3>,
    /// Latest scientific discovery / surface assay summary
    pub latest_assay: String,
    /// Manual interstellar escape burn override: propels spacecraft continuously outward from origin
    #[serde(default)]
    pub deep_space_escape: bool,
    /// Manual heliocentric stationkeeping override: holds circular orbit at current heliocentric position
    #[serde(default)]
    pub station_hold: bool,
    /// Player-commanded additive cruise speed boost (AU/yr) from manual thruster burns
    #[serde(default)]
    pub manual_speed_boost: f64,
    /// Transit guidance law: fast kinematic ion cruise vs. N-body ballistic Hohmann transfer
    #[serde(default)]
    pub guidance_mode: ProbeGuidanceMode,
    /// Planned total Hohmann transfer delta-v (km/s) at launch
    #[serde(default)]
    pub planned_transfer_dv_kms: f64,
    /// Remaining mid-course correction (MCC) delta-v fuel budget (km/s)
    #[serde(default)]
    pub mcc_delta_v_remaining_kms: f64,
    /// Cumulative heliocentric speed boost gained from planetary gravity assists (km/s)
    #[serde(default)]
    pub gravity_assist_dv_kms: f64,
    /// Number of intermediate planetary gravity-assist flybys executed during transit
    #[serde(default)]
    pub gravity_assist_count: u32,
    /// Most recent body that provided a gravity-assist flyby
    #[serde(default)]
    pub last_assist_body: Option<String>,
    /// Remaining vertical altitude fraction above host surface during powered rover landing (`0.0` = wheels on ground)
    #[serde(default)]
    pub landing_altitude_frac: f32,
    /// Structured mission plan (survey target, instruments, power/fuel budgets, objectives)
    #[serde(default)]
    pub mission_plan: ProbeMissionPlan,
    /// Persistent time-series archive of timestamped scientific observations with uncertainty & provenance
    #[serde(default)]
    pub observations: Vec<ScientificObservation>,
    /// Deep-space radio link, blackout status, onboard buffer, and orbiter relay state
    #[serde(default)]
    pub comms: ProbeCommsState,
    /// Optional spacecraft hardware health, radiation/dust wear, and fault state
    #[serde(default)]
    pub health: SpacecraftHealthState,
}

impl Default for SpaceProbe {
    fn default() -> Self {
        Self::new(ProbeType::Orbiter, 0)
    }
}

impl SpaceProbe {
    pub fn new(probe_type: ProbeType, id: usize) -> Self {
        let default_plan = ProbeMissionPlan::for_survey_target(
            probe_type,
            "Target",
            ProbeSurveyTarget::FullMultiBandSurvey,
        );
        let default_health = SpacecraftHealthState::new_nominal(&default_plan.mounted_instruments);
        Self {
            probe_type,
            status: ProbeStatus::Transit,
            id,
            orientation: bevy::math::DQuat::IDENTITY,
            landed_unspun_pos: None,
            orbit_axis: None,
            arrival_time: None,
            rover_heading_unspun: None,
            distance_driven_km: 0.0,
            samples_collected: 0,
            traverse_trail_unspun: Vec::new(),
            latest_assay: String::from("Deep-space telemetry nominal; awaiting target encounter"),
            deep_space_escape: false,
            station_hold: false,
            manual_speed_boost: 0.0,
            guidance_mode: ProbeGuidanceMode::FastKinematic,
            planned_transfer_dv_kms: 0.0,
            mcc_delta_v_remaining_kms: 0.0,
            gravity_assist_dv_kms: 0.0,
            gravity_assist_count: 0,
            last_assist_body: None,
            landing_altitude_frac: 0.0,
            mission_plan: default_plan,
            observations: Vec::new(),
            comms: ProbeCommsState::for_probe_type(probe_type),
            health: default_health,
        }
    }

    /// Returns planetographic `(latitude_deg, longitude_deg)` in the planet's body frame if landed.
    pub fn surface_lat_lon_deg(&self) -> Option<(f64, f64)> {
        let n = self.landed_unspun_pos?.normalize_or_zero();
        if n.length_squared() < 0.5 {
            return None;
        }
        let lat_deg = n.y.clamp(-1.0, 1.0).asin().to_degrees();
        let lon_deg = n.z.atan2(n.x).to_degrees();
        Some((lat_deg, lon_deg))
    }
}

#[derive(Component, Debug, Clone)]
pub struct FlightComputer {
    pub target_entity: Entity,
    pub target_name: String,
    pub launch_pos: DVec3,
    pub distance_to_target: f64,
    pub relative_speed: f64,
}

#[derive(Component, Debug, Clone)]
pub struct LaunchProbeRequest {
    pub target: Entity,
    pub guidance_mode: ProbeGuidanceMode,
    /// Optional explicit spacecraft class (`ColonyArk`, `TerraformerShip`, etc.); `None` auto-selects Orbiter/Rover.
    pub requested_type: Option<ProbeType>,
}

impl LaunchProbeRequest {
    pub fn fast(target: Entity) -> Self {
        Self {
            target,
            guidance_mode: ProbeGuidanceMode::FastKinematic,
            requested_type: None,
        }
    }

    pub fn ballistic(target: Entity) -> Self {
        Self {
            target,
            guidance_mode: ProbeGuidanceMode::BallisticTransfer,
            requested_type: None,
        }
    }

    pub fn colony_ark(target: Entity) -> Self {
        Self {
            target,
            guidance_mode: ProbeGuidanceMode::FastKinematic,
            requested_type: Some(ProbeType::ColonyArk),
        }
    }

    pub fn terraformer(target: Entity) -> Self {
        Self {
            target,
            guidance_mode: ProbeGuidanceMode::FastKinematic,
            requested_type: Some(ProbeType::TerraformerShip),
        }
    }
}

#[derive(Resource, Default)]
pub struct ProbeCounter(pub usize);

/// Marker inserted once a `SpaceProbe`'s 3D orbiter/rover mesh hierarchy has been spawned.
#[derive(Component, Debug, Default)]
pub struct ProbeMeshAttached;

pub struct ProbesPlugin;

impl Plugin for ProbesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProbeCounter>()
            .add_systems(
                Update,
                (process_launch_requests, attach_missing_probe_meshes),
            )
            .add_systems(
                Update,
                (
                    navigation::probe_navigation_system
                        .after(crate::simulation::step_physics_simulation),
                    sync_probe_transforms.after(navigation::probe_navigation_system),
                ),
            );
    }
}

/// Ensures restored probes (from save/seed loads) and mission probes receive their 3D mesh hierarchy
/// and `Transform` / `Visibility` / `VisualBody` components automatically when rendering assets exist.
fn attach_missing_probe_meshes(
    mut commands: Commands,
    probes: Query<(Entity, &SpaceProbe, &SimPosition, Has<Transform>), Without<ProbeMeshAttached>>,
    mut opt_meshes: Option<ResMut<Assets<Mesh>>>,
    mut opt_materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut opt_tech_mats: Option<ResMut<Assets<crate::rendering::effects::MegastructureMaterial>>>,
    config: Option<Res<crate::simulation::resources::SimulationConfig>>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
) {
    let (Some(meshes), Some(materials)) = (&mut opt_meshes, &mut opt_materials) else {
        return;
    };
    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let min_vis_r = config
        .as_ref()
        .map_or(0.00035, |c| c.min_body_visual_radius * 0.45);
    for (ent, probe, pos, has_tf) in probes.iter() {
        if let Ok(mut cmd) = commands.get_entity(ent) {
            if !has_tf {
                cmd.try_insert((
                    Transform::from_translation(origin.to_render(pos.0))
                        .with_scale(Vec3::splat(min_vis_r)),
                    GlobalTransform::default(),
                    Visibility::default(),
                    InheritedVisibility::default(),
                    ViewVisibility::default(),
                    crate::rendering::bodies::VisualBody,
                ));
            }
            cmd.try_insert(ProbeMeshAttached);
        }
        spawn_probe_mesh_hierarchy(
            &mut commands,
            ent,
            probe.probe_type,
            meshes,
            materials,
            opt_tech_mats.as_deref_mut(),
        );
    }
}

pub fn sync_probe_transforms(
    mut probes: Query<(
        &mut Transform,
        &crate::simulation::components::SimPosition,
        &SpaceProbe,
        Option<&FlightComputer>,
    )>,
    targets: Query<(Option<&Transform>, Option<&Radius>, &CelestialBody), Without<SpaceProbe>>,
    config: Option<Res<crate::simulation::resources::SimulationConfig>>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
) {
    let origin = opt_origin.as_deref().copied().unwrap_or_default();
    let transit_vis_r = config
        .as_ref()
        .map_or(0.00008, |c| c.min_body_visual_radius * 0.08);

    for (mut transform, pos, probe, opt_computer) in probes.iter_mut() {
        transform.translation = origin.to_render(pos.0);

        let resolve_target_vis_rad = || {
            opt_computer
                .and_then(|comp| targets.get(comp.target_entity).ok())
                .and_then(|(opt_t, opt_r, body)| {
                    let r = opt_r.map_or(0.001, |rad| rad.0);
                    opt_t
                        .map(|t| t.scale.x)
                        .filter(|&s| {
                            s.is_finite() && s > 1e-10 && !((s - 1.0).abs() < 1e-6 && r < 0.25)
                        })
                        .or_else(|| {
                            config
                                .as_ref()
                                .map(|c| c.calc_visual_radius_for_type(r, body.body_type))
                        })
                })
                .unwrap_or(0.001)
        };

        let scale = match probe.status {
            ProbeStatus::Transit => transit_vis_r,
            ProbeStatus::InOrbit => {
                let target_vis_rad = resolve_target_vis_rad();
                (target_vis_rad * 0.08).clamp(1e-8, transit_vis_r * 0.65)
            }
            ProbeStatus::Landed => {
                let target_vis_rad = resolve_target_vis_rad();

                // When landed on a planetary body, shrink from exaggerated transit icon scale
                // to a realistic planetary surface rover scale (~0.0006 * host visual radius)
                (target_vis_rad * 0.0006).clamp(1e-9, 0.00004)
            }
        };

        transform.scale = Vec3::splat(scale);
        transform.rotation = Quat::from_xyzw(
            probe.orientation.x as f32,
            probe.orientation.y as f32,
            probe.orientation.z as f32,
            probe.orientation.w as f32,
        );
    }
}

fn process_launch_requests(
    mut commands: Commands,
    requests: Query<(Entity, &LaunchProbeRequest)>,
    targets: Query<TargetData>,
    candidates: Query<LaunchCandidateData, Without<SpaceProbe>>,
    mut probe_counter: ResMut<ProbeCounter>,
    mut toast: Option<ResMut<NotificationToast>>,
    mut opt_meshes: Option<ResMut<Assets<Mesh>>>,
    mut opt_materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut opt_tech_mats: Option<ResMut<Assets<crate::rendering::effects::MegastructureMaterial>>>,
    config: Option<Res<SimulationConfig>>,
    opt_origin: Option<Res<crate::rendering::origin::RenderOrigin>>,
    opt_planner: Option<Res<ProbeMissionPlannerState>>,
) {
    for (req_ent, req) in requests.iter() {
        if let Ok(mut cmd) = commands.get_entity(req_ent) {
            cmd.try_despawn();
        }

        // 1. Identify best civilized origin world in the system
        let (origin_entity, origin_name, origin_pos, origin_vel, origin_rad, origin_body_type) =
            find_launch_origin(req.target, &candidates);

        // 2. Resolve destination target
        let (
            effective_target,
            target_name,
            target_pos,
            target_vel,
            _target_rad,
            is_gas_giant_or_star,
        ) = resolve_destination_target(
            req.target,
            origin_entity,
            origin_pos,
            &origin_name,
            origin_vel,
            origin_rad,
            &candidates,
            &targets,
        );

        let to_target = target_pos - origin_pos;
        let dir = if to_target.length_squared() > 1e-8 {
            to_target.normalize()
        } else {
            DVec3::X
        };

        let origin_vis_rad = config.as_ref().map_or(origin_rad, |c| {
            f64::from(c.calc_visual_radius_for_type(origin_rad, origin_body_type))
        });

        let dist_to_target = to_target.length();
        let spawn_offset = compute_launch_spawn_offset(
            req.guidance_mode,
            origin_entity,
            origin_pos,
            origin_vis_rad,
            dist_to_target,
            &candidates,
        );
        let start_pos = origin_pos + dir * spawn_offset;

        probe_counter.0 += 1;
        let probe_id = probe_counter.0;

        let (probe_type, probe_label) = match req.requested_type {
            Some(ProbeType::ColonyArk) => (ProbeType::ColonyArk, "Colony Ark"),
            Some(ProbeType::InterstellarArk) => (ProbeType::InterstellarArk, "Interstellar Ark"),
            Some(ProbeType::TerraformerShip) => (ProbeType::TerraformerShip, "Terraformer"),
            Some(ProbeType::Orbiter) => (ProbeType::Orbiter, "Orbiter"),
            Some(ProbeType::Rover) if !is_gas_giant_or_star => (ProbeType::Rover, "Rover"),
            _ if is_gas_giant_or_star || probe_id.is_multiple_of(2) => {
                (ProbeType::Orbiter, "Orbiter")
            }
            _ => (ProbeType::Rover, "Rover"),
        };
        let is_orbiter = probe_type != ProbeType::Rover;

        let mut space_probe = SpaceProbe::new(probe_type, probe_id);
        let survey_target = opt_planner
            .as_deref()
            .map_or(ProbeSurveyTarget::FullMultiBandSurvey, |p| {
                p.default_survey_target
            });
        space_probe.mission_plan =
            ProbeMissionPlan::for_survey_target(probe_type, &target_name, survey_target);
        space_probe.health =
            SpacecraftHealthState::new_nominal(&space_probe.mission_plan.mounted_instruments);
        let (start_vel, initial_rel_speed) = configure_probe_launch_trajectory(
            req.guidance_mode,
            &mut space_probe,
            origin_pos,
            origin_vel,
            target_pos,
            target_vel,
            dir,
            dist_to_target,
            &candidates,
        );

        let mode_tag = if req.guidance_mode == ProbeGuidanceMode::BallisticTransfer {
            " [Hohmann]"
        } else {
            ""
        };
        let full_name = format!("🚀 {probe_label} #{probe_id}{mode_tag} (to {target_name})");
        let probe_entity = spawn_launched_probe_entity(
            &mut commands,
            space_probe,
            effective_target,
            &target_name,
            &full_name,
            start_pos,
            start_vel,
            dist_to_target,
            initial_rel_speed,
            is_orbiter,
            config.as_deref(),
            opt_origin.as_deref(),
        );

        if let (Some(meshes), Some(materials)) = (&mut opt_meshes, &mut opt_materials) {
            spawn_probe_mesh_hierarchy(
                &mut commands,
                probe_entity,
                probe_type,
                meshes,
                materials,
                opt_tech_mats.as_deref_mut(),
            );
            commands.entity(probe_entity).try_insert(ProbeMeshAttached);
        }

        if let Some(ref mut t) = toast {
            t.message = format!(
                "🚀 Launched {probe_label} #{probe_id} from {origin_name} to explore {target_name}! Click [{probe_label} #{probe_id}] below to track."
            );
            t.timer = 5.0;
        }

        bevy::log::info!("🚀 {} launched toward {}", full_name, target_name);
    }
}

fn compute_launch_spawn_offset(
    guidance_mode: ProbeGuidanceMode,
    origin_entity: Entity,
    origin_pos: DVec3,
    origin_vis_rad: f64,
    dist_to_target: f64,
    candidates: &Query<LaunchCandidateData, Without<SpaceProbe>>,
) -> f64 {
    // Only use patched-conic SOI departure offset for interplanetary transfers;
    // cislunar / local-satellite transfers (dist < 0.05 AU) stay inside the host planet's SOI.
    let origin_soi =
        if guidance_mode == ProbeGuidanceMode::BallisticTransfer && dist_to_target >= 0.05 {
            let origin_mass = candidates
                .get(origin_entity)
                .ok()
                .and_then(|(_, _, _, opt_m, ..)| opt_m.map(|m| m.0))
                .unwrap_or(0.0);
            let origin_r_orb = origin_pos.length().max(0.05);
            transfer::compute_sphere_of_influence_au(origin_mass, origin_r_orb, 1.0) * 1.15
        } else {
            0.0
        };
    (origin_vis_rad * 1.25)
        .max(origin_soi)
        .min(dist_to_target * 0.20)
        .max(1e-6)
}

#[allow(
    clippy::too_many_arguments,
    reason = "Spawning a launched probe bundles flight computer, kinematics, and visual transform components"
)]
fn spawn_launched_probe_entity(
    commands: &mut Commands,
    space_probe: SpaceProbe,
    effective_target: Entity,
    target_name: &str,
    full_name: &str,
    start_pos: DVec3,
    start_vel: DVec3,
    dist_to_target: f64,
    initial_rel_speed: f64,
    is_orbiter: bool,
    config: Option<&SimulationConfig>,
    opt_origin: Option<&crate::rendering::origin::RenderOrigin>,
) -> Entity {
    let min_vis_r = config.map_or(0.00035, |c| c.min_body_visual_radius * 0.45);
    let render_pos = opt_origin.copied().unwrap_or_default().to_render(start_pos);
    commands
        .spawn((
            space_probe,
            FlightComputer {
                target_entity: effective_target,
                target_name: target_name.to_string(),
                launch_pos: start_pos,
                distance_to_target: dist_to_target,
                relative_speed: initial_rel_speed,
            },
            SimPosition(start_pos),
            SimVelocity(start_vel),
            SimAcceleration::default(),
            Mass(0.0),
            Radius(if is_orbiter { 1.5e-11 } else { 1.0e-11 }),
            Temperature(290.0),
            Composition::metal_rich(),
            CelestialBody {
                body_type: BodyType::Asteroid,
                name: full_name.to_string(),
            },
            (
                Transform::from_translation(render_pos).with_scale(Vec3::splat(min_vis_r)),
                GlobalTransform::default(),
                Visibility::default(),
                InheritedVisibility::default(),
                ViewVisibility::default(),
                crate::rendering::bodies::VisualBody,
            ),
        ))
        .id()
}

type LaunchCandidateData<'a> = (
    Entity,
    &'a crate::simulation::components::SimPosition,
    &'a crate::simulation::components::SimVelocity,
    Option<&'a Mass>,
    Option<&'a Radius>,
    &'a CelestialBody,
    Option<&'a crate::simulation::components::BiosphereState>,
    Option<&'a crate::simulation::components::CentralStar>,
);

#[allow(
    clippy::too_many_arguments,
    reason = "Computes either fast kinematic or ballistic Hohmann departure kinematics at launch"
)]
fn configure_probe_launch_trajectory(
    guidance_mode: ProbeGuidanceMode,
    probe: &mut SpaceProbe,
    origin_pos: DVec3,
    origin_vel: DVec3,
    target_pos: DVec3,
    target_vel: DVec3,
    dir: DVec3,
    dist_to_target: f64,
    candidates: &Query<LaunchCandidateData, Without<SpaceProbe>>,
) -> (DVec3, f64) {
    probe.guidance_mode = guidance_mode;
    if guidance_mode == ProbeGuidanceMode::BallisticTransfer {
        // Local-system / cislunar transfer (e.g. Earth -> Moon, Jupiter -> Europa):
        // inject a planetocentric Trans-Lunar Injection (TLI) burn directly toward the satellite
        // with enough energy to climb out of the host planet's gravity well.
        if dist_to_target < 0.05 {
            let origin_mass = candidates
                .iter()
                .find(|(_, p, ..)| (p.0 - origin_pos).length() < 1e-6)
                .and_then(|(_, _, _, opt_m, ..)| opt_m.map(|m| m.0))
                .unwrap_or(0.0);
            let r_dep = (dist_to_target * 0.20).max(1e-4);
            let v_climb = (2.0 * crate::utils::constants::G_ASTRO * origin_mass / r_dep).sqrt();
            let tli_speed = (v_climb + (dist_to_target * 12.0).clamp(0.18, 0.75)).min(2.5);
            let tli_dv_kms = tli_speed * crate::utils::constants::AU_PER_YR_TO_KM_PER_S;
            probe.planned_transfer_dv_kms = tli_dv_kms;
            probe.mcc_delta_v_remaining_kms = 16.0;
            probe.latest_assay =
                format!("Trans-lunar ballistic injection complete (TLI Δv {tli_dv_kms:.2} km/s)");
            return (target_vel + dir * tli_speed, tli_speed);
        }

        let mut star_pos = DVec3::ZERO;
        let mut star_vel = DVec3::ZERO;
        let mut star_mass = 1.0_f64;
        let mut best_star_mass = 0.0_f64;
        for (_, pos, vel, opt_m, _, body, _, opt_star) in candidates.iter() {
            let m = opt_m.map_or(0.0, |mass| mass.0);
            if (opt_star.is_some() || body.body_type.is_star_or_remnant()) && m >= best_star_mass {
                best_star_mass = m;
                star_pos = pos.0;
                star_vel = vel.0;
                star_mass = m.max(0.08);
            }
        }
        let hohmann = transfer::compute_hohmann_transfer(
            origin_pos, origin_vel, target_pos, target_vel, star_pos, star_vel, star_mass,
        );
        probe.planned_transfer_dv_kms = hohmann.total_delta_v_kms;
        probe.mcc_delta_v_remaining_kms = (hohmann.total_delta_v_kms * 0.85).clamp(8.0, 30.0);
        probe.latest_assay = format!(
            "Ballistic Hohmann injection complete (Δv₁ {:.2} km/s, total Δv {:.2} km/s, ToF ≈ {:.2} yr)",
            hohmann.departure_delta_v_kms, hohmann.total_delta_v_kms, hohmann.transfer_time_yr
        );
        let rel_speed = (hohmann.departure_vel_au_yr - target_vel).length();
        (hohmann.departure_vel_au_yr, rel_speed)
    } else {
        let initial_boost = (dist_to_target * 5.0).clamp(0.8, 4.0);
        let base_vel = if dist_to_target < 0.05 {
            target_vel
        } else {
            origin_vel
        };
        (base_vel + dir * initial_boost, initial_boost)
    }
}

fn find_launch_origin(
    req_target: Entity,
    candidates: &Query<LaunchCandidateData, Without<SpaceProbe>>,
) -> (Entity, String, DVec3, DVec3, f64, BodyType) {
    let mut best_origin_score = -100.0f32;
    let mut origin_entity = req_target;
    let mut origin_pos = DVec3::ZERO;
    let mut origin_vel = DVec3::ZERO;
    let mut origin_rad = 0.005f64;
    let mut origin_body_type = BodyType::TerrestrialPlanet;
    let mut origin_name = "Solar Launch Station".to_string();

    for (ent, pos, vel, _opt_m, opt_r, body, opt_bio, opt_star) in candidates.iter() {
        let rad = opt_r.map_or(0.005, |r| r.0);
        if let Some(bio) = opt_bio {
            let score = 100.0 + bio.technosignature * 50.0;
            if score > best_origin_score {
                best_origin_score = score;
                origin_entity = ent;
                origin_pos = pos.0;
                origin_vel = vel.0;
                origin_rad = rad;
                origin_body_type = body.body_type;
                origin_name.clone_from(&body.name);
            }
        } else if crate::utils::math::contains_ignore_ascii_case(&body.name, "earth")
            && best_origin_score < 50.0
        {
            best_origin_score = 50.0;
            origin_entity = ent;
            origin_pos = pos.0;
            origin_vel = vel.0;
            origin_rad = rad;
            origin_body_type = body.body_type;
            origin_name.clone_from(&body.name);
        } else if opt_star.is_some() && best_origin_score < 0.0 {
            best_origin_score = 0.0;
            origin_entity = ent;
            origin_pos = pos.0;
            origin_vel = vel.0;
            origin_rad = rad;
            origin_body_type = body.body_type;
            origin_name.clone_from(&body.name);
        }
    }

    (
        origin_entity,
        origin_name,
        origin_pos,
        origin_vel,
        origin_rad,
        origin_body_type,
    )
}

type TargetData<'a> = (
    &'a SimPosition,
    &'a SimVelocity,
    Option<&'a Radius>,
    &'a CelestialBody,
);

#[allow(
    clippy::too_many_arguments,
    reason = "Target resolution requires origin parameters and candidate/target queries"
)]
fn resolve_destination_target(
    req_target: Entity,
    origin_entity: Entity,
    origin_pos: DVec3,
    origin_name: &str,
    origin_vel: DVec3,
    origin_rad: f64,
    candidates: &Query<LaunchCandidateData, Without<SpaceProbe>>,
    targets: &Query<TargetData>,
) -> (Entity, String, DVec3, DVec3, f64, bool) {
    if req_target == origin_entity {
        let mut best_target_score = -1000.0f32;
        let mut chosen_target = None;

        for (ent, pos, vel, _opt_m, opt_r, body, _opt_bio, opt_star) in candidates.iter() {
            if ent == origin_entity || opt_star.is_some() {
                continue;
            }
            let rad = opt_r.map_or(0.005, |r| r.0);
            let dist = (pos.0 - origin_pos).length() as f32;

            let mut score = match body.body_type {
                BodyType::Moon => 1000.0,
                BodyType::TerrestrialPlanet => 700.0,
                BodyType::SuperEarth | BodyType::Protoplanet => 600.0,
                BodyType::GasGiant | BodyType::IceGiant => 400.0,
                _ => 200.0,
            };
            if crate::utils::math::contains_any_ignore_ascii_case(&body.name, &["moon", "luna"]) {
                score += 300.0;
            } else if crate::utils::math::contains_ignore_ascii_case(&body.name, "mars") {
                score += 250.0;
            } else if crate::utils::math::contains_ignore_ascii_case(&body.name, "venus") {
                score += 200.0;
            } else if crate::utils::math::contains_ignore_ascii_case(&body.name, "jupiter") {
                score += 150.0;
            }
            // Favor closer destinations if scores tie
            score -= dist * 2.0;

            if score > best_target_score {
                best_target_score = score;
                let is_gas_or_star =
                    matches!(body.body_type, BodyType::GasGiant | BodyType::IceGiant)
                        || crate::utils::math::contains_any_ignore_ascii_case(
                            &body.name,
                            &["jupiter", "saturn", "uranus", "neptune"],
                        );
                chosen_target = Some((ent, body.name.clone(), pos.0, vel.0, rad, is_gas_or_star));
            }
        }

        if let Some(target_info) = chosen_target {
            target_info
        } else {
            // Fallback if no other celestial bodies exist: orbital survey of origin world
            (
                origin_entity,
                origin_name.to_string(),
                origin_pos,
                origin_vel,
                origin_rad,
                false,
            )
        }
    } else {
        // User explicitly selected a target world (e.g. Mars, Jupiter, Asteroid)
        let Ok((t_pos, t_vel, t_rad, t_body)) = targets.get(req_target) else {
            return (
                origin_entity,
                origin_name.to_string(),
                origin_pos,
                origin_vel,
                origin_rad,
                false,
            );
        };
        let is_gas_or_star = matches!(t_body.body_type, BodyType::GasGiant | BodyType::IceGiant)
            || t_body.body_type.is_star_or_remnant()
            || crate::utils::math::contains_any_ignore_ascii_case(
                &t_body.name,
                &["jupiter", "saturn", "uranus", "neptune"],
            );
        (
            req_target,
            t_body.name.clone(),
            t_pos.0,
            t_vel.0,
            t_rad.map_or(0.005, |r| r.0),
            is_gas_or_star,
        )
    }
}
