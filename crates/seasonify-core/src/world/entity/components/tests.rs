use super::*;

#[test]
fn splitmix64_entity_seed_is_deterministic_and_stream_independent() {
    let stream = |seed, monitor, def, n| {
        SplitMix64::from_entity_seed(seed, MonitorInstanceId(monitor), def, n)
    };
    let mut r1 = stream(42, 1, 2, 0);
    let mut r2 = stream(42, 1, 2, 0);
    let mut r_mon = stream(42, 2, 2, 0);
    let mut r_def = stream(42, 1, 3, 0);
    let mut r_ordinal = stream(42, 1, 2, 1);
    let mut r_world = stream(43, 1, 2, 0);

    for _ in 0..32 {
        let v1 = r1.next_u64();
        let v2 = r2.next_u64();
        assert_eq!(v1, v2);
        assert_ne!(v1, r_mon.next_u64());
        assert_ne!(v1, r_def.next_u64());
        assert_ne!(v1, r_ordinal.next_u64());
        assert_ne!(v1, r_world.next_u64());
    }

    for _ in 0..64 {
        let f = r1.next_f32();
        assert!((0.0..1.0).contains(&f));
        let ranged = r1.range_f32(-3.5, 4.25);
        assert!((-3.5..=4.25).contains(&ranged));
    }
    assert!(!r1.chance(0.0));
    assert!(r1.chance(1.0));
}

#[test]
fn tag_mask_and_part_mask_insert_and_remove_all_word_boundaries() {
    let boundaries = [0usize, 63, 64, 127, 128, 255];
    let mut tags = TagMask::EMPTY;
    let mut parts = PartMask::EMPTY;
    assert!(tags.is_empty() && parts.is_empty());

    for &bit in &boundaries {
        tags.insert(bit);
        parts.insert(bit);
        assert!(tags.contains(bit) && parts.contains(bit));
    }
    assert_eq!((tags.count(), parts.count()), (6, 6));

    for &bit in &boundaries {
        tags.remove(bit);
        parts.remove(bit);
        assert!(!tags.contains(bit) && !parts.contains(bit));
    }
    assert!(tags.is_empty() && parts.is_empty());
}

#[test]
fn tag_mask_and_part_mask_ignore_out_of_bounds_and_check_subsets() {
    let mut tags = TagMask::from_tags(&[TagId(0), TagId(64), TagId(128), TagId(255)]);
    let mut parts = PartMask::EMPTY;
    parts.insert(63);

    for oob in [256usize, 257, 512, usize::MAX] {
        tags.insert(oob);
        parts.insert(oob);
        assert!(!tags.contains(oob) && !parts.contains(oob));
        tags.remove(oob);
        parts.remove(oob);
    }
    assert_eq!((tags.count(), parts.count()), (4, 1));

    let subset = TagMask::from_tags(&[TagId(0), TagId(128), TagId(300)]);
    assert_eq!(subset.count(), 2);
    assert!(tags.intersects(&subset) && tags.contains_all(&subset));
    assert!(!subset.contains_all(&tags));
}

#[test]
fn compact_bone_pose_entity_flags_genome_and_surface_ref_behave_cleanly() {
    let pose = CompactBonePose::new([4.5, -2.0], 45.0, [1.25, -0.5]);
    assert_eq!(pose.scale_milli, [1250, -500]);
    assert_eq!(pose.scale(), [1.25, -0.5]);
    assert_eq!(CompactBonePose::IDENTITY.scale(), [1.0, 1.0]);

    let mut flags = EntityFlags::NONE.with(EntityFlags::EVICTABLE);
    assert!(flags.contains(EntityFlags::EVICTABLE));
    assert!(!flags.contains(EntityFlags::PERSISTENT));
    flags.insert(EntityFlags::PERSISTENT);
    flags.remove(EntityFlags::EVICTABLE);
    assert!(flags.contains(EntityFlags::PERSISTENT));
    assert!(!flags.contains(EntityFlags::EVICTABLE));

    let m1 = MonitorInstanceId(1);
    let m2 = MonitorInstanceId(2);
    let win = WindowInstanceId {
        token: 99,
        generation: 3,
    };
    assert_eq!(SurfaceRef::TaskbarTop(m1).monitor_or(m2), m1);
    assert_eq!(SurfaceRef::WindowTop(win).monitor_or(m2), m2);
    assert_eq!(SurfaceRef::WindowBottom(win).window(), Some(win));

    let mut rng = SplitMix64::from_raw_state(42);
    let ranges = GenomeRanges::default();
    let g = Genome::from_ranges(&ranges, &mut rng);
    assert!((ranges.size_jitter[0]..=ranges.size_jitter[1]).contains(&g.size_mul));
    assert!((ranges.tempo_range[0]..=ranges.tempo_range[1]).contains(&g.tempo_mul));
}
