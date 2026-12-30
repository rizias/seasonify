use super::*;

fn test_walking_owl(hop_speed: f32) -> MovingPercher {
    MovingPercher {
        motion: PerchMotion {
            window_id: WindowInstanceId {
                token: 1,
                generation: 1,
            },
            offset_x: 100.0,
            stroll_target_x: Some(400.0),
            flight: None,
            state: PerchActivity::Walking,
            anim_phase: 0.0,
            idle_timer: 1.0,
            delivery: None,
        },
        world_pos: WorldPointPx { x: 100.0, y: 200.0 },
        velocity: [0.0, 0.0],
        facing_right: true,
        wind_factor: 0.3,
        hop_speed,
        flight_speed: 142.0,
        ground_gait: PercherGroundGait::Walk,
        flight_style: PercherFlightStyle::FlapGlide,
        locked_in_place: false,
        can_deliver: false,
        sleep_at_night: false,
    }
}

#[test]
fn walking_owls_step_calmly_and_keep_dpi_invariant_stride_cadence() {
    let perch = PerchSpan {
        monitor: MonitorInstanceId(1),
        window_id: WindowInstanceId {
            token: 1,
            generation: 1,
        },
        win_left: 0.0,
        span_start: 0.0,
        span_end: 800.0,
        y: 200.0,
    };
    for host_dpi in [1.0f32, 1.5f32] {
        let mut owl = test_walking_owl(92.0);
        let mut curr_x = 100.0;
        let base_hop = owl.hop_speed;
        for _ in 0..60 {
            let moved = advance_hop(
                &mut owl,
                PerchActivity::Walking,
                &HopCadence {
                    tol: 3.0 * host_dpi,
                    phase_rate: 18.0,
                    hop_speed: base_hop * 1.2 * host_dpi * 1.15,
                    host_dpi,
                },
                perch,
                &mut curr_x,
                600.0,
                1.0 / 60.0,
            );
            assert!(moved);
        }
        let dip_per_sec = (curr_x - 100.0) / host_dpi;
        let cycles_per_sec = owl.anim_phase / std::f32::consts::TAU;
        assert!(
            dip_per_sec <= 28.5,
            "owl walked too fast at dpi {host_dpi}: {dip_per_sec} DIP/s"
        );
        assert!(
            cycles_per_sec <= 0.90,
            "owl foot cadence too fast at dpi {host_dpi}: {cycles_per_sec} cycles/s"
        );
    }
}

fn test_mon_1080p() -> MonitorState {
    MonitorState {
        id: MonitorInstanceId(1),
        display_key: crate::DisplayKey("TEST-M1".into()),
        friendly_name: "Primary".into(),
        bounds: crate::DesktopRectPx::new(0, 0, 1920, 1080),
        work_area: crate::DesktopRectPx::new(0, 0, 1920, 1040),
        taskbar_rect: Some(crate::DesktopRectPx::new(0, 1040, 1920, 1080)),
        dpi: crate::Dpi { x: 96, y: 96 },
    }
}

fn test_perch_span() -> PerchSpan {
    PerchSpan {
        monitor: MonitorInstanceId(1),
        window_id: WindowInstanceId {
            token: 1,
            generation: 1,
        },
        win_left: 0.0,
        span_start: 100.0,
        span_end: 900.0,
        y: 200.0,
    }
}

fn test_hopping_bird(window_id: WindowInstanceId) -> MovingPercher {
    MovingPercher {
        motion: PerchMotion {
            window_id,
            offset_x: 500.0,
            stroll_target_x: None,
            flight: None,
            state: PerchActivity::Perched,
            anim_phase: 0.0,
            idle_timer: 1.0,
            delivery: None,
        },
        world_pos: WorldPointPx { x: 500.0, y: 200.0 },
        velocity: [0.0, 0.0],
        facing_right: true,
        wind_factor: 0.4,
        hop_speed: 90.0,
        flight_speed: 220.0,
        ground_gait: PercherGroundGait::Hop,
        flight_style: PercherFlightStyle::Direct,
        locked_in_place: false,
        can_deliver: false,
        sleep_at_night: true,
    }
}

#[test]
fn small_bird_pecks_cursor_in_place_without_backing_away() {
    let mon = test_mon_1080p();
    let mons = [&mon];
    let topology = crate::world::systems::TopologyState::default();
    let reg = ContentRegistry::with_built_ins();
    let scene = crate::PresetDefinition::snow_only().spec;
    let counts = std::collections::BTreeMap::new();
    let arena = GenArena::with_capacity(4);
    let perch = test_perch_span();
    let perches = [perch];
    for cursor_x in [492, 500, 508] {
        let ctx = PerchContext {
            monitors: &mons,
            windows: &[],
            ledges: &[],
            topology: &topology,
            cursor: Some(CursorSample {
                pos: crate::DesktopPointPx {
                    x: cursor_x,
                    y: 200,
                },
                observed_ms: 10,
            }),
            registry: &reg,
            roster: &[],
            count: 1,
            counts: &counts,
            scene: &scene,
            night: false,
            solar_phase_changed: false,
            blizzard_wind_vx: 0.0,
            dt: 1.0 / 60.0,
        };
        let mut step = PerchStep {
            ctx: &ctx,
            perches: &perches,
            default_perch: perch,
            nearest_cursor: Some(0),
            needed_delivery: None,
            assigned_delivery: false,
            arena: &arena,
            flock: &[],
            delivered_slot: None,
            dig_puff: None,
        };
        let mut bird = test_hopping_bird(perch.window_id);
        for _ in 0..30 {
            let curr_x = bird.world_pos.x;
            assert!(follow_cursor(&mut bird, 0, perch, curr_x, &mut step));
        }
        assert_eq!(bird.state, PerchActivity::Pecking);
        assert!(
            (bird.world_pos.x - 500.0).abs() <= 1.0,
            "bird backed away with cursor_x={cursor_x}: pos_x={}",
            bird.world_pos.x
        );
    }
}

#[test]
fn owl_short_flight_faces_direction_of_travel() {
    let mon = test_mon_1080p();
    let mons = [&mon];
    let topology = crate::world::systems::TopologyState::default();
    let reg = ContentRegistry::with_built_ins();
    let scene = crate::PresetDefinition::snow_only().spec;
    let counts = std::collections::BTreeMap::new();
    let arena = GenArena::with_capacity(4);
    let perch = PerchSpan {
        monitor: MonitorInstanceId(1),
        window_id: WindowInstanceId {
            token: 1,
            generation: 1,
        },
        win_left: 0.0,
        span_start: 100.0,
        span_end: 900.0,
        y: 200.0,
    };
    let perches = [perch];
    let ctx = PerchContext {
        monitors: &mons,
        windows: &[],
        ledges: &[],
        topology: &topology,
        cursor: None,
        registry: &reg,
        roster: &[],
        count: 1,
        counts: &counts,
        scene: &scene,
        night: false,
        solar_phase_changed: false,
        blizzard_wind_vx: 0.0,
        dt: 1.0 / 60.0,
    };
    let mut step = PerchStep {
        ctx: &ctx,
        perches: &perches,
        default_perch: perch,
        nearest_cursor: None,
        needed_delivery: None,
        assigned_delivery: false,
        arena: &arena,
        flock: &[],
        delivered_slot: None,
        dig_puff: None,
    };
    let mut owl = test_walking_owl(92.0);
    owl.world_pos = WorldPointPx { x: 500.0, y: 200.0 };
    owl.facing_right = true;
    owl.offset_x = 472.0;
    let start = owl.world_pos;
    let target = WorldPointPx { x: 472.0, y: 200.0 };
    owl.flight = Some(owl.takeoff_arc(start, target, 28.0, 0.8));
    assert!(
        !owl.facing_right,
        "owl must turn left immediately when taking off toward x=472 from x=500"
    );
    for tick in 0..120 {
        if owl.flight.is_none() {
            break;
        }
        assert!(advance_flight(&mut owl, 0, 1.0, &mut step));
        if owl.flight.is_some() {
            assert!(
                !owl.facing_right,
                "owl faced backward on short flight tick {tick}: pos_x={}",
                owl.world_pos.x
            );
        }
    }
}
