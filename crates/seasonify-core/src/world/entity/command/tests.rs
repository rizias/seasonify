use super::*;

fn dummy_id(slot: u32) -> EntityInstanceId {
    EntityInstanceId {
        slot,
        generation: 1,
    }
}

#[test]
fn world_command_fits_within_128_bytes_pod_budget_and_reports_endpoints() {
    let size = std::mem::size_of::<WorldCommand>();
    assert!(
        size <= 128,
        "WorldCommand size ({size} bytes) exceeds 128-byte POD budget"
    );

    let src = dummy_id(2);
    let dst = dummy_id(9);
    let dmg = WorldCommand::Damage {
        source: Some(src),
        target: dst,
        amount: 5.0,
    };
    assert_eq!(dmg.source(), Some(src));
    assert_eq!(dmg.target_entity(), Some(dst));

    let wave = WorldCommand::VisualWave {
        source: Some(src),
        monitor: MonitorInstanceId(1),
        pos: [10.0, 20.0],
        facing_right: true,
        color_rgba: [255, 240, 200, 255],
        rings: 3,
    };
    assert_eq!(wave.source(), Some(src));
    assert_eq!(wave.target_entity(), None);
}

fn sample_startle(src: u32, dst: u32) -> WorldCommand {
    WorldCommand::Startle {
        source: Some(dummy_id(src)),
        target: dummy_id(dst),
    }
}

#[test]
fn command_buffer_allocates_4x_arena_capacity_and_sorts_deterministically() {
    let mut buf = WorldCommandBuffer::with_arena_capacity(8);
    assert_eq!((buf.max_commands(), buf.capacity()), (32, 32));
    let ptr_before = buf.active.as_ptr();

    let c_slot12 = sample_startle(12, 1);
    let c_slot3_first = WorldCommand::Heal {
        source: Some(dummy_id(3)),
        target: dummy_id(2),
        amount: 4.0,
    };
    let c_slot3_second = WorldCommand::Despawn {
        source: Some(dummy_id(3)),
        target: dummy_id(4),
    };
    let c_slot0 = sample_startle(0, 5);

    assert!(buf.push(12, c_slot12) && buf.push(3, c_slot3_first));
    assert!(buf.push(3, c_slot3_second) && buf.push(0, c_slot0));

    let drained: Vec<QueuedWorldCommand> = buf.drain_sorted().collect();
    let slots: Vec<u32> = drained.iter().map(|q| q.source_slot).collect();
    assert_eq!(slots, vec![0, 3, 3, 12]);
    assert!(drained[1].seq < drained[2].seq);
    assert_eq!(
        (drained[1].cmd, drained[2].cmd),
        (c_slot3_first, c_slot3_second)
    );
    assert_eq!((buf.capacity(), buf.active.as_ptr()), (32, ptr_before));
}

#[test]
fn command_buffer_overflow_never_reallocates_and_counts_deferred() {
    let mut buf = WorldCommandBuffer::with_arena_capacity(2);
    let ptrs = (buf.active.as_ptr(), buf.deferred.as_ptr());

    for i in 0..8u32 {
        assert!(buf.push(8 - i, sample_startle(i, i + 10)));
    }
    for i in 0..11u32 {
        assert!(!buf.push(i, sample_startle(i, 100 + i)));
    }

    assert_eq!((buf.capacity(), buf.deferred.capacity()), (8, 16));
    assert_eq!((buf.active.as_ptr(), buf.deferred.as_ptr()), ptrs);
    assert_eq!(
        (
            buf.deferred_count(),
            buf.pending_deferred_len(),
            buf.dropped_overflow_count()
        ),
        (11, 11, 0)
    );
    assert_eq!(buf.drain_sorted().count(), 8);
    buf.begin_tick();
    assert_eq!(buf.deferred_count(), 3);
    for (i, item) in buf.drain_sorted().enumerate() {
        assert_eq!(item.cmd, sample_startle(i as u32, 100 + i as u32));
    }
    buf.begin_tick();
    assert_eq!(buf.deferred_count(), 0);
    assert_eq!(
        buf.drain_sorted().map(|q| q.cmd).collect::<Vec<_>>(),
        (8..11)
            .map(|i| sample_startle(i, 100 + i))
            .collect::<Vec<_>>()
    );
}

#[test]
fn particle_backlogs_promote_independently_after_clone_and_resize() {
    let burst = |monitor, x| WorldCommand::EmitParticles {
        source: None,
        monitor: MonitorInstanceId(monitor),
        particle_id: 0,
        pos: [x, 0.0],
        speed_dip_s: 30.0,
        count: 1,
        color_rgba: None,
    };
    let mut buf = WorldCommandBuffer::with_arena_capacity(16);
    for i in 0..192 {
        assert_eq!(buf.push(0, burst(1, i as f32)), i < 64);
    }
    for i in 0..65 {
        assert_eq!(buf.push(1, burst(2, i as f32)), i < 64);
    }
    assert_eq!(buf.dropped_overflow_count(), 0);
    let mut copy = buf.clone();
    copy.resize_for_arena_capacity(24);
    for (queue, promoted) in [(&mut buf, 64), (&mut copy, 96)] {
        assert_eq!(queue.drain_sorted().count(), 128);
        queue.begin_tick();
        let batch: Vec<_> = queue.drain_sorted().map(|q| q.cmd).collect();
        assert_eq!(batch.len(), promoted + 1);
        assert_eq!(batch[0], burst(1, 64.0));
        assert_eq!(batch[promoted], burst(2, 64.0));
        assert_eq!(queue.pending_deferred_len(), 128 - promoted);
    }
}

#[test]
fn saturated_backlog_counts_dropped_commands_separately() {
    let mut buf = WorldCommandBuffer::with_arena_capacity(2);
    let ptrs = (buf.active.as_ptr(), buf.deferred.as_ptr());
    for i in 0..27 {
        buf.push(i, sample_startle(i, i + 1));
    }
    assert_eq!(buf.deferred_count() as usize, buf.pending_deferred_len());
    assert_eq!(
        (buf.deferred_count(), buf.dropped_overflow_count()),
        (16, 3)
    );
    assert_eq!((buf.active.as_ptr(), buf.deferred.as_ptr()), ptrs);
}

#[test]
fn cleanup_overflow_precedes_a_full_ordinary_backlog_even_in_cloned_worlds() {
    let mut buf = WorldCommandBuffer::with_arena_capacity(2).clone();
    let storage = (buf.active.as_ptr(), buf.cleanup.as_ptr());
    for i in 0..24 {
        buf.push(i, sample_startle(i, i + 1));
    }
    let guest = dummy_id(0);
    let commands = [
        WorldCommand::ReleaseSocket {
            guest,
            host: dummy_id(1),
            socket: 0,
        },
        WorldCommand::Drop {
            carrier: guest,
            release_vel: [0.0; 2],
        },
        WorldCommand::Despawn {
            source: Some(guest),
            target: guest,
        },
    ];
    for cmd in commands {
        assert!(!buf.push(guest.slot, cmd));
    }
    assert_eq!(
        (buf.deferred_count(), buf.dropped_overflow_count()),
        (19, 0)
    );
    assert_eq!(buf.drain_sorted().count(), 8);
    buf.begin_tick();
    let batch: Vec<_> = buf.drain_sorted().map(|q| q.cmd).collect();
    assert_eq!(&batch[..3], &commands);
    assert_eq!(buf.deferred_count(), 11);
    assert_eq!(storage, (buf.active.as_ptr(), buf.cleanup.as_ptr()));
}

#[test]
fn resize_relocates_every_pending_endpoint_and_drops_evicted_references() {
    let mut buf = WorldCommandBuffer::with_arena_capacity(1);
    let commands = |source, host, part| {
        [
            WorldCommand::SpawnChild {
                source: Some(source),
                blueprint_slot: None,
                def: EntityDefId(4),
                monitor: MonitorInstanceId(8),
                pos: [1.0; 2],
                vel: [0.0; 2],
            },
            WorldCommand::PickUp {
                carrier: source,
                target: part,
                socket: 2,
            },
            WorldCommand::Startle {
                source: None,
                target: host,
            },
            WorldCommand::Despawn {
                source: Some(source),
                target: host,
            },
            WorldCommand::DeliverPart {
                source: Some(source),
                host,
                part_entity: part,
                part_index: 3,
            },
            WorldCommand::OccupySocket {
                guest: source,
                host,
                socket: 2,
            },
        ]
    };
    let before = commands(dummy_id(30), dummy_id(28), dummy_id(24));
    for cmd in before {
        buf.push(30, cmd);
    }
    for cmd in [
        sample_startle(30, 0),
        sample_startle(0, 30),
        WorldCommand::DeliverPart {
            source: Some(dummy_id(30)),
            host: dummy_id(28),
            part_entity: dummy_id(0),
            part_index: 3,
        },
    ] {
        buf.push(30, cmd);
    }
    let moved = |slot| EntityInstanceId {
        slot,
        generation: 7,
    };
    buf.resize_remapped(16, |id| id.slot.checked_sub(16).map(moved));
    buf.begin_tick();
    let actual: Vec<_> = buf.drain_sorted().collect();
    let expected = commands(moved(14), moved(12), moved(8));
    assert_eq!(actual.len(), expected.len());
    for cmd in expected {
        assert!(
            actual.iter().any(|entry| entry.cmd == cmd
                && entry.source_slot == cmd.source().map_or(30, |id| id.slot))
        );
    }
}

#[test]
fn resize_keeps_health_commands_only_if_their_target_survives() {
    let source = Some(dummy_id(10));
    let target = dummy_id(11);
    let moved = dummy_id(3);
    for cmd in [
        WorldCommand::Damage {
            source,
            target,
            amount: 4.0,
        },
        WorldCommand::Heal {
            source,
            target,
            amount: 2.0,
        },
    ] {
        let remapped = cmd.remapped(&|id| (id == target).then_some(moved));
        assert_eq!(
            remapped.map(|c| (c.source(), c.target_entity())),
            Some((None, Some(moved)))
        );
        assert_eq!(
            cmd.remapped(&|id| (Some(id) == source).then_some(moved)),
            None
        );
    }
}

#[test]
fn shrinking_a_saturated_queue_keeps_relocated_socket_and_carry_cleanup() {
    let mut buf = WorldCommandBuffer::with_arena_capacity(32);
    for i in 0..buf.max_commands() * 3 {
        buf.push(16, sample_startle(16, 16 + (i % 16) as u32));
    }
    let guest = dummy_id(28);
    let host = dummy_id(24);
    buf.push(
        guest.slot,
        WorldCommand::ReleaseSocket {
            guest,
            host,
            socket: 3,
        },
    );
    buf.push(
        guest.slot,
        WorldCommand::Drop {
            carrier: guest,
            release_vel: [1.0, 2.0],
        },
    );
    let pending = buf.pending_deferred_len();
    buf.finish_batch();
    buf.resize_remapped(16, |id| Some(dummy_id(id.slot - 16)));
    buf.begin_tick();
    assert_eq!(buf.len() + buf.pending_deferred_len(), pending);
    let mut batch = buf.drain_sorted().filter(|item| item.cmd.is_cleanup());
    assert_eq!(
        batch.next().map(|q| q.cmd),
        Some(WorldCommand::ReleaseSocket {
            guest: dummy_id(12),
            host: dummy_id(8),
            socket: 3,
        })
    );
    assert_eq!(
        batch.next().map(|q| q.cmd),
        Some(WorldCommand::Drop {
            carrier: dummy_id(12),
            release_vel: [1.0, 2.0],
        })
    );
}

#[test]
fn command_buffer_promotes_deferred_on_begin_tick_and_resizes_between_ticks() {
    let mut buf = WorldCommandBuffer::with_arena_capacity(2);
    let active_ptr = buf.active.as_ptr();
    for i in 0..12u32 {
        let _ = buf.push(i, sample_startle(i, i + 20));
    }

    assert_eq!(buf.drain_sorted().count(), 8);
    assert_eq!(buf.deferred_count(), 4);

    buf.begin_tick();
    assert_eq!(
        (buf.len(), buf.pending_deferred_len(), buf.deferred_count()),
        (4, 0, 0)
    );
    assert_eq!(buf.active.as_ptr(), active_ptr);
    assert_eq!(buf.drain_sorted().count(), 4);

    buf.resize_for_arena_capacity(4);
    assert_eq!(buf.capacity(), 16);
}
