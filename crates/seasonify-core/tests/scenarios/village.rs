use super::*;
use seasonify_core::simulation::persistence::{RestoreReport, WorldSnapshot, WorldSnapshotMirror};
use seasonify_core::world::EntityInstance;

const PACK: &str = "village-builders";

fn house(p: &FrameProbe) -> &EntityInstance {
    p.world
        .world_arena()
        .entities()
        .iter()
        .map(|(_, e)| e)
        .find(|e| e.is_persistent())
        .unwrap_or_else(|| panic!("missing persistent house"))
}

fn is_finished(p: &FrameProbe) -> bool {
    let root = house(p);
    root.assembly.filled.count() == 40
        && p.world
            .content_registry()
            .entity_by_id(root.def)
            .and_then(|def| def.lifecycle.as_ref())
            .and_then(|life| life.stages.get(usize::from(root.life.stage)))
            .is_some_and(|stage| stage.id == "done")
}

fn check_restore(p: &FrameProbe, seed: u64) {
    let mut mirror = WorldSnapshotMirror::new(&p.world);
    assert!(p.world.capture_world_mirror(&mut mirror));
    let snapshot = WorldSnapshot::from_mirror(&mirror, p.world.content_registry());
    let mut next = FrameProbe::example(seed, PACK);
    next.advance(1);
    assert!(matches!(
        next.world.restore_world_snapshot(&snapshot),
        RestoreReport::Restored { .. }
    ));
    assert_eq!(house(&next).assembly.filled, house(p).assembly.filled);
}

fn build(p: &mut FrameProbe, seed: u64) {
    let mut carried = false;
    let mut saved = false;
    for _ in 1..=24 * 3600 * 20 {
        p.step(0.05);
        carried |= p
            .world
            .world_arena()
            .entities()
            .iter()
            .any(|(_, e)| e.carry.is_some());
        let count = house(p).assembly.filled.count();
        if !saved && (1..40).contains(&count) {
            check_restore(p, seed);
            saved = true;
        }
        if is_finished(p) {
            break;
        }
    }
    assert!(carried && saved && is_finished(p), "seed {seed}");
    p.advance(120);
    assert!(
        p.frames[0]
            .particles
            .iter()
            .any(|part| part.appearance.id == "village.smoke")
    );
}

#[test]
fn scenario_s5_village_builders() {
    for seed in SEEDS {
        let mut p = FrameProbe::example(seed, PACK);
        p.obs
            .windows_front_to_back
            .push(window(1, DesktopRectPx::new(100, 548, 700, 780)));
        build(&mut p, seed);
        let attached: Vec<_> = p
            .world
            .world_arena()
            .entities()
            .iter()
            .filter_map(|(id, part)| part.assembly.parent.map(|_| id))
            .collect();
        assert_eq!(attached.len(), 40);
        p.obs.windows_front_to_back[0] = window(1, DesktopRectPx::new(110, 548, 710, 780));
        p.advance(1);
        assert!(house(&p).assembly.filled.count() < 40);
        assert!(attached.iter().any(|&id| {
            p.world
                .world_arena()
                .entities()
                .get(id)
                .is_some_and(|part| part.anchor == Anchor::Free && part.assembly.parent.is_none())
        }));
        for _ in 0..3600 {
            p.advance(1);
            if is_finished(&p) {
                break;
            }
        }
        assert!(
            is_finished(&p),
            "seed {seed}: only {} parts after repair",
            house(&p).assembly.filled.count()
        );
        assert!(attached.iter().all(|&id| {
            p.world
                .world_arena()
                .entities()
                .get(id)
                .is_some_and(|part| part.assembly.parent.is_some())
        }));
        check_restore(&p, seed);
    }
}
