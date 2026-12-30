use super::*;
use crate::geometry::{DesktopRectPx, DisplayKey, Dpi};
use std::sync::Arc;
fn shed_test_registry() -> Result<
    (
        std::sync::Arc<ContentRegistry>,
        crate::world::MediumId,
        crate::world::EntityDefId,
    ),
    String,
> {
    let doc = serde_json::json!({
        "schemaVersion":3, "packId":"test.shed", "version":"1", "names": {"en": "Test", "ru": "Test"},
        "surfaceMedia":[{"id":"test.layer","seasons":[],"maxHeightDip":12,
            "growthMode":"fallingDeposit","renderStyle":"smoothDrift",
            "slidesOnWindowDrag":true, "onWindowDrag":{"shedAsEntity":"test.alias"},
            "primaryColor":"#abcdef","highlightColor":"#ffffff","shadowColor":"#123456"}],
        "entities":[{"id":"test.slab","aliases":["test.alias"],"names": {"en": "Test", "ru": "Test"},
            "category":"prop","spawn":{"count":0,"enter":{"kind":"fromParent"}},
            "locomotion":{"kind":"ballistic","gravityDipS2":100},
            "visual":{"kind":"proceduralRig","rigId":"builtin.spruce-tree"}}]
    });
    let pack = ContentRegistry::parse_pack_v3_json(&doc.to_string())?;
    let mut warnings = Vec::new();
    let reg = std::sync::Arc::new(ContentRegistry::build_from_packs(
        vec![pack],
        None,
        &mut warnings,
    ));
    assert!(warnings.is_empty(), "{warnings:?}");
    let id = reg.medium_id_for("test.layer").ok_or("missing layer")?;
    let child = reg.def_id_for("test.slab").ok_or("missing child")?;
    Ok((reg, id, child))
}

#[test]
fn vanished_window_sheds_the_compiled_entity_alias() -> Result<(), String> {
    use crate::world::systems::particle_system::pool::ParticlePool;
    use crate::world::{WorldCommand, WorldCommandBuffer};
    let (reg, id, child) = shed_test_registry()?;
    assert_eq!(
        reg.compiled_media[usize::from(id.0)].shed_as_entity,
        Some(child)
    );
    let mut scene = crate::PresetDefinition::cozy_winter().spec;
    scene.layers.window_accumulation = true;
    scene.layers.slab_sliding = true;
    let climate = crate::ClimateDirector::new().step(
        crate::FixedTick::HZ_60,
        &scene,
        &crate::AppPreferences::default(),
        1,
        12,
    );
    let bounds = DesktopRectPx::new(0, 0, 320, 200);
    let mon = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("test".into()),
        friendly_name: "test".into(),
        bounds,
        work_area: bounds,
        taskbar_rect: None,
        dpi: Dpi { x: 96, y: 96 },
    };
    let tick = CoverTick {
        monitor: &mon,
        scene: &scene,
        climate: &climate,
        registry: &reg,
        ledges: &[],
        dt: crate::FixedTick::HZ_60,
    };
    let mut pool = ParticlePool::new(1, reg.clone(), Arc::default());
    let mut commands = WorldCommandBuffer::default();
    let mut field = CoverField::default();
    let window = SurfaceKey::Window {
        id: crate::WindowInstanceId {
            token: 1,
            generation: 1,
        },
    };
    field.seed(
        (mon.id, window, id),
        WorldPointPx { x: 30.0, y: 50.0 },
        100.0,
        6.0,
    );
    field.sync_windows(
        &tick,
        &TopologyState::default(),
        &[],
        &HashMap::new(),
        &mut pool,
        &mut commands,
    );
    assert!(!commands.is_empty());
    for queued in commands.drain_sorted() {
        assert!(matches!(queued.cmd, WorldCommand::SpawnChild{def,..} if def == child));
    }
    Ok(())
}

#[test]
fn hidden_then_visible_strip_reuses_height_storage() -> Result<(), String> {
    let reg = ContentRegistry::with_built_ins();
    let id = reg.medium_id_for("builtin.snow").ok_or("no snow")?;
    let scene = crate::PresetDefinition::cozy_winter().spec;
    let climate = crate::climate::ClimateDirector::new().step(
        crate::FixedTick::HZ_60,
        &scene,
        &crate::AppPreferences::default(),
        1,
        12,
    );
    let mon = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("test".into()),
        friendly_name: "test".into(),
        bounds: DesktopRectPx::new(0, 0, 320, 200),
        work_area: DesktopRectPx::new(0, 0, 320, 200),
        taskbar_rect: None,
        dpi: Dpi { x: 96, y: 96 },
    };
    let ctx = ArenaEmitContext {
        visible_ledges: &[],
        monitors: std::slice::from_ref(&mon),
        monitor: &mon,
        scene: &scene,
        climate: &climate,
        registry: &reg,
    };
    let key = (
        mon.id,
        SurfaceKey::MonitorBottomEdge { monitor: mon.id },
        id,
    );
    let mut field = CoverField::default();
    field.strips.insert(key, Strip::new(0.0, 200.0, 320.0, 2.0));
    let mut out = Vec::new();
    let mut allocation = None;
    for height in [3.0, 0.0, 2.0, 0.0, 8.0] {
        field
            .strips
            .get_mut(&key)
            .ok_or("missing strip")?
            .heights
            .fill(height);
        field.emit(&ctx, &mut out);
        assert_eq!(out.len(), usize::from(height > 0.0));
        if let Some(visual) = out.first() {
            let current = (visual.heights.as_ptr(), visual.heights.capacity());
            assert_eq!(*allocation.get_or_insert(current), current);
            assert_eq!(visual.heights[0], height);
        }
    }
    Ok(())
}
