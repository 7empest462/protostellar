//! Opaque-box requirement-driven E2E audit suite for `protostellar` (Tiers 1–4, 52 tests).
//!
//! Covers:
//! - Area A: Pop-III / O-Star high time-warp particle retention & GPU/CPU swarm sync (F1–F6, R1)
//! - Area B: Core N-body, GMC far-field (`>= 600`), Wisdom-Holman, satellites, Oort, Alfvén,
//!   `> 2000 AU` orbit math & multi-star thermodynamics (F7–F12)
//! - Area C: Campaign reset, collisions/tunneling, LRD TDEs, non-origin star offsets,
//!   tidal classification, impact regimes, Pulsars, CSV escaping & save slots (F13–F17)
//! - Area D: Shader `NaN`/bloom safety (`naga`), terrain/vegetation guards, `nbody_galaxy` 32-body
//!   sort, `gmc_fluid` sink clamp, large-coordinate precision & UI presets/actions (F18–F21)

use std::f64::consts::{PI, TAU};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use bevy::asset::AssetId;
use bevy::ecs::system::SystemState;
use bevy::math::DVec3;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy_shader::{ShaderCache, ShaderCacheSource, ShaderDefVal};
use rustc_hash::FxHashMap;

use protostellar::game::phases::{
    GlobalTrophies, LateHeavyBombardmentState, PhaseManager, SystemPhase,
};
use protostellar::game::ui::interactions::builder::handle_builder_action;
use protostellar::game::ui::interactions::scenarios::handle_scenario_action;
use protostellar::game::ui::presets_panel::SCENARIOS;
use protostellar::game::ui::types::{
    NotificationToast, PlanetBuilderState, SelectedWorldQuery, UiButtonAction,
};
use protostellar::gpu::buffers::{
    GpuCompactReadback, GpuDiskNucleationUniforms, GpuNucleationReadback, GpuOrbitUniforms,
};
use protostellar::gpu::compute_node::GpuSimExtractedParams;
use protostellar::gpu::disk_nucleation::build_nucleation_uniforms;
use protostellar::gpu::gmc_far_field::{
    GMC_FAR_FIELD_MIN_BODIES, GMC_FAR_FIELD_NEAR_RADIUS_AU, GmcFarField,
};
use protostellar::gpu::gmc_fluid::build_gmc_sinks;
use protostellar::gpu::nbody_galaxy::{GpuGalaxyExtractedParams, extract_galaxy_sim_data};
use protostellar::gpu::particle_pipeline::compute_gpu_pull_base_radius;
use protostellar::rendering::camera::PanOrbitCamera;
use protostellar::rendering::effects::{
    KilonovaPool, SupernovaDebrisPool, update_impact_shockwaves, update_kilonova_effects,
    update_supernova_explosions, update_tidal_disruption_streams,
};
use protostellar::rendering::origin::{RenderOrigin, update_render_origin};
use protostellar::rendering::particle_swarm::promotions::check_clump_promotions;
use protostellar::rendering::particle_swarm::simulation::{
    ParticleIntegrationParams, integrate_particles_and_collect_accretions,
};
use protostellar::rendering::particle_swarm::{
    ParticleSwarmData, ParticleSwarmMaterial, update_particle_swarm,
};
use protostellar::rendering::surface_terrain::{
    generate_surface_terrain_mesh, generate_surface_water_mesh_at_offset,
};
use protostellar::rendering::surface_vegetation::generate_surface_vegetation_mesh;
use protostellar::simulation::SimulationPlugin;
use protostellar::simulation::accretion::collisions::handlers::handle_grazing_bounce;
use protostellar::simulation::accretion::collisions::process_accretion_and_collisions;
use protostellar::simulation::accretion::collisions::types::{AccretionQuery, CollisionContext};
use protostellar::simulation::accretion::events::{
    AccretionMergeEvent, CollisionBounceEvent, MoonFormationEvent, RocheDisruptionEvent,
    TidalDisruptionEvent,
};
use protostellar::simulation::accretion::gas::{
    direct_nebular_gas_accretion, update_black_hole_star_dynamics,
};
use protostellar::simulation::accretion::impact_regimes::estimate_visual_radius_au;
use protostellar::simulation::accretion::theia::{TheiaImpactState, update_theia_rendezvous};
use protostellar::simulation::campaign::{
    CampaignMissionId, CampaignState, StartCampaignMissionEvent, evaluate_campaign_objectives,
};
use protostellar::simulation::components::{
    BiosphereState, BlackHoleStarState, BodyType, CelestialBody, CentralStar, Composition,
    IgnitionState, Luminosity, Mass, PlanetaryClimate, PlanetaryEngulfmentEvent, Radius,
    SatelliteOf, SimAcceleration, SimPosition, SimVelocity, SpinState, StellarEvolutionPhase,
    StellarEvolutionState, SupernovaEvent, Temperature, VolatileInventory, VolcanicActivityType,
};
use protostellar::simulation::disk::cascade::update_late_heavy_bombardment_cascade;
use protostellar::simulation::disk::planetesimals::dissipate_gas_disk;
use protostellar::simulation::naming::update_auto_generated_names;
use protostellar::simulation::neutron_stars::{
    AlfvenBlastWave, C_LIGHT_AU_YR, NeutronStarPlugin, PulsarGlitchState,
};
use protostellar::simulation::oort::{
    OortCloudConfig, OortComet, OortPlugin, keplerian_elements_to_cartesian,
};
use protostellar::simulation::pebble_accretion::apply_pebble_accretion;
use protostellar::simulation::physics::{
    PhysicsBodyEntry, apply_pert_kick, step_physics_simulation,
};
use protostellar::simulation::probes::{ProbeType, SpaceProbe};
use protostellar::simulation::relativity::GravitationalWaveMergerEvent;
use protostellar::simulation::resources::{
    DiskParameters, EnergyMonitor, ImpactEjectaPool, ImpactShockwavePool, PlayerInteractionState,
    SimTime, SimulationConfig, TidalDisruptionPool, TimeWarp,
};
use protostellar::simulation::scenarios::{
    ActiveScenarioState, LoadScenarioEvent, ScenarioPreset, ScenarioReloadGeneration,
    spawn_kepler_16_system, spawn_pulsar_system_scenario, spawn_relativistic_binary_scenario,
    spawn_sagittarius_a_star_scenario, spawn_solar_nebula_mmsn,
};
use protostellar::simulation::serialization::io::{
    list_save_slot_entries_in_dir, save_system_to_file, suggest_next_slot_name_in_dir,
};
use protostellar::simulation::serialization::types::{CURRENT_SAVE_SCHEMA_VERSION, SystemSaveData};
use protostellar::simulation::telemetry::{
    PlanetaryTelemetrySample, SimulationTelemetryHistory, record_planetary_telemetry,
};
use protostellar::simulation::thermodynamics::{StarIgnitionEvent, update_thermodynamics};
use protostellar::simulation::tides::compute_volcanic_state;
use protostellar::utils::constants::{
    EARTH_MASS_SOLAR, EARTH_RADIUS_AU, G_ASTRO, JUPITER_MASS_SOLAR, SOLAR_RADIUS_AU, YEAR_SECONDS,
};
use protostellar::utils::math::{
    apsides_positions_dvec, generate_orbit_points, position_at_true_anomaly_dvec,
    position_at_true_anomaly_dvec_with_p, state_vectors_to_orbital_elements,
};

// ============================================================================
// Shared Headless Harnesses & Helpers
// ============================================================================

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(tag: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "protostellar_e2e_{tag}_{}_{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn create_headless_sim_app() -> App {
    let mut app = App::new();
    app.init_resource::<Time>();
    app.add_plugins(bevy::state::app::StatesPlugin);
    app.init_state::<SystemPhase>();
    app.init_resource::<PhaseManager>();
    app.init_resource::<GlobalTrophies>();
    app.init_resource::<LateHeavyBombardmentState>();
    app.add_plugins(SimulationPlugin);
    app
}

fn create_minimal_physics_app(multiplier: f64, preset: ScenarioPreset) -> App {
    let mut app = App::new();
    app.init_resource::<SimulationConfig>();
    app.init_resource::<DiskParameters>();
    app.insert_resource(TimeWarp {
        multiplier,
        is_paused: false,
        step_once: false,
        is_reversed: false,
    });
    app.init_resource::<SimTime>();
    app.init_resource::<EnergyMonitor>();
    app.init_resource::<PlayerInteractionState>();
    app.init_resource::<LateHeavyBombardmentState>();
    app.init_resource::<GmcFarField>();
    app.insert_resource(ActiveScenarioState {
        current_preset: preset,
        ..default()
    });
    app.add_systems(Update, step_physics_simulation);
    app
}

fn make_compact_swarm(count: usize) -> ParticleSwarmData {
    ParticleSwarmData {
        positions: vec![[0.0, -5000.0, 0.0]; count],
        velocities: vec![[0.0; 3]; count],
        masses: vec![0.0; count],
        compositions: vec![Composition::icy(); count],
        temperatures: vec![50.0; count],
        colors: vec![[0.5, 0.7, 1.0, 1.0]; count],
        mesh_positions: vec![[0.0; 3]; count * 4],
        mesh_colors: vec![[1.0; 4]; count * 4],
        bin_heads: vec![-1; 4096],
        bin_next: vec![-1; count],
        mesh_handle: Handle::default(),
        count,
        base_mass: 1e-10,
        is_dirty: false,
        pending_gpu_accretions: Vec::new(),
    }
}

fn seed_outer_disk_swarm(
    count: usize,
    star_mass: f64,
    r_min: f64,
    r_max: f64,
) -> ParticleSwarmData {
    let mut swarm = make_compact_swarm(count);
    for i in 0..count {
        let frac = (i as f64 + 0.5) / (count as f64);
        let r = r_min + frac * (r_max - r_min);
        let phi = (i as f64) * 2.399_963_229_728_653;
        let v_k = (G_ASTRO * star_mass / r).sqrt();
        swarm.positions[i] = [(r * phi.cos()) as f32, 0.0, (r * phi.sin()) as f32];
        swarm.velocities[i] = [(-v_k * phi.sin()) as f32, 0.0, (v_k * phi.cos()) as f32];
        swarm.masses[i] = 1e-10;
        swarm.temperatures[i] = (280.0 / r.sqrt()) as f32;
    }
    swarm
}

fn load_scenario_and_flush(app: &mut App, preset: ScenarioPreset) {
    app.world_mut()
        .resource_mut::<Messages<LoadScenarioEvent>>()
        .write(LoadScenarioEvent(preset));
    app.update();
}

fn build_pop3_solar_swarm_app(multiplier: f64, outer_particles: usize) -> (App, Entity) {
    let mut app = create_headless_sim_app();
    app.init_resource::<Assets<Mesh>>();
    app.init_resource::<Assets<ParticleSwarmMaterial>>();
    app.init_resource::<RenderOrigin>();
    app.add_systems(Update, update_particle_swarm.after(step_physics_simulation));
    {
        let mut cfg = app.world_mut().resource_mut::<SimulationConfig>();
        cfg.enable_gpu_compute = false;
        cfg.gpu_compute_active = false;
        cfg.enable_accretion = false;
    }
    load_scenario_and_flush(&mut app, ScenarioPreset::SolarNebulaMmsn);
    app.world_mut()
        .insert_resource(seed_outer_disk_swarm(outer_particles, 1.0, 34.0, 44.0));

    // Spawn an escaping 120 M_sun Pop-III hypergiant grazing the Solar outer disk.
    let pop3_pos = DVec3::new(38.0, 0.0, 0.0);
    let pop3_vel = DVec3::new(14.0, 0.0, 14.0);
    let pop3 = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Escaping Pop-III Star".to_string(),
                body_type: BodyType::PopulationIIIStar,
            },
            Mass(120.0),
            SimPosition(pop3_pos),
            SimVelocity(pop3_vel),
            SimAcceleration::default(),
            Radius(0.05),
            Temperature(55_000.0),
            Luminosity(1_000_000.0),
            Composition::pure_hydrogen(),
            IgnitionState {
                core_temperature: 1e8,
                fusion_fraction: 1.0,
                is_ignited: true,
                shockwave_radius: 0.0,
            },
        ))
        .id();

    let mut tw = app.world_mut().resource_mut::<TimeWarp>();
    tw.multiplier = multiplier;
    tw.is_paused = false;

    (app, pop3)
}

fn count_particles_near_entity(app: &App, target: Entity, radius_au: f64) -> (usize, DVec3) {
    let star_pos = app
        .world()
        .get::<SimPosition>(target)
        .map_or(DVec3::ZERO, |p| p.0);
    let swarm = app.world().resource::<ParticleSwarmData>();
    let r_sq = radius_au * radius_au;
    let mut near = 0usize;
    for i in 0..swarm.count {
        if swarm.masses[i] <= 0.0 {
            continue;
        }
        let p = DVec3::new(
            f64::from(swarm.positions[i][0]),
            f64::from(swarm.positions[i][1]),
            f64::from(swarm.positions[i][2]),
        );
        if p.distance_squared(star_pos) <= r_sq {
            near += 1;
        }
    }
    (near, star_pos)
}

fn bevy_embedded_shaders() -> &'static Vec<(AssetId<Shader>, Shader)> {
    static EMBEDDED: OnceLock<Vec<(AssetId<Shader>, Shader)>> = OnceLock::new();
    EMBEDDED.get_or_init(|| {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .build()
                .disable::<bevy::log::LogPlugin>()
                .disable::<bevy::winit::WinitPlugin>()
                .set(bevy::window::WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    ..default()
                })
                .set(bevy::render::RenderPlugin {
                    render_creation: bevy::render::settings::RenderCreation::Automatic(Box::new(
                        bevy::render::settings::WgpuSettings {
                            backends: None,
                            ..default()
                        },
                    )),
                    ..default()
                }),
        );
        app.add_plugins(bevy::ui_render::UiMaterialPlugin::<
            protostellar::game::ui::sci_fi_theme::SciFiPanelMaterial,
        >::default());
        app.add_plugins(protostellar::rendering::shaders::ProtostellarShadersPlugin);
        app.finish();
        app.cleanup();

        let mut prev_count = 0;
        let mut stable_ticks = 0;
        for _ in 0..200 {
            app.update();
            let count = app.world().resource::<Assets<Shader>>().len();
            if count > 0 && count == prev_count {
                stable_ticks += 1;
                if stable_ticks >= 8 {
                    break;
                }
            } else {
                prev_count = count;
                stable_ticks = 0;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        let shaders = app.world().resource::<Assets<Shader>>();
        assert!(
            shaders.len() >= 50,
            "Expected Bevy embedded WESL shader libraries to load (loaded {})",
            shaders.len()
        );
        shaders
            .iter()
            .map(|(id, shader)| (id, shader.clone()))
            .collect()
    })
}

fn compile_and_validate_wesl_source(
    source: String,
    virtual_path: &str,
    extra_defs: &[ShaderDefVal],
) -> String {
    let mut cache: ShaderCache<String, ()> = ShaderCache::new((), |(), src, _| match src {
        ShaderCacheSource::Wgsl(wgsl) => Ok(wgsl),
        ShaderCacheSource::SpirV(_) => panic!("Expected WGSL output from WESL compilation"),
    });
    for (id, shader) in bevy_embedded_shaders() {
        cache.set_shader(*id, shader.clone());
    }
    let root_id = AssetId::Uuid {
        uuid: bevy::asset::uuid::Uuid::from_u128(0xE2E0_A0D1_CAFE_0001),
    };
    cache.set_shader(root_id, Shader::from_wesl(source, virtual_path));

    let mut defs = vec![
        ShaderDefVal::UInt("MATERIAL_BIND_GROUP".into(), 3),
        ShaderDefVal::UInt("AVAILABLE_STORAGE_BUFFER_BINDINGS".into(), 8),
        ShaderDefVal::Bool("VERTEX_POSITIONS".into(), true),
        ShaderDefVal::Bool("VERTEX_UVS".into(), true),
        ShaderDefVal::Bool("VERTEX_UVS_A".into(), true),
        ShaderDefVal::Bool("VERTEX_NORMALS".into(), true),
        ShaderDefVal::Bool("VERTEX_TANGENTS".into(), true),
        ShaderDefVal::Bool("VERTEX_COLORS".into(), true),
        ShaderDefVal::Bool("VERTEX_OUTPUT_INSTANCE_INDEX".into(), true),
        ShaderDefVal::Bool("TONEMAPPING_IN_SHADER".into(), true),
        ShaderDefVal::Bool("DEBAND_DITHER".into(), true),
    ];
    defs.extend_from_slice(extra_defs);

    let compiled = cache
        .get(0, root_id, &defs)
        .unwrap_or_else(|err| panic!("WESL compilation failed for {virtual_path}:\n{err}"));
    validate_wgsl_str(&compiled, virtual_path);
    (*compiled).clone()
}

fn compile_and_validate_wesl_file(path: &Path) -> String {
    let source = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("Missing shader {}: {e}", path.display()));
    let rel = path
        .to_string_lossy()
        .strip_prefix("assets/")
        .unwrap_or("shader.wesl")
        .to_string();
    compile_and_validate_wesl_source(source, &rel, &[])
}

fn validate_wgsl_str(wgsl: &str, label: &str) {
    let module = wgpu::naga::front::wgsl::parse_str(wgsl)
        .unwrap_or_else(|err| panic!("{label} failed WGSL parse:\n{}", err.emit_to_string(wgsl)));
    let mut validator = wgpu::naga::valid::Validator::new(
        wgpu::naga::valid::ValidationFlags::all(),
        wgpu::naga::valid::Capabilities::all(),
    );
    validator
        .validate(&module)
        .unwrap_or_else(|err| panic!("{label} failed Naga validation: {err:?}"));
}

fn spawn_minimal_gmc_far_field_world(total_bodies: usize, multiplier: f64) -> (App, Entity) {
    let mut app = create_minimal_physics_app(multiplier, ScenarioPreset::MolecularCloudCluster);
    {
        let mut cfg = app.world_mut().resource_mut::<SimulationConfig>();
        cfg.enable_gas_drag = false;
        cfg.enable_accretion = false;
        cfg.enable_thermodynamics = false;
    }

    let star_mass = 5000.0;
    app.world_mut().spawn((
        CelestialBody {
            name: "GMC Central Pop-III".to_string(),
            body_type: BodyType::PopulationIIIStar,
        },
        CentralStar,
        Mass(star_mass),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        SimAcceleration::default(),
        Radius(0.05),
    ));

    let probe_pos = DVec3::new(100.0, 0.0, 0.0);
    let probe = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Far Probe".to_string(),
                body_type: BodyType::TerrestrialPlanet,
            },
            Mass(EARTH_MASS_SOLAR),
            SimPosition(probe_pos),
            SimVelocity(DVec3::ZERO),
            SimAcceleration::default(),
            Radius(EARTH_RADIUS_AU),
        ))
        .id();

    let filler_count = total_bodies.saturating_sub(2);
    let mut filler_positions = Vec::with_capacity(filler_count);
    for i in 0..filler_count {
        let angle = (i as f64) * TAU / (filler_count.max(1) as f64);
        let r = 450.0 + (i % 17) as f64 * 5.0;
        let pos = DVec3::new(r * angle.cos(), 0.0, r * angle.sin());
        filler_positions.push((pos, 1e-6));
        app.world_mut().spawn((
            CelestialBody {
                name: format!("Cluster Node {i}"),
                body_type: BodyType::Protoplanet,
            },
            Mass(1e-6),
            SimPosition(pos),
            SimVelocity(DVec3::ZERO),
            SimAcceleration::default(),
            Radius(1e-4),
        ));
    }

    // Populate GmcFarField matching the hybrid contract (`!is_central` sources >= 50 AU).
    if total_bodies >= GMC_FAR_FIELD_MIN_BODIES {
        let near_sq = GMC_FAR_FIELD_NEAR_RADIUS_AU * GMC_FAR_FIELD_NEAR_RADIUS_AU;
        let soft_sq = 0.008 * 0.008;
        let mut far_acc = DVec3::ZERO;
        for &(src_pos, src_mass) in &filler_positions {
            let d = src_pos - probe_pos;
            let dist_sq = d.length_squared();
            if dist_sq >= near_sq {
                let inv_r3 = 1.0 / (dist_sq + soft_sq).powf(1.5);
                far_acc += d * (G_ASTRO * src_mass * inv_r3);
            }
        }
        let mut map = FxHashMap::default();
        map.insert(probe, far_acc);
        app.world_mut().insert_resource(GmcFarField { acc: map });
    }

    (app, probe)
}

fn spawn_lrd_two_target_app(r_inside: f64, r_outside: f64) -> (App, Entity, Entity) {
    let mut app = App::new();
    app.init_resource::<TimeWarp>();
    app.insert_resource(SimTime {
        elapsed_years: 0.0,
        current_dt_yr: 0.01,
        step_count: 0,
        visual_time_secs: 0.0,
    });
    app.add_message::<TidalDisruptionEvent>();
    app.add_systems(Update, update_black_hole_star_dynamics);

    app.world_mut().spawn((
        CelestialBody {
            name: "Quasi-Star Core".to_string(),
            body_type: BodyType::QuasiStar,
        },
        CentralStar,
        Mass(450_000.0),
        SimPosition(DVec3::ZERO),
        SimVelocity(DVec3::ZERO),
        Radius(60.0),
        BlackHoleStarState {
            black_hole_mass_solar: 400_000.0,
            cocoon_mass_solar: 50_000.0,
            ..default()
        },
    ));

    let inside = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Inner Star".to_string(),
                body_type: BodyType::YellowDwarf,
            },
            Mass(1.0),
            SimPosition(DVec3::new(r_inside, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, 100.0)),
            Radius(SOLAR_RADIUS_AU),
        ))
        .id();

    let outside = app
        .world_mut()
        .spawn((
            CelestialBody {
                name: "Outer Star".to_string(),
                body_type: BodyType::YellowDwarf,
            },
            Mass(1.0),
            SimPosition(DVec3::new(r_outside, 0.0, 0.0)),
            SimVelocity(DVec3::new(0.0, 0.0, 100.0)),
            Radius(SOLAR_RADIUS_AU),
        ))
        .id();

    (app, inside, outside)
}

fn parse_rfc4180_csv(csv: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut current_row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = csv.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            current_row.push(std::mem::take(&mut field));
        } else if ch == '\n' {
            current_row.push(std::mem::take(&mut field));
            if current_row.len() == 1 && current_row[0].is_empty() {
                current_row.clear();
            } else {
                rows.push(std::mem::take(&mut current_row));
            }
        } else if ch != '\r' {
            field.push(ch);
        }
    }
    if !field.is_empty() || !current_row.is_empty() {
        current_row.push(field);
        rows.push(current_row);
    }
    rows
}

fn assert_mesh_vertices_finite(mesh: &Mesh, label: &str) {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("{label}: missing Float32x3 ATTRIBUTE_POSITION");
    };
    assert!(
        !positions.is_empty(),
        "{label}: positions must not be empty"
    );
    for (idx, p) in positions.iter().enumerate() {
        assert!(
            p[0].is_finite() && p[1].is_finite() && p[2].is_finite(),
            "{label}: non-finite position at {idx}: {p:?}"
        );
    }
    if let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    {
        for (idx, n) in normals.iter().enumerate() {
            assert!(
                n[0].is_finite() && n[1].is_finite() && n[2].is_finite(),
                "{label}: non-finite normal at {idx}: {n:?}"
            );
        }
    }
}

fn run_galaxy_extract_with_bodies(
    bodies: Vec<(&'static str, BodyType, DVec3, DVec3, f64, bool)>,
) -> GpuGalaxyExtractedParams {
    let mut main_world = World::new();
    main_world.insert_resource(SimulationConfig::default());
    main_world.insert_resource(DiskParameters::default());
    main_world.insert_resource(TimeWarp::default());
    main_world.insert_resource(ActiveScenarioState {
        current_preset: ScenarioPreset::GalacticCollision,
        ..default()
    });
    main_world.insert_resource(ScenarioReloadGeneration(1));
    main_world.insert_resource(SimTime {
        elapsed_years: 10.0,
        current_dt_yr: 0.05,
        step_count: 1,
        visual_time_secs: 0.1,
    });

    for (i, (name, body_type, pos, vel, mass, is_probe)) in bodies.into_iter().enumerate() {
        let mut cmd = main_world.spawn((
            CelestialBody {
                name: name.to_string(),
                body_type,
            },
            Mass(mass),
            SimPosition(pos),
            SimVelocity(vel),
        ));
        if is_probe {
            cmd.insert(SpaceProbe::new(ProbeType::Orbiter, i));
        }
    }

    let mut render_world = World::new();
    let mut mw = bevy::render::MainWorld::default();
    *mw = main_world;
    render_world.insert_resource(mw);
    let mut sched = Schedule::default();
    sched.add_systems(extract_galaxy_sim_data);
    sched.run(&mut render_world);

    render_world
        .get_resource::<GpuGalaxyExtractedParams>()
        .cloned()
        .expect("extract_galaxy_sim_data must insert GpuGalaxyExtractedParams")
}

// ============================================================================
// TIER 1 — Feature Coverage (20 Tests across Areas A–D)
// ============================================================================

include!("e2e_audit_suite/tier1_area_a.rs");

include!("e2e_audit_suite/tier1_area_b.rs");

include!("e2e_audit_suite/tier1_area_c.rs");

include!("e2e_audit_suite/tier1_area_d.rs");

include!("e2e_audit_suite/tier2_area_a.rs");

include!("e2e_audit_suite/tier2_area_b.rs");

include!("e2e_audit_suite/tier2_area_c.rs");

include!("e2e_audit_suite/tier2_area_d.rs");

include!("e2e_audit_suite/tier3.rs");

include!("e2e_audit_suite/tier4.rs");
