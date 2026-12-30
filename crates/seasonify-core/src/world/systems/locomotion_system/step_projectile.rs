use super::*;

fn apply_homing_steering(
    arena: &GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    id: EntityInstanceId,
    ent: &EntityInstance,
    mask: TagMask,
    (range_dip, homing, scale, dt): (f32, f32, f32, f32),
) -> (Option<EntityInstanceId>, [f32; 2]) {
    let LocomotionState::Projectile { target, owner, .. } = ent.loco else {
        return (None, ent.kin.vel);
    };
    let mut velocity = ent.kin.vel;
    let search = SpatialMaskQuery {
        monitor: ent.monitor,
        origin_px: LocalPointPx {
            x: ent.kin.pos[0],
            y: ent.kin.pos[1],
        },
        radius_dip: range_dip,
        mask,
        dpi_scale: scale,
        exclude: Some(id),
    };
    let next_target = homing_target(arena, grid, search, owner, target);
    if let Some(lock) = next_target.and_then(|key| arena.get(key)) {
        let angle = (lock.kin.pos[1] - ent.kin.pos[1]).atan2(lock.kin.pos[0] - ent.kin.pos[0]);
        let (sin, cos) =
            steer_angle(velocity[1].atan2(velocity[0]), angle, homing * 6.0 * dt).sin_cos();
        let speed = velocity[0].hypot(velocity[1]);
        velocity = [speed * cos, speed * sin];
    }
    (next_target, velocity)
}

pub(super) fn step_projectile_locomotion(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
    spec: &LocomotionSpec,
) {
    let LocomotionSpec::Projectile {
        gravity_dip_s2,
        homing,
        max_range_dip,
        on_contact,
        ..
    } = spec
    else {
        return;
    };
    let Some(ent) = arena.get(id) else { return };
    let Some(mon) = ctx.find_monitor(ent.monitor) else {
        return;
    };
    let LocomotionState::Projectile {
        traveled_dip,
        mut target,
        owner,
    } = ent.loco
    else {
        return;
    };
    let scale = monitor_dpi_scale(mon);
    let dt = ctx.dt_sec.min(ent.life.ttl.unwrap_or(ctx.dt_sec)).max(0.0);
    let mask = ctx.registry.tags().mask(&on_contact.target_tags);
    let mut velocity = ent.kin.vel;
    if *homing > 0.0 {
        (target, velocity) = apply_homing_steering(
            arena,
            grid,
            id,
            ent,
            mask,
            (*max_range_dip, *homing, scale, dt),
        );
    }
    velocity[1] += gravity_dip_s2 * scale * dt;
    let path = FlightPath::new(
        ctx,
        mon,
        ent.kin.pos,
        [velocity[0] * dt, velocity[1] * dt],
        (max_range_dip - traveled_dip).max(0.0) * scale,
    );
    let query = SpatialMaskQuery {
        monitor: mon.id,
        origin_px: path.point(0.5),
        radius_dip: path.length() * 0.5 / scale + CONTACT_RADIUS_DIP,
        mask,
        dpi_scale: scale,
        exclude: Some(id),
    };
    let previous_step = (on_contact.piercing && ent.life.age_sec > 0.0).then_some(ctx.dt_sec);
    collect_contacts(
        arena,
        grid,
        query,
        &path,
        ent,
        previous_step,
        &mut queues.commands.hits,
    );
    let Some(ent) = arena.get_mut(id) else { return };
    ent.kin.vel = velocity;
    ent.kin.rotation_rad = velocity[1].atan2(velocity[0]);
    if velocity[0].abs() > 0.1 {
        ent.kin.facing_right = velocity[0] > 0.0;
    }
    ent.loco = LocomotionState::Projectile {
        traveled_dip: traveled_dip + path.length() / scale,
        target,
        owner,
    };
    apply_contacts(ctx, grid, queues, id, arena, &path, on_contact);
}

fn homing_target(
    arena: &GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    query: SpatialMaskQuery,
    owner: ProjectileOwner,
    target: Option<EntityInstanceId>,
) -> Option<EntityInstanceId> {
    let eligible = |id| {
        arena.get(id).is_some_and(|candidate| {
            candidate.monitor == query.monitor
                && candidate.is_targetable()
                && candidate.life.hp > 0.0
                && owner.may_hit(id, candidate.tags)
                && (query.mask.is_empty() || candidate.tags.intersects(&query.mask))
        })
    };
    target.filter(|&id| eligible(id)).or_else(|| {
        grid.query_nearest_mask_where(query, |entry| eligible(entry.id))
            .map(|hit| hit.id)
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FlightEnd {
    InFlight,
    Surface,
    Expired,
}

pub(super) struct FlightPath {
    pub(super) start: [f32; 2],
    pub(super) delta: [f32; 2],
    pub(super) end: FlightEnd,
}

impl FlightPath {
    pub(super) fn new(
        ctx: &SystemTickCtx<'_>,
        mon: &MonitorState,
        start: [f32; 2],
        delta: [f32; 2],
        remaining: f32,
    ) -> Self {
        let [x, y] = start;
        let [dx, dy] = delta;
        let distance = dx.hypot(dy);
        let width = mon.bounds.width() as f32;
        let ground = monitor_ground_local_y(mon);
        let mut t = 1.0;
        let mut end = FlightEnd::InFlight;
        if x < 0.0 || x >= width || y < 0.0 || y > ground || remaining <= 0.0 {
            return Self {
                start,
                delta: [0.0; 2],
                end: FlightEnd::Expired,
            };
        }
        if distance >= remaining {
            t = remaining / distance;
            end = FlightEnd::Expired;
        }
        if x + dx * t < 0.0 || x + dx * t >= width {
            t = if dx < 0.0 { -x / dx } else { (width - x) / dx };
            end = FlightEnd::Expired;
        }
        if y + dy * t < 0.0 {
            t = -y / dy;
            end = FlightEnd::Expired;
        }
        if dy > 0.0 {
            if y + dy * t >= ground {
                t = (ground - y) / dy;
                end = FlightEnd::Surface;
            }
            for ledge in ctx.visible_ledges.iter().filter(|l| l.monitor == mon.id) {
                let crossing = (ledge.baseline_y as f32 - mon.bounds.top as f32 - y) / dy;
                let screen_x = mon.bounds.left as f32 + x + dx * crossing;
                if (0.0..=t).contains(&crossing)
                    && (ledge.x_start as f32..ledge.x_end as f32).contains(&screen_x)
                {
                    t = crossing;
                    end = FlightEnd::Surface;
                }
            }
        }
        Self {
            start,
            delta: [dx * t, dy * t],
            end,
        }
    }

    pub(super) fn length(&self) -> f32 {
        self.delta[0].hypot(self.delta[1])
    }

    pub(super) fn point(&self, t: f32) -> LocalPointPx {
        LocalPointPx {
            x: self.start[0] + self.delta[0] * t,
            y: self.start[1] + self.delta[1] * t,
        }
    }

    pub(super) fn contact(
        &self,
        center: [f32; 2],
        radius: f32,
        previous_center: Option<[f32; 2]>,
    ) -> Option<f32> {
        let x = center[0] - self.start[0];
        let y = center[1] - self.start[1];
        let offset = x * x + y * y - radius * radius;
        if offset <= 0.0 {
            let continuing = previous_center
                .is_some_and(|[px, py]| (px - self.start[0]).hypot(py - self.start[1]) <= radius);
            return (!continuing).then_some(0.0);
        }
        let length = self.length();
        if length == 0.0 {
            return None;
        }
        let projection = (x * self.delta[0] + y * self.delta[1]) / length;
        let disc = projection * projection - offset;
        if projection < 0.0 || disc < 0.0 {
            return None;
        }
        let distance = (projection - disc.sqrt()).max(0.0);
        (distance <= length).then_some(distance)
    }
}

fn collect_contacts(
    arena: &GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    query: SpatialMaskQuery,
    path: &FlightPath,
    projectile: &EntityInstance,
    previous_step: Option<f32>,
    hits: &mut Vec<SpatialHit>,
) {
    hits.clear();
    let LocomotionState::Projectile { owner, target, .. } = projectile.loco else {
        return;
    };
    if (query.mask.is_empty() && target.is_none())
        || (path.end == FlightEnd::Expired && path.length() == 0.0)
    {
        return;
    }
    let radius = CONTACT_RADIUS_DIP * query.dpi_scale;
    grid.for_each_mask_candidate(&query, |entry| {
        if query.mask.is_empty() && Some(entry.id) != target || !owner.may_hit(entry.id, entry.tags)
        {
            return;
        }
        let Some(candidate) = arena.get(entry.id) else {
            return;
        };
        if candidate.monitor != query.monitor
            || candidate.life.hp <= 0.0
            || !candidate.is_targetable()
        {
            return;
        }
        let Some(distance) = path.contact(
            [entry.x_px, entry.y_px],
            radius,
            previous_step.map(|dt| {
                [
                    entry.x_px - entry.vx_px_s * dt,
                    entry.y_px - entry.vy_px_s * dt,
                ]
            }),
        ) else {
            return;
        };
        let t = distance / path.length().max(f32::EPSILON);
        hits.push(SpatialHit {
            id: entry.id,
            pos_px: path.point(t),
            dist_px: distance,
        });
    });
    hits.sort_unstable_by(|a, b| a.dist_px.total_cmp(&b.dist_px).then(a.id.cmp(&b.id)));
}

fn apply_contacts(
    ctx: &SystemTickCtx<'_>,
    grid: &FlatSpatialGrid,
    queues: &mut EffectQueues<'_>,
    id: EntityInstanceId,
    arena: &mut GenArena<EntityInstance>,
    path: &FlightPath,
    contact: &ProjectileContactDef,
) {
    let Some(ent) = arena.get(id) else { return };
    let end = path.point(1.0);
    let mut origin = EffectEmitOrigin::impact(id, ent);
    let mut delta = (TagMask::EMPTY, TagMask::EMPTY);
    let stopped = !contact.piercing && !queues.commands.hits.is_empty();
    let count = if stopped {
        1
    } else {
        queues.commands.hits.len()
    };
    for idx in 0..count {
        let hit = queues.commands.hits[idx];
        origin.target = Some(hit.id);
        origin.contact_def = arena.get(hit.id).map(|target| target.def);
        origin.pos = [hit.pos_px.x, hit.pos_px.y];
        queue_behavior_effects(ctx, &origin, &contact.effects, grid, queues, &mut delta);
    }
    if !stopped && path.end == FlightEnd::Surface {
        origin.target = None;
        origin.contact_def = None;
        origin.pos = [end.x, end.y];
        queue_behavior_effects(ctx, &origin, &contact.effects, grid, queues, &mut delta);
    }
    if let Some(ent) = arena.get_mut(id) {
        ent.kin.pos = [end.x, end.y];
        if stopped || path.end != FlightEnd::InFlight {
            ent.life.ttl = Some(0.0);
        }
        apply_local_self_deltas(ent, delta);
    }
}
