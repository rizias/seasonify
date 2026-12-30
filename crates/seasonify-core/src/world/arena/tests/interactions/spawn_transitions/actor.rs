use super::*;

pub(super) fn actor(id: &str, spawn: &Value) -> Value {
    json!({
        "id":id, "names": {"en": id, "ru": id}, "category":"prop", "spawn":spawn,
        "genomeRanges":{"sizeJitter":[1,1],"tempoRange":[1,1]},
        "locomotion":{"kind":"staticAnchored"},
        "visual":{"kind":"proceduralRig","rigId":"test.dot"}
    })
}

pub(super) fn pack(entities: &[Value]) -> Value {
    json!({
        "schemaVersion":3, "packId":"test.transitions", "version":"1",
        "names": {"en": "Test", "ru": "Test"}, "entities":entities,
        "rigs":[{"id":"test.dot","defaultPalette":{"body":"#ffffff"},
            "bones":[{"name":"root","shapes":[
                {"shape":"ellipse","cx":0,"cy":-4,"rx":4,"ry":4,"colorSlot":"body"}
            ]}]
        }]
    })
}

pub(super) struct Scene {
    pub(super) world: SimulationWorld,
    pub(super) desktop: DesktopObservation,
    pub(super) preset: EditablePreset,
    pub(super) prefs: AppPreferences,
}

impl Scene {
    pub(super) fn new(seed: u64, pack: &Value) -> Result<Self, String> {
        let mut world = SimulationWorld::new(seed);
        world.set_content_registry(Arc::new(ContentRegistry::isolated_pack(&pack.to_string())?));
        world.world_arena_mut().set_entity_capacity(16);
        let mut preset = make_summer_scene();
        preset.bird_count = 0;
        preset.precipitation = PrecipitationMode::Off;
        preset.intensity_pct = 0;
        preset.solar_rhythm = SolarRhythmMode::AlwaysDay;
        Ok(Self {
            world,
            desktop: DesktopObservation {
                monitors: vec![test_mon(7, 0, 400, 240)],
                ..Default::default()
            },
            preset,
            prefs: AppPreferences::default(),
        })
    }

    pub(super) fn tick(&self) -> FixedTick {
        FixedTick {
            tick_index: self.world.ticks_simulated() + 1,
            dt_sec: 0.05,
        }
    }

    pub(super) fn step(&mut self) -> Vec<MonitorFrame> {
        self.world.step(
            self.tick(),
            &SimInput {
                observation: &self.desktop,
                preferences: &self.prefs,
                active_scene: &self.preset,
            },
        )
    }

    pub(super) fn actors(&self) -> impl Iterator<Item = (EntityInstanceId, &EntityInstance)> {
        self.world.world_arena().entities().iter()
    }
}

pub(super) fn traveler(mean: f32, duration: f32) -> Value {
    let mut def = actor(
        "test.traveler",
        &json!({
            "count":1, "rare":{"meanIntervalSec":mean,"durationSec":duration},
            "enter":{"kind":"offscreenEdge"}, "exit":{"kind":"offscreenEdge"}
        }),
    );
    def["sizeDip"] = json!([160, 180]);
    def["locomotion"] = json!({
        "kind":"walker", "walkSpeedDipS":9, "runSpeedDipS":18, "crossMonitors":true
    });
    pack(&[def])
}

struct Crossing {
    pub(super) id: EntityInstanceId,
    pub(super) origin: MonitorInstanceId,
    pub(super) direction: f32,
    pub(super) last_x: f32,
    pub(super) crossed: bool,
    pub(super) straddled: bool,
}

impl Crossing {
    pub(super) fn start(id: EntityInstanceId, ent: &EntityInstance, x: f32) -> Self {
        let direction = if ent.kin.facing_right { 1.0 } else { -1.0 };
        assert!(direction * x < -480.0, "started inside desktop at {x}");
        Self {
            id,
            origin: ent.monitor,
            direction,
            last_x: x,
            crossed: false,
            straddled: false,
        }
    }

    pub(super) fn observe(&mut self, ent: &EntityInstance, x: f32, frames: &[MonitorFrame]) {
        let progress = (x - self.last_x) * self.direction;
        assert!(
            (0.0..=0.91).contains(&progress),
            "jumped or reversed at {x}, delta {progress}"
        );
        self.last_x = x;
        self.crossed |= ent.monitor != self.origin;
        self.straddled |= frames
            .iter()
            .all(|f| f.entities.iter().any(|e| e.id == self.id));
    }

    pub(super) fn finish(self) {
        assert!(
            self.crossed && self.straddled,
            "missing transfer or seam projection"
        );
        assert!(
            self.last_x * self.direction > 480.0,
            "vanished at {}",
            self.last_x
        );
    }
}

pub(super) fn crossings(seed: u64, source: &Value, ticks: u64) -> Result<usize, String> {
    let mut scene = Scene::new(seed, source)?;
    scene.desktop.monitors.push(test_mon(9, -400, 400, 240));
    let mut frames = Vec::new();
    let mut active: Option<Crossing> = None;
    let mut count = 0;
    for tick in 1..=ticks + 2400 {
        scene.world.step_into(
            scene.tick(),
            &SimInput {
                observation: &scene.desktop,
                preferences: &scene.prefs,
                active_scene: &scene.preset,
            },
            &mut frames,
        );
        let mut actors = scene.actors();
        let current = actors.next();
        assert!(
            actors.next().is_none(),
            "overlapping travelers at tick {tick}"
        );
        if let Some(previous) = active.take_if(|c| current.is_none_or(|(id, _)| id != c.id)) {
            previous.finish();
            count += 1;
        }
        if tick > ticks && active.is_none() {
            break;
        }
        if let Some((id, ent)) = current {
            let left = if ent.monitor == MonitorInstanceId(9) {
                -400.0
            } else {
                0.0
            };
            let x = ent.kin.pos[0] + left;
            assert_eq!(frames.len(), 2);
            active
                .get_or_insert_with(|| Crossing::start(id, ent, x))
                .observe(ent, x, &frames);
        }
    }
    assert!(active.is_none(), "traveler never completed its exit");
    Ok(count)
}

fn local_schedule(seed: u64, mean: f32, monitors: usize) -> Result<[Vec<u64>; 2], String> {
    let local = actor(
        "test.local",
        &json!({
            "count":2,"maxPerMonitor":1,
            "rare":{"meanIntervalSec":mean,"durationSec":0.5}
        }),
    );
    let mut scene = Scene::new(seed, &pack(&[local]))?;
    if monitors == 2 {
        scene
            .desktop
            .monitors
            .insert(0, test_mon(2, -400, 400, 240));
    }
    let mut starts = [Vec::new(), Vec::new()];
    let mut previous = [None; 2];
    for tick in 1..=1800 {
        scene.step();
        let mut observed = [None; 2];
        for (id, ent) in scene.actors() {
            let index = usize::from(ent.monitor != MonitorInstanceId(7));
            assert!(
                observed[index].replace(id).is_none(),
                "exceeded maxPerMonitor"
            );
        }
        for i in 0..monitors {
            if previous[i] == observed[i] {
                continue;
            }
            if previous[i].is_some() {
                let started = *starts[i].last().ok_or("missing spawn")?;
                assert!(
                    (9..=11).contains(&(tick - started)),
                    "lifetime {} ticks",
                    tick - started
                );
            }
            if observed[i].is_some() {
                starts[i].push(tick);
            }
        }
        previous = observed;
    }
    Ok(starts)
}

#[test]
fn local_clocks_reproduce_spawn_frames_without_sharing_randomness_or_capacity() -> Result<(), String>
{
    let [first, second] = local_schedule(42, 1.0, 2)?;
    assert_eq!(first, local_schedule(42, 1.0, 1)?[0]);
    assert_ne!(first, second);
    assert_ne!(first, local_schedule(1, 1.0, 1)?[0]);
    assert!(first[0] > 1 && second[0] > 1);
    assert!(first.len() > 2 * local_schedule(42, 4.0, 1)?[0].len());
    assert!(first.windows(3).any(|s| s[2] - s[1] != s[1] - s[0]));
    Ok(())
}

#[test]
fn rare_count_includes_actors_finishing_their_exit() -> Result<(), String> {
    let source = pack(&[actor(
        "test.local",
        &json!({
            "count":2,"rare":{"meanIntervalSec":0.1,"durationSec":0.4},
            "exit":{"kind":"dissolve"}
        }),
    )]);
    let mut scene = Scene::new(1, &source)?;
    let mut peak = 0;
    let mut saw_exit = false;
    for _ in 0..200 {
        let frame = scene.step();
        let count = scene.actors().count();
        assert!(count <= 2);
        peak = peak.max(count);
        saw_exit |= frame[0]
            .entities
            .iter()
            .any(|e| e.alpha > 0.0 && e.alpha < 1.0);
    }
    assert_eq!(peak, 2);
    assert!(saw_exit);
    Ok(())
}

#[test]
fn dissolve_changes_frame_alpha_in_both_directions() -> Result<(), String> {
    let source = pack(&[actor(
        "test.fade",
        &json!({
            "timeOfDay":"day", "enter":{"kind":"dissolve"}, "exit":{"kind":"dissolve"}
        }),
    )]);
    let mut scene = Scene::new(42, &source)?;
    for entering in [true, false] {
        if !entering {
            scene.preset.solar_rhythm = SolarRhythmMode::AlwaysEvening;
        }
        let mut last = if entering { 0.0 } else { 1.0 };
        let mut partial = 0;
        for _ in 0..20 {
            let frame = scene.step();
            let alpha = frame[0].entities.first().map_or(0.0, |e| e.alpha);
            assert!((0.0..=1.0).contains(&alpha));
            assert!(if entering {
                alpha >= last
            } else {
                alpha <= last
            });
            if alpha != last && alpha > 0.0 && alpha < 1.0 {
                partial += 1;
            }
            last = alpha;
        }
        assert!(partial >= 2);
        assert_eq!(last, if entering { 1.0 } else { 0.0 });
        assert_eq!(scene.actors().count(), usize::from(entering));
    }
    Ok(())
}

pub(super) fn covered_pack(surfaces: &Value) -> Value {
    let transition = json!({"kind":"fromCover","medium":"test.layer","minDepthDip":3});
    let mut source = pack(&[actor(
        "test.resident",
        &json!({
            "surfaces":surfaces, "timeOfDay":"day", "enter":transition, "exit":transition
        }),
    )]);
    source["surfaceMedia"] = json!([{
        "id":"test.layer","seasons":[],"maxHeightDip":12,
        "growthMode":"fallingDeposit","renderStyle":"shallowPuddle",
        "primaryColor":"#abcdef","highlightColor":"#ffffff","shadowColor":"#123456"
    }]);
    source
}

pub(super) fn change_cover(
    scene: &mut Scene,
    surface: SurfaceRef,
    center_x: f32,
    depth: f32,
) -> Result<(), String> {
    let medium_id = scene
        .world
        .content_registry()
        .medium_id_for("test.layer")
        .ok_or("missing layer")?;
    let event = crate::world::systems::CoverModEvent {
        surface,
        medium_id,
        center_x,
        radius_dip: 12.0,
        change: crate::world::entity::CoverChange::Add(depth),
    };
    scene
        .world
        .world_arena_mut()
        .cover
        .modify(&scene.desktop.monitors[0], event)
        .ok_or("missing strip")?;
    Ok(())
}
