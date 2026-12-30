use super::*;

pub(crate) fn sync_delivery(
    arena: &mut Arena,
    ctx: &PerchContext<'_>,
    topology: &TopologyState,
    seed: u64,
    delivered: Option<(Id, u8)>,
    commands: &mut WorldCommandBuffer,
    scratch: &mut Vec<Id>,
) {
    let carrier = arena.iter().find_map(|(id, e)| {
        let LocomotionState::Perching(m) = e.loco else {
            return None;
        };
        let j = m.delivery.filter(|j| j.dig_sec <= 0.0)?;
        if e.carried_by.is_some()
            || e.carry.is_some_and(|id| {
                arena
                    .get(id)
                    .is_some_and(|guest| guest.carried_by.is_some())
            })
        {
            return None;
        }
        Some((id, j, e.monitor, e.kin.pos))
    });
    scratch.clear();
    scratch.extend(arena.iter().filter_map(|(id, e)| {
        (e.assembly.motion == Motion::Carried
            && carrier.is_none_or(|(c, job, _, _)| {
                e.assembly.parent != Some(job.assembly)
                    || e.assembly.parent_part != job.slot
                    || !matches!(e.anchor,Anchor::Socket{host,..} if host==c)
            }))
        .then_some(id)
    }));
    for &id in scratch.iter() {
        let fragile = arena.get(id).is_some_and(|e| {
            e.assembly
                .parent
                .and_then(|host| arena.get(host))
                .and_then(|h| blueprint(ctx.registry, h))
                .and_then(|bid| ctx.registry.blueprint(bid))
                .and_then(|bp| bp.parts.get(usize::from(e.assembly.parent_part)))
                .is_some_and(|p| p.fragile)
        });
        let Some(e) = arena.get_mut(id) else { continue };
        let owner = e.anchor;
        let slot = e.assembly.parent_part;
        let parent = e.assembly.parent;
        e.anchor = Anchor::Free;
        if let Some(host) = parent.filter(|h| delivered == Some((*h, slot))) {
            queue_delivery(commands, arena, host, id, slot, fragile);
        } else {
            e.assembly.parent = None;
            e.assembly.motion = Motion::Loose { fragile };
            e.loco = LocomotionState::FALLING;
            e.kin.grounded = false;
        }
        if let Anchor::Socket { host, .. } = owner
            && let Some(carrier) = arena.get_mut(host).filter(|c| c.carry == Some(id))
        {
            carrier.carry = None;
        }
    }
    scratch.clear();
    let Some((carrier, job, monitor, pos)) = carrier else {
        return;
    };
    let part = pending(arena, job.assembly, job.slot)
        .or_else(|| add_part(arena, ctx.registry, topology, seed, job.assembly, job.slot));
    if let Some(id) = part
        && let Some(e) = arena.get_mut(id)
    {
        e.assembly.motion = Motion::Carried;
        e.anchor = Anchor::Socket {
            host: carrier,
            socket: 0,
        };
        e.monitor = monitor;
        e.kin.pos = pos;
        if let Some(bird) = arena.get_mut(carrier) {
            bird.carry = Some(id);
        }
    }
}
