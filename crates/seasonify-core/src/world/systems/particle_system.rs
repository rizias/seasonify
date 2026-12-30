use crate::geometry::LocalPointPx;
use crate::world::ArenaStepOutput;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleEmission {
    pub def_id: ParticleId,
    pub pos: LocalPointPx,
    pub impulse: [f32; 2],
    pub color: Option<[u8; 4]>,
    pub shed: bool,
    pub pass_through_taskbar: bool,
    pub ignore_window: Option<crate::geometry::WindowInstanceId>,
}

pub(crate) mod collision;
pub(crate) mod pool;
pub(crate) mod weather;

use crate::world::entity::{EntityFlags, EntityInstance};
use crate::world::gen_arena::{FlatSpatialGrid, GenArena};
use crate::world::types::{EmitterDef, EntityInstanceId, ParticleDef, ParticleId};

use super::brain_system::eval_entity_predicate;
use super::system_ctx::{
    ParticleBurstEvent, SystemSideEffects, SystemTickCtx, TopologyState, monitor_dpi_scale,
};

pub fn particle_system(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    effects: &mut SystemSideEffects,
) {
    effects.id_scratch.clear();
    for (id, ent) in arena.iter() {
        if !ent.is_respawning()
            && !ent.flags.contains(EntityFlags::EXITING)
            && ctx.find_monitor(ent.monitor).is_some()
            && ctx
                .registry
                .compiled_by_id(ent.def)
                .is_some_and(|c| !c.emitters.is_empty())
        {
            effects.id_scratch.push(id);
        }
    }

    for idx in 0..effects.id_scratch.len() {
        let id = effects.id_scratch[idx];
        emit_for_single_entity(ctx, arena, grid, topology, id, &mut effects.particles);
    }
    effects.id_scratch.clear();
}

fn emit_for_single_entity(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    grid: &FlatSpatialGrid,
    topology: &TopologyState,
    id: EntityInstanceId,
    out_particles: &mut ArenaStepOutput,
) {
    let Some(def_id) = arena.get(id).map(|e| e.def) else {
        return;
    };
    let Some(def) = ctx.registry.entity_by_id(def_id) else {
        return;
    };
    let dt = ctx.dt_sec.clamp(0.0, 0.1);

    for emitter in &def.emitters {
        if !eval_entity_predicate(ctx, arena, grid, topology, id, &emitter.when) {
            continue;
        }
        let Some(pdef) = ctx.registry.particle_def(&emitter.particle) else {
            continue;
        };
        if !is_particle_gate_enabled(ctx, topology, pdef) {
            continue;
        }
        spawn_emitter_particles_for(ctx, arena, id, emitter, pdef, dt, out_particles);
    }
}

fn spawn_emitter_particles_for(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: EntityInstanceId,
    emitter: &EmitterDef,
    pdef: &ParticleDef,
    dt: f32,
    out_particles: &mut ArenaStepOutput,
) {
    let Some(mon_id) = arena.get(id).map(|e| e.monitor) else {
        return;
    };
    let dpi_scale = ctx.find_monitor(mon_id).map_or(1.0, monitor_dpi_scale);
    let origin = resolve_emitter_origin(ctx, arena, id, emitter, dpi_scale);

    let Some(ent) = arena.get_mut(id) else {
        return;
    };
    let mut count = emitter
        .periodic
        .as_ref()
        .map_or(0, |periodic| periodic.count_in_tick(ent.life.age_sec, dt));
    if emitter.burst > 0 && ent.life.age_sec <= f64::from(dt) + 1e-4 {
        count = count.saturating_add(u32::from(emitter.burst));
    }
    let density = ctx.scene.particle_density();
    if density != 1.0 && count > 0 {
        let scaled = count as f32 * density;
        count = (scaled as u32).saturating_add(u32::from(ent.rng.chance(scaled.fract())));
    }
    if emitter.rate_per_sec > 0.0 && dt > 0.0 && density > 0.0 {
        let expected = (emitter.rate_per_sec * dt * density).clamp(0.0, 32.0);
        let whole = expected.floor() as u32;
        let extra = u32::from(ent.rng.chance(expected - whole as f32));
        count = count.saturating_add(whole + extra);
    }
    let Some(def_id) = ctx.registry.particle_id_for(&pdef.id) else {
        return;
    };
    for _ in 0..count.min(24) {
        let jitter_x = ent.rng.range_f32(-3.0, 3.0) * dpi_scale;
        let jitter_y = ent.rng.range_f32(-3.0, 3.0) * dpi_scale;
        out_particles.emit_particle(
            mon_id,
            ParticleEmission {
                shed: false,
                pass_through_taskbar: false,
                ignore_window: None,
                def_id,
                pos: LocalPointPx {
                    x: origin[0] + jitter_x,
                    y: origin[1] + jitter_y,
                },
                impulse: [0.0; 2],
                color: None,
            },
        );
    }
}

fn resolve_emitter_origin(
    ctx: &SystemTickCtx<'_>,
    arena: &GenArena<EntityInstance>,
    id: EntityInstanceId,
    emitter: &EmitterDef,
    dpi_scale: f32,
) -> [f32; 2] {
    let Some(ent) = arena.get(id) else {
        return [0.0, 0.0];
    };
    let s = dpi_scale * ent.genome.size_mul;
    let dir = if ent.kin.facing_right { 1.0 } else { -1.0 };
    let mut off = [0.0_f32, -8.0_f32];

    if let Some(def) = ctx.registry.entity_by_id(ent.def)
        && let Some(compiled) = ctx.registry.compiled_by_id(ent.def)
    {
        if let Some(sock_name) = emitter.from_socket.as_deref()
            && let Some(index) = def.sockets.iter().position(|sk| sk.id == sock_name)
            && let Ok(index) = u8::try_from(index)
            && let Some((_, pos)) =
                super::anchor_system::resolve_socket_position(ctx, arena, id, index)
        {
            return pos;
        }
        if let Some(bone_name) = emitter.from_bone.as_deref()
            && let Some(rig_id) = compiled.rig_id
            && let Some(rig) = ctx.registry.rig_by_id(rig_id)
            && let Some(bi) = rig.bone_index(bone_name)
            && let Some(offset) = ent.anim.bone_offsets.get(usize::from(bi))
        {
            off[0] = offset[0];
            off[1] += offset[1];
        }
    }

    [
        ent.kin.pos[0] + off[0] * s * dir,
        ent.kin.pos[1] + off[1] * s,
    ]
}

pub(super) fn emit_single_burst(
    ctx: &SystemTickCtx<'_>,
    topology: &TopologyState,
    ev: ParticleBurstEvent,
    out_particles: &mut ArenaStepOutput,
) {
    let Some(pdef) = ctx.registry.particle_by_id(ParticleId(ev.particle_id)) else {
        return;
    };
    if !is_particle_gate_enabled(ctx, topology, pdef) {
        return;
    }
    let s = ctx.dpi_scale_for(ev.monitor);
    let def_id = ParticleId(ev.particle_id);
    let total = ev.count.clamp(1, 24);

    let remaining = out_particles.remaining_particles(ev.monitor);
    for k in (0..total).take(remaining) {
        let angle = (f32::from(k) / f32::from(total)) * std::f32::consts::TAU;
        let spread = (ev.speed_dip_s * 0.04).clamp(1.5, 8.0) * s;
        out_particles.emit_particle(
            ev.monitor,
            ParticleEmission {
                shed: false,
                pass_through_taskbar: false,
                ignore_window: None,
                def_id,
                pos: LocalPointPx {
                    x: ev.pos[0] + angle.cos() * spread,
                    y: ev.pos[1] + angle.sin() * spread,
                },
                impulse: [
                    angle.cos() * ev.speed_dip_s * s,
                    angle.sin() * ev.speed_dip_s * s,
                ],
                color: ev.color_rgba,
            },
        );
    }
}

fn is_particle_gate_enabled(
    ctx: &SystemTickCtx<'_>,
    topology: &TopologyState,
    pdef: &ParticleDef,
) -> bool {
    ctx.registry
        .pack_particles_active(pdef.pack_index, &topology.scope)
        && pdef
            .gate
            .as_deref()
            .and_then(|name| ctx.registry.toggle_id_for(name))
            .is_none_or(|gid| topology.is_toggle_enabled(gid))
}
