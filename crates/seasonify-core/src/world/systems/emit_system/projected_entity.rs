use super::*;

#[derive(Debug, Clone, Copy)]
pub(crate) struct ProjectedEntity {
    pub(super) id: EntityInstanceId,
    pub(super) pos: LocalPointPx,
    pub(super) scale: f32,
    pub(super) growth: Option<f32>,
    pub(super) alpha: f32,
    pub(super) exposure: Option<f32>,
    pub(super) z: i8,
}

pub fn emit_frames(
    ctx: &crate::world::ArenaEmitContext<'_>,
    arena: &GenArena<EntityInstance>,
    out_entities: &mut Vec<EntityVisual>,
) {
    emit_ordered(ctx, arena, out_entities, &mut Vec::new(), &mut Vec::new());
}

pub(crate) fn emit_ordered(
    ctx: &crate::world::ArenaEmitContext<'_>,
    arena: &GenArena<EntityInstance>,
    out: &mut Vec<EntityVisual>,
    order: &mut Vec<ProjectedEntity>,
    pose_pool: &mut Vec<Vec<EvaluatedBone>>,
) {
    project_entities(ctx, arena, order);
    for item in out.iter_mut().rev() {
        if let EntityVisualKind::Rig { pose, .. } = &mut item.visual
            && pose.bones.capacity() != 0
        {
            pose_pool.push(std::mem::take(&mut pose.bones));
        }
    }
    order.sort_unstable_by(|a, b| {
        a.z.cmp(&b.z)
            .then_with(|| a.pos.y.total_cmp(&b.pos.y))
            .then_with(|| a.id.slot.cmp(&b.id.slot))
    });
    let mut count = 0;
    for projection in order.iter() {
        let Some(ent) = arena.get(projection.id) else {
            continue;
        };
        if write_visual(ctx, ent, *projection, out, count, pose_pool).is_some() {
            count += 1;
        }
    }
    out.truncate(count);
}

fn project_entities(
    ctx: &crate::world::ArenaEmitContext<'_>,
    arena: &GenArena<EntityInstance>,
    order: &mut Vec<ProjectedEntity>,
) {
    order.clear();
    let (registry, monitor, monitors) = (ctx.registry, ctx.monitor, ctx.monitors);
    let dpi_scale = monitor_dpi_scale(monitor);
    let global_scale = (f32::from(ctx.scene.creature_scale_pct) / 100.0).clamp(0.8, 1.6);

    for (id, ent) in arena.iter() {
        if !visible_on_ledge(ctx, ent)
            || ent.is_respawning()
            || matches!(
                ent.assembly.motion,
                ConstructionMotion::Attached | ConstructionMotion::Carried
            )
            || (ent.assembly.motion == ConstructionMotion::Building
                && ent.assembly.filled.is_empty())
        {
            continue;
        }
        let emerge = ent.loco.emerge_fraction().unwrap_or(1.0);
        if emerge <= 0.04 {
            continue;
        }
        let Some(compiled) = registry.compiled_by_id(ent.def) else {
            continue;
        };
        let Some(def) = registry.entity_by_id(ent.def) else {
            continue;
        };

        if !can_project(ent, def, monitor) {
            continue;
        }
        let emerge_scale =
            if compiled.rig_id.is_some() && compiled.anim_slots.contains_key(&AnimSlot::Emerge) {
                1.0
            } else {
                emerge.clamp(0.25, 1.0)
            };
        let draw_scale =
            if ent.assembly.motion == ConstructionMotion::None && ent.loco.cut_piece().is_none() {
                global_scale
            } else {
                1.0
            };
        let growth = def.growth_at(ent.life.age_sec);
        let ent_scale = (draw_scale * ent.genome.size_mul * emerge_scale * growth.unwrap_or(1.0))
            .clamp(0.2, 4.0);
        let Some(mut base_pos) = projected_position(monitor, monitors, def, ent, ent_scale) else {
            continue;
        };
        let (alpha, exposure) = transition_progress(ent, def);
        if let Some(visible) = exposure {
            base_pos.y += (1.0 - visible) * def.size_dip[1] * ent_scale * dpi_scale;
        }

        let pos = match &def.visual {
            VisualAssetRef::SpriteSheet {
                frame_w_px,
                frame_h_px,
                pivot_px,
                ..
            } => compute_sprite_pivot_pos(
                base_pos,
                *frame_w_px,
                *frame_h_px,
                *pivot_px,
                dpi_scale * ent_scale,
                ent.kin.facing_right,
            ),
            VisualAssetRef::ProceduralRig { .. } => base_pos,
        };
        order.push(ProjectedEntity {
            id,
            pos,
            scale: ent_scale,
            growth,
            alpha,
            exposure,
            z: compiled.z_layer,
        });
    }
}

fn transition_progress(ent: &EntityInstance, def: &EntityDef) -> (f32, Option<f32>) {
    use super::super::spawn_system::{FADE_SEC, RETURN_SEC};
    let mut entered = ent.life.age_sec as f32;
    let mut alpha = 1.0;
    let mut covered = matches!(def.spawn.enter, SpawnTransition::FromCover { .. });
    if ent.flags.contains(EntityFlags::EXITING) {
        let duration = if matches!(def.spawn.exit, SpawnTransition::FromParent) {
            RETURN_SEC
        } else {
            FADE_SEC
        };
        let remaining = ent.life.ttl.unwrap_or_default().clamp(0.0, duration);
        entered -= duration - remaining;
        alpha = remaining / duration;
        covered = ent.flags.contains(EntityFlags::SINKING);
    }
    if matches!(
        def.spawn.enter,
        SpawnTransition::Dissolve | SpawnTransition::FromCover { .. }
    ) {
        alpha *= (entered / FADE_SEC).clamp(0.0, 1.0);
    }
    (alpha, covered.then_some(alpha))
}

fn refresh_visual_kind(
    dst: &mut EntityVisual,
    ent: &EntityInstance,
    compiled: &crate::world::CompiledEntityDef,
    def: &EntityDef,
    ctx: &crate::world::ArenaEmitContext<'_>,
    extras: EmitExtras,
) -> Option<()> {
    let registry = ctx.registry;
    let theme = ctx.scene.theme;
    if let EntityVisualKind::Rig { rig, palette, pose } = &mut dst.visual
        && Arc::ptr_eq(&dst.entity_id, &compiled.appearance.catalog_id)
        && ent.assembly.motion != ConstructionMotion::Building
    {
        let current = compiled.appearance.resolve(ent.life.stage, theme);
        if !Arc::ptr_eq(palette, current) {
            *palette = current.clone();
        }
        *pose = entity_pose(ent, rig, extras.bones, registry, compiled);
    } else {
        dst.visual = build_entity_visual(ent, compiled, def, registry, theme, extras)?;
        dst.entity_id = compiled.appearance.catalog_id.clone();
    }
    Some(())
}

fn copy_visual_meta(
    dst: &mut EntityVisual,
    ent: &EntityInstance,
    compiled: &crate::world::CompiledEntityDef,
    projection: ProjectedEntity,
    state: EntityVisualState,
    pos: LocalPointPx,
    rotation_rad: f32,
) {
    dst.id = projection.id;
    dst.def = ent.def;
    dst.stage = ent.life.stage;
    dst.tags = ent.tags;
    dst.alpha = projection.alpha;
    dst.state = state;
    dst.category = compiled.category;
    dst.pos = pos;
    dst.facing_right = ent.kin.facing_right;
    dst.scale = projection.scale;
    dst.rotation_rad = rotation_rad;
    dst.z_layer = compiled.z_layer;
}

fn write_visual(
    ctx: &crate::world::ArenaEmitContext<'_>,
    ent: &EntityInstance,
    projection: ProjectedEntity,
    out: &mut Vec<EntityVisual>,
    index: usize,
    pose_pool: &mut Vec<Vec<EvaluatedBone>>,
) -> Option<()> {
    let registry = ctx.registry;
    let compiled = registry.compiled_by_id(ent.def)?;
    let def = registry.entity_by_id(ent.def)?;
    let mut state = visual_state(ent, compiled, projection.growth, registry);
    state.emerge_frac = projection.exposure.or(state.emerge_frac);
    let delivery_attachment = match ent.loco {
        LocomotionState::Perching(m) => m.attachment(registry).cloned(),
        _ => None,
    };
    let has_delivery = delivery_attachment.is_some();
    let attachment = delivery_attachment.or_else(|| {
        ent.worn_def
            .and_then(|def_id| registry.compiled_by_id(def_id)?.equip_label.clone())
    });
    let bones = match def.visual {
        VisualAssetRef::ProceduralRig { .. } => pose_pool.pop().unwrap_or_default(),
        VisualAssetRef::SpriteSheet { .. } => Vec::new(),
    };
    let (lift_y, squash, tilt_rad) =
        percher_sprite_plastics(ent, def, projection.scale, monitor_dpi_scale(ctx.monitor));
    let mut pos = projection.pos;
    pos.y -= lift_y;
    let rotation_rad = ent.kin.rotation_rad + tilt_rad;
    let extras = EmitExtras {
        bones,
        squash,
        has_delivery,
    };
    if let Some(dst) = out.get_mut(index) {
        refresh_visual_kind(dst, ent, compiled, def, ctx, extras)?;
        dst.attachment = attachment;
        copy_visual_meta(dst, ent, compiled, projection, state, pos, rotation_rad);
    } else {
        let visual = build_entity_visual(ent, compiled, def, registry, ctx.scene.theme, extras)?;
        out.push(EntityVisual {
            id: projection.id,
            def: ent.def,
            stage: ent.life.stage,
            tags: ent.tags,
            alpha: projection.alpha,
            state,
            entity_id: compiled.appearance.catalog_id.clone(),
            attachment,
            category: compiled.category,
            pos,
            facing_right: ent.kin.facing_right,
            scale: projection.scale,
            rotation_rad,
            z_layer: compiled.z_layer,
            visual,
        });
    }
    Some(())
}

fn visual_state(
    ent: &EntityInstance,
    compiled: &crate::world::CompiledEntityDef,
    growth: Option<f32>,
    registry: &ContentRegistry,
) -> EntityVisualState {
    if ent.assembly.motion == ConstructionMotion::Building {
        let count = ent.assembly.filled.count() as u16;
        let interaction = compiled
            .anim_slots
            .get(&AnimSlot::Interact)
            .filter(|_| ent.assembly_wave() > 0.0)
            .and_then(|id| registry.clip(*id))
            .and_then(|clip| clip.pose_tag.clone())
            .map(crate::render::PoseLabel::Shared);
        let label = if compiled
            .blueprint_id
            .and_then(|id| registry.blueprint(id))
            .is_some_and(|bp| bp.parts.len() == usize::from(count))
        {
            "complete"
        } else {
            "building"
        };
        return EntityVisualState {
            pose_tag: Some(interaction.unwrap_or_else(|| label.into())),
            part_count: Some(count),
            ..Default::default()
        };
    }
    let pose_tag = match ent.loco {
        LocomotionState::Perching(m) => Some(m.pose_tag().into()),
        LocomotionState::Ballistic { resting, .. } | LocomotionState::Retained { resting, .. } => {
            Some(if resting { "resting" } else { "falling" }.into())
        }
        _ => registry
            .clip(ent.anim.clip)
            .and_then(|c| c.pose_tag.clone())
            .map(crate::render::PoseLabel::Shared),
    };
    let airborne = match ent.loco {
        LocomotionState::Perching(_) => matches!(pose_tag.as_deref(), Some("flying" | "hopping")),
        LocomotionState::Ballistic { resting, .. } | LocomotionState::Retained { resting, .. } => {
            !resting
        }
        LocomotionState::FreeFlying { .. } | LocomotionState::PerchingFlight { .. } => true,
        LocomotionState::Hopping { airborne, .. } => airborne,
        _ => false,
    };
    EntityVisualState {
        pose_tag,
        airborne,
        motion_slot: matches!(ent.loco, LocomotionState::Hopping { .. }).then_some(ent.anim.slot),
        emerge_frac: ent.loco.emerge_fraction().or(growth),
        charges: (compiled.max_charges > 0).then_some(ent.life.charges),
        part_count: None,
    }
}

fn can_project(ent: &EntityInstance, def: &EntityDef, monitor: &MonitorState) -> bool {
    ent.monitor == monitor.id
        || matches!(ent.loco, LocomotionState::Perching(_))
        || matches!(
            def.locomotion,
            crate::world::LocomotionSpec::Walker {
                cross_monitors: true,
                ..
            }
        ) && (matches!(def.spawn.enter, SpawnTransition::OffscreenEdge)
            || matches!(def.spawn.exit, SpawnTransition::OffscreenEdge))
        || matches!(
            def.locomotion,
            crate::world::LocomotionSpec::Wheeled {
                cross_monitors: true,
                ..
            }
        )
}

fn visible_on_ledge(ctx: &crate::world::ArenaEmitContext<'_>, ent: &EntityInstance) -> bool {
    if ent.assembly.motion == ConstructionMotion::None {
        return true;
    }
    let crate::world::Anchor::Surface {
        surface: crate::world::SurfaceRef::WindowTop(window),
        ..
    } = ent.anchor
    else {
        return true;
    };
    let x = ctx.monitor.bounds.left as f32 + ent.kin.pos[0];
    ctx.visible_ledges.iter().any(|ledge| {
        ledge.monitor == ent.monitor
            && ledge.surface == crate::SurfaceKey::Window { id: window }
            && x >= ledge.x_start as f32
            && x <= ledge.x_end as f32
    })
}
