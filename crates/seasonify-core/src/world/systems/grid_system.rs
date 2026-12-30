use crate::world::entity::{Anchor, ConstructionMotion, EntityInstance, LocomotionState};
use crate::world::gen_arena::{FlatSpatialGrid, GenArena};

use super::system_ctx::SystemTickCtx;

pub fn grid_system(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    grid: &mut FlatSpatialGrid,
) {
    grid.clear();
    append_arena_entities_to_grid(ctx, arena, grid);
}

pub fn append_arena_entities_to_grid(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    grid: &mut FlatSpatialGrid,
) {
    append_matching(ctx, arena, grid, None);
}

pub(crate) fn append_matching(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    grid: &mut FlatSpatialGrid,
    required: Option<crate::world::TagMask>,
) {
    let debris = ctx.registry.tags().lookup("debris:ground");
    for (id, ent) in arena.iter() {
        if required.is_some_and(|mask| !ent.tags.intersects(&mask))
            || (ent.tags.is_empty()
                && ctx
                    .registry
                    .compiled_by_id(ent.def)
                    .is_none_or(|c| c.max_hp.is_none()))
            || !ent.is_targetable()
        {
            continue;
        }
        let dpi_scale = ctx.dpi_scale_for(ent.monitor);
        let mut tags = ent.tags;
        let resting = matches!(ent.loco, LocomotionState::Ballistic { resting: true, .. })
            && ent.life.stage_t >= 6.0;
        if (matches!(ent.anchor, Anchor::Socket { .. })
            || (ent.assembly.motion != ConstructionMotion::None && !resting))
            && let Some(debris) = debris
        {
            tags.remove_tag(debris);
        }
        grid.insert_tagged_entity(id, ent.monitor, ent.kin.pos, ent.kin.vel, tags, dpi_scale);
    }
}
