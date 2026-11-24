#[test]
fn test_gpu_nucleation_dense_cell_no_i32_atomic_overflow() {
    let Some((device, queue, desc)) = create_headless_wgpu_device() else {
        eprintln!("[pop3_retention_tests] SKIP F5 GPU nucleation test: no wgpu adapter");
        return;
    };
    println!("[pop3_retention_tests] F5 dense-cell nucleation test on {desc}");

    let n_dense = 24_000usize;
    let pipelines = create_nucleation_test_pipelines(&device);
    let mut buffers = create_dense_cell_nucleation_buffers(&device, &pipelines, n_dense);
    let found_promo = (0..256u32)
        .any(|seed| run_nucleation_seed(&device, &queue, &pipelines, &mut buffers, n_dense, seed));
    assert!(
        found_promo,
        "Dense 24,000-particle cell should trigger at least 1 promotion event within 256 seeds"
    );
}

struct NucleationTestPipelines {
    bind_group_layout: wgpu::BindGroupLayout,
    clear: wgpu::ComputePipeline,
    deposit: wgpu::ComputePipeline,
    evaluate: wgpu::ComputePipeline,
}

struct DenseCellNucleationBuffers {
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    cell_buffer: wgpu::Buffer,
    promo_buffer: wgpu::Buffer,
    cell_stage: wgpu::Buffer,
    promo_stage: wgpu::Buffer,
    cell_bytes: u64,
    uniforms: GpuDiskNucleationUniforms,
}

fn create_nucleation_test_pipelines(device: &wgpu::Device) -> NucleationTestPipelines {
    let shader_src = include_str!("../../assets/shaders/particle_nucleate.wgsl");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Particle Nucleate Overflow Test Module"),
        source: wgpu::ShaderSource::Wgsl(shader_src.into()),
    });

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Nucleate Test BGL"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Nucleate Test PL"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let mk_pipe = |entry: &str| {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: Some(&pl),
            module: &module,
            entry_point: Some(entry),
            compilation_options: default(),
            cache: None,
        })
    };
    let clear_pipe = mk_pipe("clear_cells");
    let deposit_pipe = mk_pipe("deposit_cells");
    let eval_pipe = mk_pipe("evaluate_nucleation");

    NucleationTestPipelines {
        bind_group_layout: bgl,
        clear: clear_pipe,
        deposit: deposit_pipe,
        evaluate: eval_pipe,
    }
}

fn create_dense_cell_nucleation_buffers(
    device: &wgpu::Device,
    pipelines: &NucleationTestPipelines,
    n_dense: usize,
) -> DenseCellNucleationBuffers {
    let base_mass = 1.0e-9_f32;
    let particles = vec![
        GpuParticle {
            pos_mass: [1.0, 0.60, 0.0, 32.0 * base_mass],
            vel_temp: [0.0, 20.0, std::f32::consts::TAU, 18000.0],
            composition: [0.7, 0.2, 0.1, 0.0],
        };
        n_dense
    ];
    let particle_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Dense Cell Particles"),
        contents: bytemuck::cast_slice(&particles),
        usage: wgpu::BufferUsages::STORAGE,
    });

    let cell_bytes =
        (NUCLEATION_NUM_CELLS * NUCLEATION_CELL_U32S * std::mem::size_of::<u32>()) as u64;
    let cell_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Nucleate Cells"),
        size: cell_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let promo_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Nucleate Promo Out"),
        size: std::mem::size_of::<GpuNucleationReadback>() as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });

    let nu = GpuDiskNucleationUniforms {
        star_mass: 1.0,
        inner_radius: 0.06,
        outer_radius: 45.0,
        snow_line_au: 2.7,
        base_mass,
        gas_scale: 1.0,
        elapsed_years: 30.0,
        v_ref_scale: 10.0,
        num_particles: n_dense as u32,
        enable_promotion: 1,
        max_promotions: 4,
        min_peak_particles: 4,
        frame_seed: 0,
        min_clump_mass_solar: 1e-12,
        coagulate_enabled: 0,
        ..default()
    };
    let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Nucleate Uniforms"),
        contents: bytemuck::bytes_of(&nu),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Nucleate BG"),
        layout: &pipelines.bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: particle_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: cell_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: promo_buf.as_entire_binding(),
            },
        ],
    });

    let cell_stage = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Cell Stage"),
        size: cell_bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let promo_stage = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Promo Stage"),
        size: std::mem::size_of::<GpuNucleationReadback>() as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    DenseCellNucleationBuffers {
        uniform: uniform_buf,
        bind_group: bg,
        cell_buffer: cell_buf,
        promo_buffer: promo_buf,
        cell_stage,
        promo_stage,
        cell_bytes,
        uniforms: nu,
    }
}

fn run_nucleation_seed(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipelines: &NucleationTestPipelines,
    buffers: &mut DenseCellNucleationBuffers,
    n_dense: usize,
    seed: u32,
) -> bool {
    buffers.uniforms.frame_seed = seed;
    queue.write_buffer(&buffers.uniform, 0, bytemuck::bytes_of(&buffers.uniforms));
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_bind_group(0, &buffers.bind_group, &[]);
        pass.set_pipeline(&pipelines.clear);
        pass.dispatch_workgroups((NUCLEATION_NUM_CELLS as u32).div_ceil(64), 1, 1);
        pass.set_pipeline(&pipelines.deposit);
        pass.dispatch_workgroups((n_dense as u32).div_ceil(64), 1, 1);
        pass.set_pipeline(&pipelines.evaluate);
        pass.dispatch_workgroups((NUCLEATION_NUM_CELLS as u32).div_ceil(64), 1, 1);
    }
    enc.copy_buffer_to_buffer(
        &buffers.cell_buffer,
        0,
        &buffers.cell_stage,
        0,
        buffers.cell_bytes,
    );
    enc.copy_buffer_to_buffer(
        &buffers.promo_buffer,
        0,
        &buffers.promo_stage,
        0,
        std::mem::size_of::<GpuNucleationReadback>() as u64,
    );
    queue.submit(Some(enc.finish()));
    buffers
        .cell_stage
        .slice(..)
        .map_async(wgpu::MapMode::Read, |_| {});
    buffers
        .promo_stage
        .slice(..)
        .map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());

    if seed == 0 {
        assert_dense_cell_accumulators_do_not_overflow(&buffers.cell_stage, n_dense);
    }

    let promo_mapped = buffers.promo_stage.slice(..).get_mapped_range().unwrap();
    let readback: &GpuNucleationReadback = bytemuck::from_bytes(&promo_mapped);
    let found_promo = readback.event_count >= 1;
    if found_promo {
        let ev_pos_y = readback.events[0].pos_mass[1];
        let ev_temp = readback.events[0].vel_temp[3];
        assert!(
            ev_pos_y.is_finite() && ev_pos_y > 0.0,
            "Promoted event pos.y must be positive and finite (not wrapped negative), got {ev_pos_y}"
        );
        assert!(
            ev_temp.is_finite() && ev_temp >= 3.0,
            "Promoted event temperature must be finite, got {ev_temp}"
        );
    }
    drop(promo_mapped);
    buffers.cell_stage.unmap();
    buffers.promo_stage.unmap();
    found_promo
}

fn assert_dense_cell_accumulators_do_not_overflow(cell_stage: &wgpu::Buffer, n_dense: usize) {
    let cell_mapped = cell_stage.slice(..).get_mapped_range().unwrap();
    let cell_words: &[u32] = bytemuck::cast_slice(&cell_mapped);
    let dense_cell = (0..NUCLEATION_NUM_CELLS)
        .find(|&cell| cell_words[cell * NUCLEATION_CELL_U32S] == n_dense as u32)
        .expect("All 24,000 dense particles must land in one cell");
    let py_fp = cell_words[dense_cell * NUCLEATION_CELL_U32S + 4].cast_signed() as i32;
    let vy_fp = cell_words[dense_cell * NUCLEATION_CELL_U32S + 7].cast_signed() as i32;
    let temp_fp = cell_words[dense_cell * NUCLEATION_CELL_U32S + 13].cast_signed() as i32;
    assert!(
        py_fp > 0,
        "py_fp overflowed signed i32! got {py_fp} for {n_dense} particles"
    );
    assert!(
        vy_fp > 0,
        "vy_fp overflowed signed i32! got {vy_fp} for {n_dense} particles"
    );
    assert!(
        temp_fp > 0,
        "temp_fp overflowed u32! got {temp_fp} for {n_dense} particles"
    );
}
#[test]
fn test_gpu_reseed_particles_deterministic() {
    let params = GpuSimExtractedParams {
        star_mass: 1.0,
        disk_mass: 0.00010,
        inner_radius: 0.20,
        outer_radius: 45.0,
        ref_temp_1au: 280.0,
        snow_line_au: 2.7,
        reload_generation: 9,
        ..default()
    };
    let (a, ma, ca) = build_gpu_disk_particles(50_000, 50_000, &params);
    let (b, mb, cb) = build_gpu_disk_particles(50_000, 50_000, &params);
    assert_eq!(ma, mb);
    assert_eq!(ca, cb);
    assert_eq!(
        bytemuck::cast_slice::<GpuParticle, u8>(&a),
        bytemuck::cast_slice::<GpuParticle, u8>(&b)
    );
}
