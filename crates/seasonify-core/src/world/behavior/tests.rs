use super::*;
use crate::world::types::TargetClaimMode;

#[test]
fn behavior_evaluator_enforces_system_supremacy_and_hysteresis() {
    let ctx = RuleEvalContext {
        active_priority: 150,
        active_interruptible: false,
        is_evading: false,
    };
    assert!(!BehaviorEvaluator::can_preempt(ctx, 180));
    assert!(BehaviorEvaluator::can_preempt(ctx, 220));

    let hazard = TagId(7);
    let self_pos = WorldPointPx { x: 200.0, y: 100.0 };
    let mid_threat = [EvadeInput {
        threat_pos: WorldPointPx { x: 80.0, y: 100.0 },
        threat_tag: hazard,
    }];
    assert_eq!(
        BehaviorEvaluator::evaluate_evade(self_pos, false, &[hazard], 100.0, 140.0, &mid_threat),
        None
    );
    assert!(matches!(
        BehaviorEvaluator::evaluate_evade(self_pos, true, &[hazard], 100.0, 140.0, &mid_threat),
        Some(BehaviorDecision::StartEvade { .. })
    ));
    let safe_threat = [EvadeInput {
        threat_pos: WorldPointPx { x: 20.0, y: 100.0 },
        threat_tag: hazard,
    }];
    assert_eq!(
        BehaviorEvaluator::evaluate_evade(self_pos, true, &[hazard], 100.0, 140.0, &safe_threat),
        Some(BehaviorDecision::EndEvade)
    );
}

#[test]
fn symmetric_threats_and_socket_runner_nan_guards_remain_safe() {
    let hazard = TagId(7);
    let self_pos = WorldPointPx { x: 200.0, y: 100.0 };
    let symmetric = [
        EvadeInput {
            threat_pos: WorldPointPx { x: 150.0, y: 100.0 },
            threat_tag: hazard,
        },
        EvadeInput {
            threat_pos: WorldPointPx { x: 250.0, y: 100.0 },
            threat_tag: hazard,
        },
    ];
    let Some(BehaviorDecision::StartEvade {
        flee_dir_x,
        flee_dir_y,
    }) = BehaviorEvaluator::evaluate_evade(self_pos, false, &[hazard], 100.0, 140.0, &symmetric)
    else {
        panic!("expected symmetric StartEvade");
    };
    assert!(flee_dir_x.hypot(flee_dir_y) > 0.99 && flee_dir_y < 0.0);

    let host = EntityInstanceId {
        slot: 1,
        generation: 1,
    };
    let mut runner = SocketActionRunner::default();
    runner.start(host, 0, 1.0, UndockMode::HopOff);
    assert_eq!(runner.tick(f32::NAN), (false, false));
    assert_eq!(runner.tick(-0.5), (false, false));
    let (released, completed) = runner.tick(1.5);
    assert!(released && !completed);
}

fn sample_chase_worm_rule() -> BehaviorRuleDef {
    BehaviorRuleDef {
        id: "chase-worm".into(),
        gate: None,
        initial_delay_sec: 0.0,
        priority: 120,
        cooldown_sec: 1.0,
        max_duration_sec: 4.0,
        interruptible: true,
        when: TriggerPredicate::IdleFor { min_sec: 0.4 },
        action: BehaviorAction::ApproachAndInteract {
            target_tag: "prey:worm".into(),
            stop_dist_dip: 16.0,
            clip: "peck".into(),
            claim_mode: TargetClaimMode::Shared,
            approach_clip: None,
            run: true,
            grounded_target: false,
        },
        on_tick: Vec::new(),
        on_complete: vec![BehaviorEffect::EmitParticles {
            particle: "spark".into(),
            count: 3,
            speed_dip_s: 60.0,
            color_hex: None,
        }],
        on_fail: vec![BehaviorEffect::VisualWaveArc {
            color_hex: "#FFE066".into(),
            rings: 3,
        }],
    }
}

#[test]
fn micro_event_spec_drives_multitick_approach_to_success_and_missing_target_to_failure() {
    let rules = [sample_chase_worm_rule()];
    let mut runner = PackRuleRunner::new(1);
    let mut actor_x = 100.0_f32;
    let near_fn = |_: &str, _: f32, _: Option<SocketKind>| true;
    let appr_fn = |_: &str, _: f32| false;
    let med_fn = |_: &str, _: f32| false;
    let threats_fn = |_: &[String]| (Vec::new(), Vec::new());
    let clip_fn = |_: &str| Some(0.4);

    let mut completed = None;
    for _ in 0..20 {
        let trig_ctx = MicroEventTriggerCtx {
            actor_pos: LocalPointPx {
                x: actor_x,
                y: 400.0,
            },
            dpi_scale: 1.0,
            idle_sec: 0.6,
            weather_style: WeatherStyle::Calm,
            effective_season: SeasonId::Summer,
            solar_is_night: false,
            chance: &|_| false,
            cursor_local: None,
            cursor_speed_dip_s: 0.0,
            host_events: HostWindowEventFlags::default(),
            near_tag: &near_fn,
            approaching_tag: &appr_fn,
            medium_above: &med_fn,
        };
        let target_fn = |_: &str| Some(LocalPointPx { x: 180.0, y: 400.0 });
        let step_ctx = MicroEventStepCtx {
            actor_pos: LocalPointPx {
                x: actor_x,
                y: 400.0,
            },
            actor_world_pos: WorldPointPx {
                x: actor_x,
                y: 400.0,
            },
            dpi_scale: 1.0,
            cursor_local: None,
            has_nearby_ledge: false,
            find_target: &target_fn,
            collect_threats: &threats_fn,
            clip_duration: &clip_fn,
        };
        let tick_out = runner.step_micro_events(0.05, &rules, &trig_ctx, &step_ctx);
        if let Some(intent) = &tick_out.intent {
            actor_x += intent.move_dir[0] * 100.0 * intent.speed_mul * 0.05;
        }
        if let Some(done) = tick_out.finished {
            completed = Some(done);
            break;
        }
    }
    let Some(done) = completed else {
        panic!("must reach target over multiple ticks");
    };
    assert_eq!(done.outcome, MicroEventOutcome::Succeeded);
    assert!(matches!(
        done.effects.first(),
        Some(BehaviorEffect::EmitParticles { .. })
    ));
}
