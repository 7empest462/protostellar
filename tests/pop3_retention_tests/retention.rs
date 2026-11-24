#[test]
fn test_pop3_and_ostar_cpu_retention_slow_vs_fast_time_warp() {
    let warps = [5.0, 10.0, 1_000.0, 10_000.0, 100_000.0];
    let cases = [
        (
            120.0,
            BodyType::Hypergiant,
            "Pop-III Hypergiant",
            DVec3::new(18.0, 0.0, 5.0),
            15.0,
        ),
        (
            12.0,
            BodyType::BlueGiant,
            "Massive O-Star",
            DVec3::new(8.0, 0.0, 2.5),
            20.0,
        ),
    ];

    for (mass, btype, name, vel, target_years) in cases {
        let mut baseline_median = None;
        for &warp in &warps {
            let (retained, left_behind, med_dist, star_r) =
                run_cpu_retention_case(mass, btype, name, vel, warp, target_years);
            println!(
                "[CPU][{name} {mass}M_sun][{warp}x] star_r={star_r:.1} AU retained={retained}/128 left_behind={left_behind} median_d={med_dist:.2} AU"
            );
            assert!(
                star_r > 150.0,
                "{name} at {warp}x must escape beyond 150 AU (got {star_r:.2})"
            );
            assert!(
                retained >= 109, // >= 85% of 128
                "{name} at {warp}x retained only {retained}/128 particles (< 85%); left_behind={left_behind}"
            );
            assert_eq!(
                left_behind, 0,
                "{name} at {warp}x left {left_behind} particles behind near origin"
            );
            match baseline_median {
                None => baseline_median = Some(med_dist),
                Some(base) => assert!(
                    (med_dist - base).abs() <= 3.0,
                    "{name} at {warp}x median distance {med_dist:.2} AU diverged > 3.0 AU from slow baseline {base:.2} AU"
                ),
            }
        }
    }
}

#[test]
fn test_pop3_and_ostar_gpu_compute_retention_slow_vs_fast_time_warp() {
    let Some((device, queue, desc)) = create_headless_wgpu_device() else {
        eprintln!("[pop3_retention_tests] SKIP GPU retention test: no wgpu adapter available");
        return;
    };
    println!("[pop3_retention_tests] Headless wgpu adapter: {desc}");

    let warps = [5.0, 10.0, 1_000.0, 10_000.0, 100_000.0];
    let cases = [
        (
            120.0,
            BodyType::Hypergiant,
            "Pop-III Hypergiant",
            DVec3::new(18.0, 0.0, 5.0),
            15.0,
        ),
        (
            12.0,
            BodyType::BlueGiant,
            "Massive O-Star",
            DVec3::new(8.0, 0.0, 2.5),
            20.0,
        ),
    ];

    for (mass, btype, name, vel, target_years) in cases {
        let mut baseline_median = None;
        for &warp in &warps {
            let (retained, left_behind, med_dist, star_r) =
                run_gpu_retention_case(&device, &queue, mass, btype, name, vel, warp, target_years);
            println!(
                "[GPU][{name} {mass}M_sun][{warp}x] star_r={star_r:.1} AU retained={retained}/128 left_behind={left_behind} median_d={med_dist:.2} AU"
            );
            assert!(
                star_r > 150.0,
                "GPU {name} at {warp}x must escape beyond 150 AU (got {star_r:.2})"
            );
            assert!(
                retained >= 109,
                "GPU {name} at {warp}x retained only {retained}/128 particles (< 85%); left_behind={left_behind}"
            );
            assert_eq!(
                left_behind, 0,
                "GPU {name} at {warp}x left {left_behind} particles behind near origin"
            );
            match baseline_median {
                None => baseline_median = Some(med_dist),
                Some(base) => assert!(
                    (med_dist - base).abs() <= 3.0,
                    "GPU {name} at {warp}x median distance {med_dist:.2} AU diverged > 3.0 AU from slow baseline {base:.2} AU"
                ),
            }
        }
    }
}

#[test]
fn test_gpu_extracted_dt_tracks_sim_time_without_logarithmic_throttle() {
    let (mut main_world_inner, _intruder) = build_solar_with_intruder_world(
        120.0,
        BodyType::Hypergiant,
        "Pop-III",
        DVec3::new(12.0, 0.0, 4.0),
        10.0,
        1,
    );
    let mut physics_schedule = Schedule::new(Update);
    physics_schedule.add_systems(step_physics_simulation);

    let mut extract_schedule = Schedule::new(ExtractSchedule);
    extract_schedule.add_systems(extract_gpu_sim_data);

    let mut render_world = World::new();
    render_world.insert_resource(MainWorld::default());

    for &warp in &[5.0, 10.0, 1_000.0, 10_000.0, 100_000.0] {
        main_world_inner.resource_mut::<TimeWarp>().is_paused = false;
        main_world_inner.resource_mut::<TimeWarp>().multiplier = warp;
        physics_schedule.run(&mut main_world_inner);
        let expected_dt = main_world_inner.resource::<SimTime>().current_dt_yr as f32;

        {
            let mut mw = render_world.resource_mut::<MainWorld>();
            std::mem::swap(&mut **mw, &mut main_world_inner);
        }
        extract_schedule.run(&mut render_world);
        {
            let mut mw = render_world.resource_mut::<MainWorld>();
            std::mem::swap(&mut **mw, &mut main_world_inner);
        }

        let extracted = render_world.resource::<GpuSimExtractedParams>();
        assert!(
            (extracted.dt - expected_dt).abs() < 1e-6,
            "At {warp}x extracted.dt ({}) must match sim_time.current_dt_yr ({expected_dt})",
            extracted.dt
        );
        if warp >= 1_000.0 {
            assert!(
                extracted.dt > 0.08,
                "At {warp}x extracted.dt ({}) must NOT be capped by legacy 0.08 visual_flow_dt",
                extracted.dt
            );
        }
    }

    // Paused check
    main_world_inner.resource_mut::<TimeWarp>().is_paused = true;
    main_world_inner.resource_mut::<TimeWarp>().step_once = false;
    physics_schedule.run(&mut main_world_inner);
    {
        let mut mw = render_world.resource_mut::<MainWorld>();
        std::mem::swap(&mut **mw, &mut main_world_inner);
    }
    extract_schedule.run(&mut render_world);
    {
        let mut mw = render_world.resource_mut::<MainWorld>();
        std::mem::swap(&mut **mw, &mut main_world_inner);
    }
    let extracted_paused = render_world.resource::<GpuSimExtractedParams>();
    assert!(extracted_paused.is_paused);
    assert_eq!(extracted_paused.dt, 0.0);
}
