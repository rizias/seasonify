use super::*;

pub(super) fn queue_radial_health_cmd(
    ctx: &SystemTickCtx<'_>,
    origin: &EffectEmitOrigin,
    (amount, radius_dip, is_damage): (f32, f32, bool),
    target_tags: &[String],
    grid: &FlatSpatialGrid,
    commands: &mut WorldCommandBuffer,
) {
    let mask = ctx.registry.tags().mask(target_tags);
    let mut queue = |target| {
        let source = Some(origin.self_id);
        let cmd = if is_damage {
            WorldCommand::Damage {
                source,
                target,
                amount,
            }
        } else {
            WorldCommand::Heal {
                source,
                target,
                amount,
            }
        };
        commands.push_for(origin.monitor, cmd);
    };
    let direct = origin.projectile_owner.and(origin.target);
    if direct.is_some() || (radius_dip == 0.0 && origin.projectile_owner.is_none()) {
        let target = origin.target.unwrap_or(origin.self_id);
        let matches = target_tags.is_empty()
            || if target == origin.self_id {
                mask.intersects(&origin.tags)
            } else {
                grid.tags_of(target)
                    .is_some_and(|tags| mask.intersects(&tags))
            };
        if matches {
            queue(target);
        }
    }
    if radius_dip == 0.0 {
        return;
    }
    let dpi_scale = ctx.dpi_scale_for(origin.monitor);
    let query = SpatialMaskQuery {
        monitor: origin.monitor,
        origin_px: crate::geometry::LocalPointPx {
            x: origin.pos[0],
            y: origin.pos[1],
        },
        radius_dip,
        mask,
        dpi_scale,
        exclude: is_damage.then_some(origin.self_id),
    };
    let radius_px = radius_dip * dpi_scale;
    let owner = origin.projectile_owner.unwrap_or(ProjectileOwner {
        source: Some(origin.self_id),
        teams: ctx.registry.tags().teams(origin.tags),
    });
    grid.for_each_mask_candidate(&query, |entry| {
        if direct != Some(entry.id)
            && (!is_damage || owner.may_hit(entry.id, entry.tags))
            && (entry.x_px - origin.pos[0]).hypot(entry.y_px - origin.pos[1]) <= radius_px
        {
            queue(entry.id);
        }
    });
}

pub fn apply_local_self_deltas(ent: &mut EntityInstance, tag_delta: (TagMask, TagMask)) {
    if !tag_delta.0.is_empty() || !tag_delta.1.is_empty() {
        ent.tags = apply_stage_tag_delta(ent.tags, tag_delta.0, tag_delta.1);
    }
}
