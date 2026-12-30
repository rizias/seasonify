use super::*;

fn step_thaw_and_check_drips(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> (bool, bool, Vec<MonitorFrame>) {
    let mut saw_raindrop = false;
    let mut saw_splash = false;
    let mut last = Vec::new();
    for t in 1..=260 {
        last = step_once(world, t, obs, prefs, scene);
        saw_raindrop |= last[0]
            .particles
            .iter()
            .any(|p| p.appearance.id == "builtin.water-drip");
        saw_splash |= last[0]
            .particles
            .iter()
            .any(|p| p.appearance.id == "builtin.splash");
    }
    (saw_raindrop, saw_splash, last)
}

#[test]
fn weather_style_thaw_drips_icicles_with_splashes_while_valid_snow_stays_and_toggle_disables_it() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.weather_style = WeatherStyle::Thaw;
    scene.intensity_pct = 0;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;

    let mut world = SimulationWorld::new(1212);
    let win1_id = WindowInstanceId {
        token: 1,
        generation: 1,
    };
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: win1_id },
        150.0,
        240.0,
        500.0,
        6.5,
    );

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(150, 240, 650, 520), true)],
        cursor: None,
    };

    let (saw_raindrop, saw_splash, mut last) =
        step_thaw_and_check_drips(&mut world, &obs, &prefs, &scene);
    assert!(
        saw_raindrop,
        "Thaw weather style MUST drip water drops from intact icicles"
    );
    assert!(
        saw_splash,
        "Thaw icicle water drops MUST splash on contact with lower ledges/taskbar"
    );
    let win_snow = last[0]
        .cover
        .iter()
        .filter(|d| d.medium_id == "builtin.snow")
        .filter(|d| d.surface == SurfaceKey::Window { id: win1_id })
        .flat_map(|d| d.heights.iter().copied())
        .fold(0.0_f32, f32::max);
    assert!(
        win_snow > 3.0,
        "valid snow must still remain on windows during warm Thaw (win_snow={win_snow})"
    );

    scene.layers.icicle_drips = false;
    for t in 261..=450 {
        last = step_once(&mut world, t, &obs, &prefs, &scene);
    }
    assert!(
        !last[0]
            .particles
            .iter()
            .any(|p| p.appearance.id == "builtin.water-drip"),
        "disabling icicle_drips must stop all thaw drips"
    );
}

#[test]
fn cloned_world_preserves_later_particle_emissions() {
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_monitor(1, "M1", 0)],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(100, 260, 900, 700), true)],
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.climate_mode = crate::config::ClimateMode::Fixed {
        season: SeasonId::Spring,
    };
    scene.precipitation = PrecipitationMode::Off;
    scene.intensity_pct = 0;
    scene.layers.flora_growth = true;
    scene.layers.storm_cloud = false;
    let mut original = SimulationWorld::new(19);
    step_once(&mut original, 1, &obs, &prefs, &scene);
    let mut cloned = original.clone();
    let mut saw_emitter = false;
    for tick in 2..=160 {
        let expected = step_once(&mut original, tick, &obs, &prefs, &scene);
        let actual = step_once(&mut cloned, tick, &obs, &prefs, &scene);
        assert_eq!(expected[0].particles, actual[0].particles);
        saw_emitter |= actual[0]
            .particles
            .iter()
            .any(|p| p.appearance.id == "builtin.sakura-petal");
    }
    assert!(saw_emitter);
}

pub(super) fn step_once(
    world: &mut SimulationWorld,
    tick_index: u64,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> Vec<MonitorFrame> {
    world.step(
        FixedTick {
            tick_index,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: obs,
            preferences: prefs,
            active_scene: scene,
        },
    )
}

fn has_wind_streaks(frame: &MonitorFrame) -> bool {
    frame
        .atmosphere
        .iter()
        .any(|layer| matches!(layer, AtmosphereVisual::WindStreaks(_)))
}

#[test]
fn weather_style_blizzard_creates_wind_streaks_fast_snow_and_blows_flying_birds_and_toggle_disables_it()
 {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(150, 240, 520, 500), true),
            make_win(2, DesktopRectPx::new(900, 320, 1300, 580), false),
        ],
        cursor: None,
    };
    let obs_switch = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            make_win(2, DesktopRectPx::new(900, 320, 1300, 580), true),
            make_win(1, DesktopRectPx::new(150, 240, 520, 500), false),
        ],
        cursor: None,
    };

    let mut calm_scene = PresetDefinition::cozy_winter().spec;
    calm_scene.weather_style = WeatherStyle::Calm;
    calm_scene.bird_count = 1;
    calm_scene.layers.snowman_builder = false;

    let mut bliz_scene = calm_scene.clone();
    bliz_scene.weather_style = WeatherStyle::Blizzard;

    let mut calm_world = SimulationWorld::new(1313);
    let mut bliz_world = SimulationWorld::new(1313);
    let _ = step_once(&mut calm_world, 1, &obs, &prefs, &calm_scene);
    let _ = step_once(&mut bliz_world, 1, &obs, &prefs, &bliz_scene);

    let mut saw_streaks = false;
    let mut max_wind_shift = 0.0_f32;
    for t in 2..=60 {
        let cf = step_once(&mut calm_world, t, &obs_switch, &prefs, &calm_scene);
        let bf = step_once(&mut bliz_world, t, &obs_switch, &prefs, &bliz_scene);
        assert!(
            !has_wind_streaks(&cf[0]),
            "Calm mode must not emit blizzard wind streaks"
        );
        if has_wind_streaks(&bf[0]) {
            saw_streaks = true;
        }
        if let (Some(cb), Some(bb)) = (
            cf[0]
                .entities
                .iter()
                .find(|a| a.category == crate::world::EntityCategory::Bird),
            bf[0]
                .entities
                .iter()
                .find(|a| a.category == crate::world::EntityCategory::Bird),
        ) && pose(cb) == "flying"
            && pose(bb) == "flying"
        {
            max_wind_shift = max_wind_shift.max(bb.pos.x - cb.pos.x);
        }
    }
    assert!(
        saw_streaks,
        "Blizzard mode MUST emit visible wind streaks when blizzard_wind is enabled"
    );
    assert!(
        max_wind_shift > 30.0,
        "Blizzard gusts MUST visibly blow flying birds downwind (max_wind_shift={max_wind_shift})"
    );

    bliz_scene.layers.blizzard_wind = false;
    let off_f = step_once(&mut bliz_world, 61, &obs_switch, &prefs, &bliz_scene);
    assert!(
        !has_wind_streaks(&off_f[0]),
        "disabling blizzard_wind must turn off blizzard wind streaks"
    );
}

#[test]
fn seasonal_bird_flock_respects_count_and_changes_species_by_season() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(150, 240, 850, 560), true)],
        cursor: None,
    };

    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.bird_count = 3;
    scene.intensity_pct = 0;

    let mut world = SimulationWorld::new(1414);
    let f_winter = step_once(&mut world, 1, &obs, &prefs, &scene);
    let winter_species: Vec<String> = f_winter[0]
        .entities
        .iter()
        .filter(|a| a.category == crate::world::EntityCategory::Bird)
        .map(|a| a.entity_id.to_string())
        .collect();
    assert_eq!(
        winter_species,
        vec![
            "eurasia.bullfinch".to_string(),
            "eurasia.titmouse".to_string(),
            "eurasia.waxwing".to_string(),
        ]
    );

    scene.precipitation = PrecipitationMode::Leaves;
    let f_autumn = step_once(&mut world, 2, &obs, &prefs, &scene);
    let autumn_birds: Vec<&EntityVisual> = f_autumn[0]
        .entities
        .iter()
        .filter(|a| a.category == crate::world::EntityCategory::Bird)
        .collect();
    assert_eq!(autumn_birds.len(), 3);
    assert!(autumn_birds.iter().all(|b| matches!(
        &b.visual,
        EntityVisualKind::Rig { rig, .. } if !rig.bones.is_empty()
    ) || matches!(
        &b.visual,
        EntityVisualKind::Sprite { atlas: Some(_), .. }
    )));

    scene.bird_count = 0;
    let f_zero = step_once(&mut world, 3, &obs, &prefs, &scene);
    assert!(
        !f_zero[0]
            .entities
            .iter()
            .any(|a| a.category == crate::world::EntityCategory::Bird)
    );
}

pub(super) fn shift_window_for_missed_hat_and_wait_complete(
    world: &mut SimulationWorld,
    tick: &mut u64,
    obs: &mut DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) {
    for _ in 0..18 {
        obs.seq += 1;
        obs.windows_front_to_back[0].geometry.visible_frame.left += 8;
        obs.windows_front_to_back[0].geometry.visible_frame.right += 8;
        *tick += 1;
        let _ = step_once(world, *tick, obs, prefs, scene);
    }
    let mut saw_resting_missed_hat = false;
    for _ in 0..1200 {
        *tick += 1;
        let f = step_once(world, *tick, obs, prefs, scene);
        if visuals(&f[0], "prop.falling-hat").any(|h| pose(h) == "resting") {
            saw_resting_missed_hat = true;
        }
        if progress(world) == Some(Progress::Complete) {
            break;
        }
    }
    assert!(
        saw_resting_missed_hat,
        "moving window away while hat falls must make the hat miss and land below"
    );
    assert_eq!(
        progress(world),
        Some(Progress::Complete),
        "after missing the first hat, a new hat drops and snowman completes"
    );
}
