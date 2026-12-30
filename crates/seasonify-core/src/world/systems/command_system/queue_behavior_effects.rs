use super::*;

pub(crate) fn queue_behavior_effects(
    ctx: &SystemTickCtx<'_>,
    origin: &EffectEmitOrigin,
    effects_list: &[BehaviorEffect],
    grid: &FlatSpatialGrid,
    queues: &mut EffectQueues<'_>,
    self_tag_delta: &mut (TagMask, TagMask),
) {
    let commands = &mut *queues.commands;
    let s = ctx.dpi_scale_for(origin.monitor);
    let dir = if origin.facing_right { 1.0 } else { -1.0 };

    for eff in effects_list {
        match eff {
            BehaviorEffect::VisualWaveArc { color_hex, rings } => {
                queue_visual_wave_effect(origin, color_hex, *rings, s, commands);
            }
            BehaviorEffect::EmitParticles {
                particle,
                count,
                speed_dip_s,
                color_hex,
            } => emit_particles_effect(
                ctx,
                origin,
                (particle, *count, *speed_dip_s, color_hex.as_deref()),
                queues.topology,
                queues.particles,
            ),
            BehaviorEffect::SpawnChild {
                entity,
                offset_dip,
                velocity_dip_s,
                count,
            } => queue_spawn_child_effect(
                ctx,
                origin,
                entity,
                *offset_dip,
                *velocity_dip_s,
                *count,
                commands,
            ),
            BehaviorEffect::DropPhysicalProp { prop_tag } => queue_spawn_child_effect(
                ctx,
                origin,
                prop_tag,
                [0.0, -14.0],
                [24.0, -38.0],
                1,
                commands,
            ),
            BehaviorEffect::ImpulseTarget { impulse } => {
                queue_target_impulse_effect(origin, impulse, dir, s, commands);
            }
            BehaviorEffect::ModifySurfaceMedium {
                medium,
                delta_dip,
                radius_dip,
            } => {
                queue_modify_medium_effect(
                    ctx,
                    origin,
                    (medium, *delta_dip, *radius_dip),
                    commands,
                );
            }
            other => queue_extended_effect(ctx, origin, other, grid, commands, self_tag_delta),
        }
    }
}

fn queue_visual_wave_effect(
    origin: &EffectEmitOrigin,
    color_hex: &str,
    rings: u8,
    dpi_scale: f32,
    commands: &mut WorldCommandBuffer,
) {
    let [r, g, b] = parse_hex_rgb(color_hex).unwrap_or([255, 224, 102]);
    let _ = commands.push_for(
        origin.monitor,
        WorldCommand::VisualWave {
            source: Some(origin.self_id),
            monitor: origin.monitor,
            pos: [origin.pos[0], origin.pos[1] - 12.0 * dpi_scale],
            facing_right: origin.facing_right,
            color_rgba: [r, g, b, 230],
            rings,
        },
    );
}

fn emit_particles_effect(
    ctx: &SystemTickCtx<'_>,
    origin: &EffectEmitOrigin,
    (particle, count, speed_dip_s, color_hex): (&str, u8, f32, Option<&str>),
    topology: &TopologyState,
    particles: &mut crate::world::ArenaStepOutput,
) {
    let Some(pid) = ctx.registry.particle_id_for(particle) else {
        return;
    };
    let rgba = color_hex
        .and_then(parse_hex_rgb)
        .map(|[r, g, b]| [r, g, b, 235]);
    emit_single_burst(
        ctx,
        topology,
        ParticleBurstEvent {
            monitor: origin.monitor,
            particle_id: pid.0,
            pos: origin.pos,
            speed_dip_s,
            count,
            color_rgba: rgba,
        },
        particles,
    );
}

fn queue_modify_medium_effect(
    ctx: &SystemTickCtx<'_>,
    origin: &EffectEmitOrigin,
    (medium, delta_dip, radius_dip): (&str, f32, f32),
    commands: &mut WorldCommandBuffer,
) {
    let Some(mid) = ctx.registry.medium_id_for(medium) else {
        return;
    };
    let (surf, center_x) = match origin.anchor {
        Anchor::Surface {
            surface: surface @ SurfaceRef::WindowTop(_),
            offset_x,
        } => (surface, offset_x),
        Anchor::Surface { surface, .. } => (surface, origin.pos[0]),
        _ => (SurfaceRef::TaskbarTop(origin.monitor), origin.pos[0]),
    };
    let _ = commands.push_for(
        origin.monitor,
        WorldCommand::ModifyCover {
            source: Some(origin.self_id),
            surface: surf,
            medium_id: mid,
            center_x,
            change: crate::world::entity::CoverChange::Add(delta_dip),
            radius_dip,
        },
    );
}

fn queue_spawn_child_effect(
    ctx: &SystemTickCtx<'_>,
    origin: &EffectEmitOrigin,
    entity_name: &str,
    offset_dip: [f32; 2],
    velocity_dip_s: [f32; 2],
    count: u8,
    commands: &mut WorldCommandBuffer,
) {
    let Some(child_def) = ctx.registry.def_id_for(entity_name) else {
        return;
    };
    let s = ctx.dpi_scale_for(origin.monitor);
    let dir = if origin.facing_right { 1.0 } else { -1.0 };
    let n = count.clamp(1, 16);
    for idx in 0..n {
        let spread = (f32::from(idx) - f32::from(n - 1) * 0.5) * 6.0 * s;
        let pos = [
            origin.pos[0] + dir * offset_dip[0] * s + spread,
            origin.pos[1] + offset_dip[1] * s,
        ];
        let vel = [dir * velocity_dip_s[0] * s, velocity_dip_s[1] * s];
        let _ = commands.push_for(
            origin.monitor,
            WorldCommand::SpawnChild {
                blueprint_slot: None,
                source: Some(origin.self_id),
                def: child_def,
                monitor: origin.monitor,
                pos,
                vel,
            },
        );
    }
}

fn queue_target_impulse_effect(
    origin: &EffectEmitOrigin,
    impulse: &TargetImpulse,
    dir: f32,
    dpi_scale: f32,
    commands: &mut WorldCommandBuffer,
) {
    let Some(target) = origin.target else {
        return;
    };
    let cmd = match impulse {
        TargetImpulse::DespawnConsumed => WorldCommand::Despawn {
            source: Some(origin.self_id),
            target,
        },
        TargetImpulse::Startle => WorldCommand::Startle {
            source: Some(origin.self_id),
            target,
        },
        TargetImpulse::Shake { intensity } => WorldCommand::Shake {
            source: Some(origin.self_id),
            target,
            intensity: *intensity,
        },
        TargetImpulse::Push { dip_s } => WorldCommand::Impulse {
            source: Some(origin.self_id),
            target,
            delta_vel: [dir * *dip_s * dpi_scale, -0.3 * dip_s.abs() * dpi_scale],
        },
    };
    let _ = commands.push_for(origin.monitor, cmd);
}

fn queue_set_stage_effect(
    ctx: &SystemTickCtx<'_>,
    origin: &EffectEmitOrigin,
    stage: &str,
    commands: &mut WorldCommandBuffer,
) {
    if let Some(def) = ctx.registry.entity_by_id(origin.def_id)
        && let Some(lc) = &def.lifecycle
        && let Some(idx) = lc
            .stages
            .iter()
            .position(|s| s.id == stage)
            .and_then(|i| u8::try_from(i).ok())
    {
        commands.push_for(
            origin.monitor,
            WorldCommand::SetStage {
                source: origin.self_id,
                stage: idx,
            },
        );
    }
}

fn insert_named_tags(ctx: &SystemTickCtx<'_>, tags: &[String], mask: &mut TagMask) {
    for tag in tags {
        if let Some(tid) = ctx.registry.tags().lookup(tag) {
            mask.insert_tag(tid);
        }
    }
}

fn queue_detach_parts_effect(
    ctx: &SystemTickCtx<'_>,
    origin: &EffectEmitOrigin,
    part_ids: &[String],
    all: bool,
    impulse_dip_s: f32,
    commands: &mut WorldCommandBuffer,
) {
    visit_detach_parts(
        ctx,
        origin,
        part_ids,
        all,
        impulse_dip_s,
        |part_index, impulse| {
            commands.push_for(
                origin.monitor,
                WorldCommand::DetachPart {
                    source: Some(origin.self_id),
                    host: origin.target.unwrap_or(origin.self_id),
                    part_index,
                    impulse,
                    cascade: true,
                },
            );
        },
    );
}

fn queue_extended_effect(
    ctx: &SystemTickCtx<'_>,
    origin: &EffectEmitOrigin,
    eff: &BehaviorEffect,
    grid: &FlatSpatialGrid,
    commands: &mut WorldCommandBuffer,
    self_tag_delta: &mut (TagMask, TagMask),
) {
    match eff {
        BehaviorEffect::Damage {
            amount,
            radius_dip,
            target_tags,
        } => queue_radial_health_cmd(
            ctx,
            origin,
            (*amount, *radius_dip, true),
            target_tags,
            grid,
            commands,
        ),
        BehaviorEffect::Heal {
            amount,
            radius_dip,
            target_tags,
        } => queue_radial_health_cmd(
            ctx,
            origin,
            (*amount, *radius_dip, false),
            target_tags,
            grid,
            commands,
        ),
        BehaviorEffect::DetachParts {
            part_ids,
            all,
            impulse_dip_s,
        } => queue_detach_parts_effect(ctx, origin, part_ids, *all, *impulse_dip_s, commands),
        BehaviorEffect::SetStage { stage } => queue_set_stage_effect(ctx, origin, stage, commands),
        BehaviorEffect::AddTags { tags, .. } => insert_named_tags(ctx, tags, &mut self_tag_delta.0),
        BehaviorEffect::RemoveTags { tags, .. } => {
            insert_named_tags(ctx, tags, &mut self_tag_delta.1);
        }
        BehaviorEffect::CutDecor { radius_dip } => {
            let _ = commands.push_for(
                origin.monitor,
                WorldCommand::CutDecor {
                    source: Some(origin.self_id),
                    monitor: origin.monitor,
                    pos: origin.pos,
                    radius_dip: *radius_dip,
                },
            );
        }
        _ => {}
    }
}

pub(crate) fn visit_detach_parts(
    ctx: &SystemTickCtx<'_>,
    origin: &EffectEmitOrigin,
    part_ids: &[String],
    all: bool,
    impulse_dip_s: f32,
    mut emit: impl FnMut(Option<u8>, [f32; 2]),
) {
    let impulse = [0.0, -impulse_dip_s * ctx.dpi_scale_for(origin.monitor)];
    if all || part_ids.is_empty() {
        emit(None, impulse);
        return;
    }
    let Some(bp) = ctx
        .registry
        .compiled_by_id(origin.contact_def.unwrap_or(origin.def_id))
        .and_then(|c| c.blueprint_id)
        .and_then(|bid| ctx.registry.blueprint(bid))
    else {
        return;
    };
    for pid in part_ids {
        if let Some(pidx) = bp
            .parts
            .iter()
            .position(|p| p.id == *pid)
            .and_then(|i| u8::try_from(i).ok())
        {
            emit(Some(pidx), impulse);
        }
    }
}
