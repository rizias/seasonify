use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
struct TestItem {
    tag: u32,
    evictable: bool,
    ttl: f32,
}

fn insert_or_panic<T>(arena: &mut GenArena<T>, val: T) -> EntityInstanceId {
    let Some(id) = arena.insert(val) else {
        panic!("expected arena insertion to succeed");
    };
    id
}

#[test]
fn gen_arena_with_capacity_enforces_exact_capacity_and_clamp_bounds() {
    assert_eq!(clamp_arena_capacity(0), MIN_ARENA_CAPACITY);
    assert_eq!(clamp_arena_capacity(15), MIN_ARENA_CAPACITY);
    assert_eq!(clamp_arena_capacity(512), 512);
    assert_eq!(clamp_arena_capacity(100_000), MAX_ARENA_CAPACITY);

    let default_arena: GenArena<u32> = GenArena::default();
    assert_eq!(default_arena.capacity(), DEFAULT_ARENA_CAPACITY);
    assert!(default_arena.is_empty());

    for cap in [0usize, 1, 7, 19, 257] {
        let mut arena = GenArena::with_capacity(cap);
        assert_eq!(arena.capacity(), cap);
        for i in 0..cap {
            let id = insert_or_panic(&mut arena, i);
            assert_ne!(id.generation, 0);
            assert_eq!(arena.get(id), Some(&i));
        }
        assert_eq!(arena.len(), cap);
        assert!(arena.is_full());
        assert_eq!(arena.insert(cap), None);
    }
}

#[test]
fn gen_arena_enforces_aba_generation_safety_on_remove_clear_and_rebuild() {
    assert_eq!(next_non_zero_gen(u32::MAX), 1);

    let mut arena: GenArena<u32> = GenArena::with_capacity(6);
    let stale = insert_or_panic(&mut arena, 7);
    assert_eq!(arena.remove(stale), Some(7));
    assert_eq!(arena.get(stale), None);
    assert_eq!(arena.get_mut(stale), None);
    assert_eq!(arena.remove(stale), None);

    let reused = insert_or_panic(&mut arena, 777);
    assert_eq!(reused.slot, stale.slot);
    assert_ne!(reused.generation, stale.generation);
    assert_eq!(arena.get(stale), None);
    assert_eq!(arena.get(reused), Some(&777));

    arena.clear();
    assert!(arena.is_empty());
    assert_eq!(arena.get(reused), None);

    verify_rebuild_aba_protection(&mut arena);
}

fn verify_rebuild_aba_protection(arena: &mut GenArena<u32>) {
    let mut pre_shrink_ids = Vec::new();
    for v in 0..6u32 {
        pre_shrink_ids.push(insert_or_panic(arena, v));
    }
    arena.rebuild_with_capacity(2, |v| v.is_multiple_of(2));
    assert_eq!(arena.capacity(), 2);
    assert_eq!(arena.len(), 2);

    for &idx in &[0usize, 2, 3, 4, 5] {
        let old_id = pre_shrink_ids[idx];
        assert_eq!(arena.get(old_id), None);
        assert_eq!(arena.get_mut(old_id), None);
        assert_eq!(arena.remove(old_id), None);
    }

    arena.rebuild_with_capacity(6, |_| false);
    arena.clear();
    for v in 100..106u32 {
        let _ = insert_or_panic(arena, v);
    }
    for old_id in pre_shrink_ids {
        assert_eq!(arena.get(old_id), None);
    }
}

#[test]
fn gen_arena_evict_one_evictable_picks_lowest_ttl_and_skips_non_evictable() {
    let mut arena = GenArena::with_capacity(4);
    let keep_a = insert_or_panic(
        &mut arena,
        TestItem {
            tag: 1,
            evictable: false,
            ttl: 0.1,
        },
    );
    let evict_hi = insert_or_panic(
        &mut arena,
        TestItem {
            tag: 2,
            evictable: true,
            ttl: 5.0,
        },
    );
    let evict_lo_first = insert_or_panic(
        &mut arena,
        TestItem {
            tag: 3,
            evictable: true,
            ttl: 1.25,
        },
    );
    let evict_lo_tie = insert_or_panic(
        &mut arena,
        TestItem {
            tag: 4,
            evictable: true,
            ttl: 1.25,
        },
    );
    assert!(arena.is_full());

    let Some((id1, item1)) = arena.evict_one_evictable(|it| it.evictable.then_some(it.ttl)) else {
        panic!("expected lowest-TTL evictable item");
    };
    assert_eq!(id1, evict_lo_first);
    assert_eq!(item1.tag, 3);
    assert_eq!(arena.get(evict_lo_first), None);

    let keep_b = insert_or_panic(
        &mut arena,
        TestItem {
            tag: 5,
            evictable: false,
            ttl: 0.01,
        },
    );
    assert_ne!(keep_b.generation, evict_lo_first.generation);

    let Some((id2, _)) = arena.evict_one_evictable(|it| it.evictable.then_some(it.ttl)) else {
        panic!("expected tied evictable item");
    };
    assert_eq!(id2, evict_lo_tie);

    let Some((id3, _)) = arena.evict_one_evictable(|it| it.evictable.then_some(it.ttl)) else {
        panic!("expected remaining evictable item");
    };
    assert_eq!(id3, evict_hi);

    assert_eq!(
        arena.evict_one_evictable(|it| it.evictable.then_some(it.ttl)),
        None
    );
    assert_eq!(arena.len(), 2);
    assert!(arena.get(keep_a).is_some());
    assert!(arena.get(keep_b).is_some());
}

#[test]
fn gen_arena_rebuild_with_capacity_evicts_evictable_first_then_newest() {
    let mut arena = GenArena::with_capacity(8);
    let specs = [
        (100u32, false),
        (201, true),
        (102, false),
        (203, true),
        (104, false),
        (105, false),
        (206, true),
        (107, false),
    ];
    let mut ids = Vec::new();
    for (tag, evictable) in specs {
        ids.push(insert_or_panic(
            &mut arena,
            TestItem {
                tag,
                evictable,
                ttl: 3.0,
            },
        ));
    }

    arena.rebuild_with_capacity(5, |it| it.evictable);
    assert_eq!(arena.capacity(), 5);
    assert_eq!(arena.len(), 5);
    let mut tags_after_first: Vec<u32> = arena.iter().map(|(_, it)| it.tag).collect();
    tags_after_first.sort_unstable();
    assert_eq!(tags_after_first, vec![100, 102, 104, 105, 107]);
    for &evicted_idx in &[1usize, 3, 6] {
        assert_eq!(arena.get(ids[evicted_idx]), None);
    }

    let post_first_ids: Vec<(EntityInstanceId, u32)> =
        arena.iter().map(|(id, it)| (id, it.tag)).collect();
    arena.rebuild_with_capacity(3, |it| it.evictable);
    assert_eq!(arena.capacity(), 3);
    assert_eq!(arena.len(), 3);
    assert_eq!(arena.get(post_first_ids[3].0), None);
    assert_eq!(arena.get(post_first_ids[4].0), None);
    for &(kept_id, kept_tag) in &post_first_ids[..3] {
        let Some(item) = arena.get(kept_id) else {
            panic!("expected lower-slot survivor to remain accessible");
        };
        assert_eq!(item.tag, kept_tag);
    }
}

#[test]
fn flat_spatial_grid_queries_64_dip_cells_without_bucket_growth() {
    let mut grid = FlatSpatialGrid::new();
    let mon = MonitorInstanceId(1);
    let a = EntityInstanceId {
        slot: 1,
        generation: 1,
    };
    let b = EntityInstanceId {
        slot: 2,
        generation: 1,
    };
    grid.insert(a, mon, 100.0, 200.0, 5, 1.0);
    grid.insert(b, mon, 210.0, 200.0, 5, 1.0);

    assert!(grid.any_within(mon, LocalPointPx { x: 120.0, y: 200.0 }, 30.0, 5, 1.0));
    assert!(!grid.any_within(mon, LocalPointPx { x: 500.0, y: 200.0 }, 40.0, 5, 1.0));

    let Some(hit) = grid.nearest_within(mon, LocalPointPx { x: 190.0, y: 200.0 }, 120.0, 5, 1.0)
    else {
        panic!("expected nearest spatial hit");
    };
    assert_eq!(hit.id, b);

    let Some(hit_excl) = grid.query_nearest(SpatialQuery {
        monitor: mon,
        origin_px: LocalPointPx { x: 190.0, y: 200.0 },
        radius_dip: 120.0,
        tag_mask_or_id: 5,
        dpi_scale: 1.0,
        exclude: Some(b),
    }) else {
        panic!("expected excluded query to find a");
    };
    assert_eq!(hit_excl.id, a);

    grid.clear();
    assert!(grid.is_empty());
}

#[test]
fn dense_cell_reuses_flat_storage_after_rehash() {
    let mut grid = FlatSpatialGrid::new();
    let storage = grid.entries.as_ptr();
    let mon = MonitorInstanceId(1);
    for x in [0.0, 768.0, 32.0] {
        grid.clear();
        for slot in 0..DEFAULT_ARENA_CAPACITY as u32 {
            grid.insert(
                EntityInstanceId {
                    slot,
                    generation: 1,
                },
                mon,
                x,
                0.0,
                1,
                1.0,
            );
        }
        assert_eq!(grid.entries.as_ptr(), storage);
        assert_eq!(grid.entries.capacity(), DEFAULT_ARENA_CAPACITY);
        let mut visits = 0;
        grid.for_each_candidate(
            &SpatialQuery {
                monitor: mon,
                origin_px: LocalPointPx { x, y: 0.0 },
                radius_dip: 320.0,
                tag_mask_or_id: 1,
                dpi_scale: 1.0,
                exclude: None,
            },
            |_| visits += 1,
        );
        assert_eq!(visits, DEFAULT_ARENA_CAPACITY);
    }
}
