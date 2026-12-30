use super::*;

pub(super) fn drop_carried(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    carrier: EntityInstanceId,
    guest: EntityInstanceId,
    dock: Option<(EntityInstanceId, u8, SocketKind)>,
) -> bool {
    let Some((owner, passenger)) = arena.get(carrier).zip(arena.get(guest)) else {
        return false;
    };
    let Some((source, grip)) = passenger.carried_by else {
        return false;
    };
    if source != carrier
        || owner.carry != Some(guest)
        || owner.life.hp <= 0.0
        || passenger.life.hp <= 0.0
    {
        return false;
    }
    let (monitor, pos, anchor, tags) = (owner.monitor, owner.kin.pos, owner.anchor, passenger.tags);
    let destination = if let Some((host, socket, kind)) = dock {
        if host == carrier
            || would_cycle(arena, guest, host)
            || !arena.get(host).is_some_and(EntityInstance::is_live_target)
        {
            return false;
        }
        let Some(facing) = claim_socket(ctx, arena, host, socket, kind, tags) else {
            return false;
        };
        Some((host, socket, facing))
    } else {
        None
    };
    if let Some(owner) = arena.get_mut(carrier) {
        owner.carry = None;
    }
    decrement_host_socket(arena, carrier, grip);
    if let Some((host, socket, facing)) = destination {
        if let Some(ent) = arena.get_mut(guest) {
            ent.carried_by = None;
            ent.tags.remove_tag(crate::world::TagInterner::CARRIED);
            ent.assembly.motion = ConstructionMotion::None;
        }
        dock_guest(ctx, arena, guest, host, socket, facing);
    } else if let Some(ent) = arena.get_mut(guest) {
        ent.release_passenger(monitor, pos, [0.0; 2]);
        if matches!(anchor, Anchor::Surface { .. })
            && let Some(c) = ctx.registry.compiled_by_id(ent.def)
            && matches!(
                c.locomotion,
                LocomotionSpec::Walker { .. }
                    | LocomotionSpec::Hopper { .. }
                    | LocomotionSpec::Crawler { .. }
                    | LocomotionSpec::Wheeled { .. }
            )
        {
            let mut facing = ent.kin.facing_right;
            ent.loco = super::super::system_ctx::initial_locomotion_state(
                &c.locomotion,
                &mut ent.rng,
                &mut facing,
            );
            ent.anchor = anchor;
            ent.kin.grounded = true;
        }
    }
    true
}

pub(super) fn apply_drop(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    carrier: EntityInstanceId,
    release_vel: [f32; 2],
) {
    let Some(carried_id) = arena.get_mut(carrier).and_then(|c| c.carry.take()) else {
        return;
    };
    if let Some(t) = arena.get_mut(carried_id)
        && let Some((host, socket)) = t.carried_by
        && host == carrier
    {
        t.release_passenger(t.monitor, t.kin.pos, release_vel);
        if t.assembly.motion == ConstructionMotion::None
            && ctx.registry.compiled_by_id(t.def).is_some_and(|def| {
                matches!(def.category, EntityCategory::Part | EntityCategory::Prop)
                    && matches!(def.locomotion, LocomotionSpec::Ballistic { .. })
            })
        {
            t.assembly.motion = ConstructionMotion::Loose { fragile: false };
        }
        decrement_host_socket(arena, host, socket);
    }
}

pub(super) fn apply_occupy_socket(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    guest: EntityInstanceId,
    host: EntityInstanceId,
    socket: u8,
) {
    let Some(ent) = arena.get(guest) else { return };
    let Some(active) = ent.brain.active else {
        return;
    };
    if active.phase != EventPhase::Perform
        || active.target != Some(host)
        || active.socket != Some(socket)
    {
        return;
    }
    let Some(BehaviorAction::UseSocket { socket_kind, .. }) = ctx
        .registry
        .entity_by_id(ent.def)
        .and_then(|def| def.behaviors.get(usize::from(active.rule)))
        .map(|rule| &rule.action)
    else {
        return;
    };
    if ent.anchor == (Anchor::Socket { host, socket }) {
        return;
    }
    if would_cycle(arena, guest, host) || !is_unclaimed(ent) {
        mark_source_failed(arena, Some(guest));
        return;
    }
    let tags = ent.tags;
    let Some(facing_right) = claim_socket(ctx, arena, host, socket, *socket_kind, tags) else {
        mark_source_failed(arena, Some(guest));
        return;
    };
    dock_guest(ctx, arena, guest, host, socket, facing_right);
}

fn dock_guest(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    guest: EntityInstanceId,
    host: EntityInstanceId,
    socket: u8,
    facing_right: bool,
) {
    let socket_pos = super::super::anchor_system::resolve_socket_position(ctx, arena, host, socket);
    if let Some(g) = arena.get_mut(guest) {
        g.anchor = Anchor::Socket { host, socket };
        g.kin.facing_right = facing_right;
        if let Some((monitor, pos)) = socket_pos {
            g.monitor = monitor;
            g.kin.pos = pos;
        }
        if matches!(g.loco, LocomotionState::PerchingFlight { .. }) {
            g.loco = LocomotionState::Static;
        }
        g.kin.vel = [0.0, 0.0];
        g.kin.grounded = true;
    }
}

pub(crate) fn release_reloaded_socket(
    arena: &mut GenArena<EntityInstance>,
    guest: EntityInstanceId,
) {
    let Some((owner, socket)) = arena.get(guest).and_then(|e| e.carried_by) else {
        release_behavior_socket(arena, guest);
        return;
    };
    if let Some(carrier) = arena.get_mut(owner) {
        carrier.carry = None;
        decrement_host_socket(arena, owner, socket);
    }
    if let Some(ent) = arena.get_mut(guest) {
        ent.release_passenger(ent.monitor, ent.kin.pos, [0.0; 2]);
    }
}

pub(crate) fn release_behavior_socket(
    arena: &mut GenArena<EntityInstance>,
    guest: EntityInstanceId,
) {
    let Some(ent) = arena.get(guest) else { return };
    if let Anchor::Socket { host, socket } = ent.anchor {
        apply_release_socket(arena, guest, host, socket);
    }
}

pub(crate) fn apply_release_socket(
    arena: &mut GenArena<EntityInstance>,
    guest: EntityInstanceId,
    host: EntityInstanceId,
    socket: u8,
) {
    let was_docked = arena.get(guest).is_some_and(|g| {
        g.assembly.parent.is_none() && g.anchor == Anchor::Socket { host, socket }
    }) && arena.get(host).is_none_or(|h| h.carry != Some(guest));
    if was_docked {
        decrement_host_socket(arena, host, socket);
        if let Some(g) = arena.get_mut(guest) {
            g.anchor = Anchor::Free;
            g.kin.grounded = false;
        }
    }
}

pub(super) fn record_world_layer_command(
    ctx: &SystemTickCtx<'_>,
    topology: &TopologyState,
    effects: &mut SystemSideEffects,
    cmd: WorldCommand,
) {
    match cmd {
        WorldCommand::ModifyCover {
            surface,
            medium_id,
            center_x,
            change,
            radius_dip,
            ..
        } => effects.cover_mods.push(CoverModEvent {
            surface,
            medium_id,
            center_x,
            change,
            radius_dip,
        }),
        WorldCommand::CutDecor {
            monitor,
            pos,
            radius_dip,
            ..
        } => effects.decor_cuts.push(DecorCutEvent {
            monitor,
            pos,
            radius_dip,
        }),
        WorldCommand::EmitParticles {
            monitor,
            particle_id,
            pos,
            speed_dip_s,
            count,
            color_rgba,
            ..
        } => emit_single_burst(
            ctx,
            topology,
            ParticleBurstEvent {
                monitor,
                particle_id,
                pos,
                speed_dip_s,
                count,
                color_rgba,
            },
            &mut effects.particles,
        ),
        WorldCommand::VisualWave {
            monitor,
            pos,
            facing_right,
            color_rgba,
            rings,
            ..
        } => effects.visual_waves.push(VisualWaveEvent {
            monitor,
            pos,
            facing_right,
            color_rgba,
            rings,
        }),
        _ => {}
    }
}

pub(crate) struct EffectQueues<'a> {
    pub commands: &'a mut WorldCommandBuffer,
    pub topology: &'a TopologyState,
    pub particles: &'a mut crate::world::ArenaStepOutput,
}

pub struct EffectEmitOrigin {
    pub self_id: EntityInstanceId,
    pub def_id: EntityDefId,
    pub monitor: MonitorInstanceId,
    pub pos: [f32; 2],
    pub facing_right: bool,
    pub anchor: Anchor,
    pub target: Option<EntityInstanceId>,
    pub(crate) contact_def: Option<EntityDefId>,
    pub(super) tags: TagMask,
    pub(super) projectile_owner: Option<ProjectileOwner>,
}

impl EffectEmitOrigin {
    pub(crate) fn new(
        id: EntityInstanceId,
        ent: &EntityInstance,
        target: Option<EntityInstanceId>,
    ) -> Self {
        Self {
            self_id: id,
            def_id: ent.def,
            monitor: ent.monitor,
            pos: ent.kin.pos,
            facing_right: ent.kin.facing_right,
            anchor: ent.anchor,
            target,
            contact_def: None,
            tags: ent.tags,
            projectile_owner: None,
        }
    }

    pub(crate) fn impact(id: EntityInstanceId, ent: &EntityInstance) -> Self {
        Self {
            projectile_owner: match ent.loco {
                LocomotionState::Projectile { owner, .. } => Some(owner),
                _ => None,
            },
            ..Self::new(id, ent, None)
        }
    }
}
