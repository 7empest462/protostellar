use super::*;

/// Resource in the Main world that receives compact GPU readback data.
#[derive(Resource)]
pub struct GpuReadbackReceiver {
    pub rx: flume::Receiver<Vec<u8>>,
    pub recycle_tx: flume::Sender<Vec<u8>>,
}

fn adjust_particle_count(
    target_count: usize,
    data: &mut crate::rendering::particle_swarm::ParticleSwarmData,
) {
    let min_count = if data.positions.len() >= 50_000 {
        50_000
    } else {
        1
    };
    let new_count = target_count
        .clamp(min_count, MAX_GPU_PARTICLES as usize)
        .min(data.positions.len());
    if new_count == 0 || new_count == data.count {
        return;
    }
    let old_count = data.count;
    data.count = new_count;
    if old_count > 0 && data.base_mass > 0.0 {
        data.base_mass *= (old_count as f32) / (new_count as f32);
    }
    if new_count < old_count {
        for i in new_count..old_count {
            if let Some(m) = data.masses.get_mut(i) {
                *m = 0.0;
            }
            if let Some(p) = data.positions.get_mut(i) {
                *p = [0.0, -5000.0, 0.0];
            }
            if let Some(v) = data.velocities.get_mut(i) {
                *v = [0.0, 0.0, 0.0];
            }
            if let Some(c) = data.colors.get_mut(i) {
                *c = [0.0, 0.0, 0.0, 0.0];
            }
            let v_idx = i * 4;
            for k in 0..4 {
                if let Some(mp) = data.mesh_positions.get_mut(v_idx + k) {
                    *mp = [0.0, -5000.0, 0.0];
                }
                if let Some(mc) = data.mesh_colors.get_mut(v_idx + k) {
                    *mc = [0.0, 0.0, 0.0, 0.0];
                }
            }
        }
    } else if new_count > old_count {
        for i in old_count..new_count {
            if let Some(m) = data.masses.get_mut(i) {
                *m = data.base_mass.max(1e-12);
            }
        }
    }
    data.is_dirty = true;
}

/// Main-world system receiving compact 144-byte GPU accretion & active-count readbacks.
/// Replaces the legacy 24 MB/frame full-particle copy while preserving exact planetary mass
/// accretion and live active-particle telemetry for GPU Vertex Pulling.
pub fn receive_gpu_readback(
    receiver: Option<Res<GpuReadbackReceiver>>,
    mut swarm: Option<ResMut<crate::rendering::particle_swarm::ParticleSwarmData>>,
    mut config: Option<ResMut<SimulationConfig>>,
    reload_gen: Option<Res<crate::simulation::scenarios::ScenarioReloadGeneration>>,
    mut last_gen: Local<u64>,
) {
    let Some(receiver) = receiver else {
        return;
    };
    let current_gen = reload_gen.as_deref().map_or(0, |g| g.0);
    if current_gen != *last_gen {
        *last_gen = current_gen;
        while let Ok(bytes) = receiver.rx.try_recv() {
            let _ = receiver.recycle_tx.try_send(bytes);
        }
        return;
    }
    let Some(ref mut data) = swarm else {
        return;
    };

    let packet_size = std::mem::size_of::<GpuCompactReadback>();
    let mut received_any = false;
    let mut latest_active = 0u32;
    let mut total_accreted = [0u32; 32];

    while let Ok(bytes) = receiver.rx.try_recv() {
        if bytes.len() == packet_size {
            let packet: &GpuCompactReadback = bytemuck::from_bytes(&bytes);
            if packet.magic == GPU_COMPACT_READBACK_MAGIC
                && packet.generation_lo == (current_gen as u32)
            {
                let is_galaxy_swarm = data.base_mass >= 0.5;
                let is_galaxy_pkt = packet.is_galaxy != 0;
                if is_galaxy_pkt == is_galaxy_swarm || data.base_mass <= 0.0 {
                    received_any = true;
                    latest_active = packet.active_particles;
                    for (dst, &src) in total_accreted.iter_mut().zip(&packet.accreted_per_body) {
                        *dst = dst.saturating_add(src);
                    }
                }
            }
        }
        let _ = receiver.recycle_tx.try_send(bytes);
    }

    if !received_any {
        return;
    }

    if let Some(ref mut cfg) = config {
        adjust_particle_count(cfg.target_particle_count, data);
        cfg.gpu_compute_active = true;
        cfg.active_particles = latest_active;
    }

    let base_mass = data.base_mass;
    if base_mass > 0.0 {
        for (body_idx, &count) in total_accreted.iter().enumerate() {
            if count > 0 {
                data.pending_gpu_accretions
                    .push((body_idx, count as f32 * base_mass));
            }
        }
    }
}
