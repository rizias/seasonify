use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use seasonify_core::{DEFAULT_ARENA_CAPACITY, EntityInstanceId, GenArena};

struct CountingSystemAlloc;

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

#[allow(unsafe_code)]
// SAFETY: `CountingSystemAlloc` transparently delegates every allocation operation to `std::alloc::System` with identical `Layout` and pointer arguments while bumping an atomic counter.
unsafe impl GlobalAlloc for CountingSystemAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::SeqCst);
        // SAFETY: Forwards `layout` unchanged under the caller's `GlobalAlloc::alloc` safety contract.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: Forwards `ptr` and `layout` unchanged under the caller's `GlobalAlloc::dealloc` safety contract.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::SeqCst);
        // SAFETY: Forwards `layout` unchanged under the caller's `GlobalAlloc::alloc_zeroed` safety contract.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::SeqCst);
        // SAFETY: Forwards `ptr`, `layout`, and `new_size` unchanged under the caller's `GlobalAlloc::realloc` safety contract.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingSystemAlloc = CountingSystemAlloc;

#[derive(Debug, Clone, Copy, PartialEq)]
struct PodEntityStub {
    value: u64,
    ttl_sec: f32,
    evictable: bool,
}

fn fill_arena_wave(
    arena: &mut GenArena<PodEntityStub>,
    handles: &mut [Option<EntityInstanceId>; DEFAULT_ARENA_CAPACITY],
    seed_offset: u64,
    ops: &mut usize,
    target_ops: usize,
) -> Result<(), &'static str> {
    for (i, slot_handle) in handles.iter_mut().enumerate() {
        if *ops >= target_ops {
            return Ok(());
        }
        let item = PodEntityStub {
            value: seed_offset + i as u64,
            ttl_sec: ((i * 17) % 100) as f32 * 0.1,
            evictable: i.is_multiple_of(3),
        };
        let Some(id) = arena.insert(item) else {
            return Err("insert into non-full arena unexpectedly returned None");
        };
        *slot_handle = Some(id);
        *ops += 1;
    }
    Ok(())
}

fn exercise_full_arena_ops(
    arena: &mut GenArena<PodEntityStub>,
    handles: &mut [Option<EntityInstanceId>; DEFAULT_ARENA_CAPACITY],
    wave: u64,
    ops: &mut usize,
    target_ops: usize,
) -> Result<(), &'static str> {
    if *ops < target_ops {
        let overflow = arena.insert(PodEntityStub {
            value: 999_999,
            ttl_sec: 1.0,
            evictable: true,
        });
        *ops += 1;
        if overflow.is_some() {
            return Err("insert into full 512-slot arena must return None");
        }
    }

    for idx in 0..DEFAULT_ARENA_CAPACITY {
        if *ops >= target_ops {
            return Ok(());
        }
        step_single_slot_op(arena, handles, idx, wave, ops)?;
    }

    if *ops < target_ops {
        arena.clear();
        *handles = [None; DEFAULT_ARENA_CAPACITY];
        *ops += 1;
    }
    Ok(())
}

fn step_single_slot_op(
    arena: &mut GenArena<PodEntityStub>,
    handles: &mut [Option<EntityInstanceId>; DEFAULT_ARENA_CAPACITY],
    idx: usize,
    wave: u64,
    ops: &mut usize,
) -> Result<(), &'static str> {
    match idx % 4 {
        0 => {
            if let Some(id) = handles[idx] {
                let Some(entry) = arena.get_mut(id) else {
                    return Err("get_mut missed live handle");
                };
                entry.value = entry.value.wrapping_add(1);
                entry.ttl_sec = (entry.ttl_sec - 0.05).max(0.0);
                *ops += 1;
            }
        }
        1 => {
            if let Some(id) = handles[idx] {
                if arena.get(id).is_none() {
                    return Err("get missed live handle");
                }
                *ops += 1;
            }
        }
        2 => {
            if let Some(id) = handles[idx].take() {
                if arena.remove(id).is_none() {
                    return Err("remove missed live handle");
                }
                let replacement = PodEntityStub {
                    value: wave * 10_000 + idx as u64,
                    ttl_sec: 4.5,
                    evictable: idx.is_multiple_of(2),
                };
                handles[idx] = arena.insert(replacement);
                *ops += 2;
            }
        }
        _ => {
            if let Some((evicted_id, _)) =
                arena.evict_one_evictable(|e| e.evictable.then_some(e.ttl_sec))
            {
                for h in handles.iter_mut() {
                    if *h == Some(evicted_id) {
                        *h = arena.insert(PodEntityStub {
                            value: wave * 20_000 + idx as u64,
                            ttl_sec: 9.0,
                            evictable: false,
                        });
                        break;
                    }
                }
                *ops += 2;
            }
        }
    }
    Ok(())
}

#[test]
fn gen_arena_executes_10000_mutations_and_queries_with_zero_heap_allocations() {
    let before_init = ALLOC_COUNT.load(Ordering::SeqCst);
    let mut arena: GenArena<PodEntityStub> = GenArena::with_capacity(DEFAULT_ARENA_CAPACITY);
    let init_allocs = ALLOC_COUNT
        .load(Ordering::SeqCst)
        .saturating_sub(before_init);
    assert_eq!(
        init_allocs, 1,
        "GenArena::with_capacity(512) must allocate its slot slice exactly once"
    );

    let mut handles: [Option<EntityInstanceId>; DEFAULT_ARENA_CAPACITY] =
        [None; DEFAULT_ARENA_CAPACITY];
    let target_ops = 10_000usize;
    let mut ops = 0usize;
    let mut wave = 0u64;
    let mut failure: Option<&'static str> = None;

    ALLOC_COUNT.store(0, Ordering::SeqCst);
    while ops < target_ops {
        if let Err(err) =
            fill_arena_wave(&mut arena, &mut handles, wave * 1_000, &mut ops, target_ops)
        {
            failure = Some(err);
            break;
        }
        if let Err(err) =
            exercise_full_arena_ops(&mut arena, &mut handles, wave, &mut ops, target_ops)
        {
            failure = Some(err);
            break;
        }
        wave += 1;
    }
    let alloc_count = ALLOC_COUNT.load(Ordering::SeqCst);

    if let Some(msg) = failure {
        panic!("{msg}");
    }
    assert!(ops >= target_ops);
    assert_eq!(alloc_count, 0);
}
