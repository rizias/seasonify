use seasonify_core::world::{Anchor, SurfaceRef};
use seasonify_core::*;
use std::path::{Path, PathBuf};

const SEEDS: [u64; 3] = [1, 42, 9001];

fn packs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs")
}

fn monitor(id: u64, left: i32) -> MonitorState {
    MonitorState {
        id: MonitorInstanceId(id as u32),
        display_key: DisplayKey(format!("M{id}")),
        friendly_name: format!("Monitor {id}"),
        bounds: DesktopRectPx::new(left, 0, left + 800, 600),
        work_area: DesktopRectPx::new(left, 0, left + 800, 560),
        taskbar_rect: Some(DesktopRectPx::new(left, 560, left + 800, 600)),
        dpi: Dpi::default(),
    }
}

fn window(token: u64, rect: DesktopRectPx) -> WindowSurface {
    WindowSurface {
        id: WindowInstanceId {
            token,
            generation: 1,
        },
        geometry: WindowGeometry {
            visible_frame: rect,
            client_rect: None,
        },
        is_own_overlay: false,
        is_shell_desktop: false,
        is_cloaked: false,
        is_minimized: false,
        is_foreground: false,
        is_maximized_with_chrome: false,
    }
}

#[derive(Clone)]
struct FrameProbe {
    world: SimulationWorld,
    obs: DesktopObservation,
    prefs: AppPreferences,
    scene: EditablePreset,
    frames: Vec<MonitorFrame>,
    tick: u64,
}

impl FrameProbe {
    fn builtin(seed: u64) -> Self {
        Self {
            world: SimulationWorld::new(seed),
            obs: DesktopObservation {
                topology_epoch: 1,
                monitors: vec![monitor(1, 0)],
                ..Default::default()
            },
            prefs: AppPreferences::default(),
            scene: PresetDefinition::cozy_winter().spec,
            frames: vec![],
            tick: 0,
        }
    }
    fn example(seed: u64, folder: &str) -> Self {
        let path = packs()
            .join("examples")
            .join(folder)
            .join(format!("{folder}.pack.json"));
        validate_pack_file(&path).unwrap_or_else(|e| panic!("{folder}: {e}"));
        let (registry, id) =
            ContentRegistry::load_preview_file(&path).unwrap_or_else(|e| panic!("{folder}: {e}"));
        assert!(registry.is_world_pack(&id));
        let mut p = Self::builtin(seed);
        p.world.set_content_registry(registry.into());
        p.prefs.exclusive_world_pack_id = Some(id);
        p.world.apply_world_preferences(&p.prefs);
        assert_eq!(
            p.world.exclusive_world_pack_id(),
            p.prefs.exclusive_world_pack_id.as_deref()
        );
        p
    }
    fn step(&mut self, dt: f32) {
        self.tick += 1;
        self.obs.seq += 1;
        self.frames = self.world.step(
            FixedTick::new(self.tick, dt).unwrap_or_else(|| panic!("invalid dt {dt}")),
            &SimInput {
                observation: &self.obs,
                preferences: &self.prefs,
                active_scene: &self.scene,
            },
        );
    }
    fn advance(&mut self, n: u64) {
        for _ in 0..n {
            self.step(FixedTick::HZ_60);
        }
    }
    fn cursor(&mut self, x: i32, y: i32) {
        self.obs.cursor = Some(CursorSample {
            pos: DesktopPointPx { x, y },
            observed_ms: self.tick * 16,
        });
        self.advance(1);
    }
}

#[test]
fn scenario_s1_builtin_winter_validation() {
    for name in ["core", "eurasia", "europe", "japan", "north-america"] {
        validate_pack_file(&packs().join("builtin").join(format!("{name}.pack.json")))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    for seed in SEEDS {
        let mut p = FrameProbe::builtin(seed);
        p.advance(120);
        assert!(!p.frames[0].entities.is_empty());
        assert!(
            p.frames[0]
                .particles
                .iter()
                .any(|a| a.appearance.id == "builtin.snowflake")
        );
    }
}

#[path = "scenarios/fog.rs"]
mod fog;
#[path = "scenarios/glider.rs"]
mod glider;
#[path = "scenarios/village.rs"]
mod village;

#[test]
fn scenario_s2_grimdark_gothic() {
    for seed in SEEDS {
        let mut p = FrameProbe::example(seed, "grimdark-gothic");
        p.obs.windows_front_to_back = vec![
            window(1, DesktopRectPx::new(40, 150, 240, 290)),
            window(2, DesktopRectPx::new(300, 300, 750, 500)),
        ];
        for _ in 0..600 {
            p.advance(1);
            assert!(
                p.frames[0]
                    .entities
                    .iter()
                    .all(|e| e.entity_id.starts_with("grimdark."))
            );
        }
        let frame = &p.frames[0];
        assert!(!frame.entities.is_empty());
        assert!(
            frame
                .particles
                .iter()
                .any(|a| a.appearance.id == "grimdark.ash")
        );
        for w in &p.obs.windows_front_to_back {
            let r = w.geometry.visible_frame;
            assert!(
                frame.decor.iter().any(|d| d.kind == DecorKind::Strand
                    && d.points.iter().any(|pt| pt.x >= r.left as f32
                        && pt.x <= r.right as f32
                        && (pt.y - r.top as f32).abs() < 32.0)),
                "missing strand {r:?}"
            );
        }
        let pt = frame
            .decor
            .iter()
            .filter(|d| d.kind == DecorKind::Strand)
            .flat_map(|d| &d.points)
            .find(|pt| pt.y > 160.0 && pt.y < 190.0)
            .copied()
            .unwrap_or_else(|| panic!("no sag"));
        p.cursor(pt.x as i32, pt.y as i32 - 24);
        p.cursor(pt.x as i32, pt.y as i32 + 1);
        p.obs.cursor = None;
        let def = p
            .world
            .content_registry()
            .def_id_for("grimdark.gut-piece")
            .unwrap_or_else(|| panic!("missing piece"));
        let mut falling = None;
        for t in 0..=300 {
            let arena = p.world.world_arena().entities();
            if t < 30 && falling.is_none() {
                falling = arena
                    .iter()
                    .find(|(_, e)| e.def == def && e.kin.vel[1] > 0.0 && e.life.ttl.is_some())
                    .map(|(id, _)| id);
            }
            if falling
                .and_then(|id| arena.get(id))
                .is_some_and(|e| e.kin.grounded)
            {
                break;
            }
            assert!(t < 300, "seed {seed}, no landing for {falling:?}");
            p.advance(1);
        }
    }
}

fn complete(p: &mut FrameProbe) -> EntityInstanceId {
    let def = p
        .world
        .content_registry()
        .def_id_for("prop.snowman")
        .unwrap_or_else(|| panic!("no root"));
    for _ in 0..3600 {
        p.advance(1);
        if let Some((id, _)) = p.world.world_arena().entities().iter().find(|(_, e)| {
            e.def == def
                && e.assembly.filled.count() == 7
                && matches!(
                    e.anchor,
                    Anchor::Surface {
                        surface: SurfaceRef::WindowTop(_),
                        ..
                    }
                )
        }) {
            return id;
        }
    }
    panic!("seed {} incomplete", p.world.seed())
}

fn assert_snowman_impulse_case(
    base: &FrameProbe,
    host: EntityInstanceId,
    parts: &[(EntityInstanceId, u8)],
    pos: [f32; 2],
    seed: u64,
    (dx, first): (i32, u8),
) {
    let [x, y] = pos;
    let mut trial = base.clone();
    let win = &mut trial.obs.windows_front_to_back[0];
    match dx {
        -1 => win.is_minimized = true,
        0 => {
            trial.cursor(x as i32 - 28, y as i32 - 23);
            trial.cursor(x as i32 + 28, y as i32 - 23);
        }
        _ => {
            win.geometry.visible_frame.left += dx;
            win.geometry.visible_frame.right += dx;
        }
    }
    if dx != 0 {
        trial.advance(1);
    }
    let current = trial.world.world_arena().entities();
    let mut free: Vec<_> = parts
        .iter()
        .filter(|(id, _)| current.get(*id).is_some_and(|e| e.anchor == Anchor::Free))
        .map(|(_, i)| *i)
        .collect();
    free.sort_unstable();
    for &(id, slot) in parts {
        let part = current
            .get(id)
            .unwrap_or_else(|| panic!("lost slot {slot}"));
        assert_eq!(
            part.anchor == Anchor::Socket { host, socket: slot },
            slot < first
        );
        if dx == 21 && slot == 2 {
            assert!(matches!(
                part.anchor,
                Anchor::Surface {
                    surface: SurfaceRef::WindowTop(_),
                    ..
                }
            ));
        }
    }
    let first_free = if dx == 21 { 3 } else { first };
    assert_eq!(
        free,
        (first_free..7).collect::<Vec<_>>(),
        "seed {seed} dx {dx}"
    );
    if dx >= 0 {
        trial.obs.cursor = None;
        assert_eq!(complete(&mut trial), host);
    }
}

#[test]
fn scenario_s6_breakable_snowman() {
    for seed in SEEDS {
        let mut p = FrameProbe::builtin(seed);
        p.scene.intensity_pct = 0;
        p.scene.bird_count = 3;
        p.scene.layers.taskbar_cleaner = false;
        let w = window(1, DesktopRectPx::new(200, 320, 600, 520));
        p.world.seed_drift_for_test(
            MonitorInstanceId(1),
            SurfaceKey::Window { id: w.id },
            200.,
            320.,
            400.,
            10.,
        );
        p.obs.windows_front_to_back.push(w);
        let host = complete(&mut p);
        let entries = p.world.world_arena().entities();
        let pos = entries.get(host).map(|e| e.kin.pos).unwrap_or_default();
        let parts: Vec<_> = entries
            .iter()
            .filter(|(_, e)| {
                e.anchor
                    == Anchor::Socket {
                        host,
                        socket: e.assembly.parent_part,
                    }
            })
            .map(|(id, e)| (id, e.assembly.parent_part))
            .collect();
        assert_eq!(parts.len(), 7);
        for case in [(16, 6), (21, 2), (0, 1), (-1, 0)] {
            assert_snowman_impulse_case(&p, host, &parts, pos, seed, case);
        }
    }
}

#[test]
fn scenario_s7_sakura_and_birds() {
    for seed in SEEDS {
        let mut p = FrameProbe::builtin(seed);
        p.scene.climate_mode = ClimateMode::Fixed {
            season: SeasonId::Spring,
        };
        p.scene.precipitation = PrecipitationMode::Off;
        p.scene.intensity_pct = 0;
        p.scene.enabled_creatures = vec!["eurasia.titmouse".into()];
        p.scene.bird_count = 6;
        p.obs
            .windows_front_to_back
            .push(window(1, DesktopRectPx::new(100, 300, 700, 510)));
        check_weighted_surfaces(p.clone());
        let mut petals = false;
        let mut perched = false;
        for _ in 0..3600 {
            p.advance(1);
            let f = &p.frames[0];
            let Some(tree) = f
                .entities
                .iter()
                .find(|e| e.entity_id.as_ref() == "flora.sakura-tree")
            else {
                continue;
            };
            let arena = p.world.world_arena().entities();
            assert!(arena.get(tree.id).is_some_and(|e| matches!(
                e.anchor,
                Anchor::Surface {
                    surface: SurfaceRef::WindowTop(_),
                    ..
                }
            )));
            petals |= tree.stage == 0
                && f.particles
                    .iter()
                    .any(|a| a.appearance.id == "builtin.sakura-petal");
            perched |= f.entities.iter().any(|bird| {
                bird.category == EntityCategory::Bird
                    && arena.get(bird.id).is_some_and(|e| {
                        e.anchor
                            == Anchor::Socket {
                                host: tree.id,
                                socket: 1,
                            }
                    })
            });
            if petals && perched {
                break;
            }
        }
        assert!(
            petals && perched,
            "seed {seed} petals={petals} perched={perched}"
        );
    }
}

fn check_weighted_surfaces(mut p: FrameProbe) {
    use seasonify_core::world::SpawnSurfaceKind;
    let mut tree = p
        .world
        .content_registry()
        .get_entity("flora.sakura-tree")
        .cloned()
        .unwrap_or_else(|| panic!("missing flowering tree"));
    tree.spawn.window_layout = None;
    tree.spawn.positions.clear();
    tree.spawn.count = 24;
    tree.spawn.max_per_monitor = Some(24);
    tree.spawn.surfaces = [
        (SpawnSurfaceKind::WindowTop, 1.),
        (SpawnSurfaceKind::TaskbarTop, 1.),
        (SpawnSurfaceKind::ScreenBottom, 1.),
    ]
    .into();
    let mut policy: PackFileV3 = serde_json::from_value(serde_json::json!({
        "schemaVersion":3,"packId":"surface-policy","version":"1.0.0",
        "names":{"en":"Surface policy","ru":"Размещение"}
    }))
    .unwrap_or_else(|e| panic!("{e}"));
    tree.pack_id.clone_from(&policy.pack_id);
    policy.entities.push(tree);
    let (registry, warnings) =
        ContentRegistry::load_with_dir_and_extra(&packs().join("examples"), policy);
    assert!(warnings.is_empty(), "{warnings:?}");
    p.world.set_content_registry(registry.into());
    p.scene.category_caps.insert(EntityCategory::Flora, 64);
    p.advance(10);
    let mut seen = [false; 3];
    for tree in p.frames[0]
        .entities
        .iter()
        .filter(|e| e.entity_id.as_ref() == "flora.sakura-tree")
    {
        let Some(Anchor::Surface { surface, .. }) = p
            .world
            .world_arena()
            .entities()
            .get(tree.id)
            .map(|e| e.anchor)
        else {
            panic!("unanchored tree")
        };
        match surface {
            SurfaceRef::WindowTop(_) => seen[0] = true,
            SurfaceRef::TaskbarTop(_) => seen[1] = true,
            SurfaceRef::ScreenBottom(_) => seen[2] = true,
            _ => panic!("unexpected surface {surface:?}"),
        }
    }
    assert_eq!(seen, [true; 3]);
}
