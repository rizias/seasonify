use super::pool::{ParticleInstance, ParticlePool};
use crate::geometry::{DesktopRectPx, SurfaceKey, VisibleSupport, WorldPointPx};
use crate::world::{ContentRegistry, MediumId, ParticleDef, ParticleId};

pub(crate) struct ParticleStep<'a> {
    pub bounds: DesktopRectPx,
    pub ledges: &'a [VisibleSupport],
    pub wind_px_s: f32,
    pub dpi: f32,
    pub dt: f32,
    pub window_accumulation: bool,
}

#[derive(Debug, Clone, Copy)]
struct Landing {
    medium: Option<MediumId>,
    splash: Option<(ParticleId, u8)>,
}

#[derive(Debug, Clone)]
pub(super) struct ParticleDynamics {
    landing: Option<Landing>,
    damping: f32,
    gravity_step: f32,
    wind: f32,
    flutter: f32,
    fade_out_sec: f32,
}

impl ParticleDynamics {
    pub(super) fn new(def: &ParticleDef, registry: &ContentRegistry) -> Self {
        let landing = def.on_land.as_ref().map(|land| Landing {
            medium: land
                .deposit_medium
                .as_deref()
                .and_then(|id| registry.medium_id_for(id)),
            splash: land
                .splash
                .as_deref()
                .and_then(|id| registry.particle_id_for(id))
                .map(|id| (id, land.emit_count)),
        });
        Self {
            landing,
            damping: 1.0,
            gravity_step: 0.0,
            wind: 0.0,
            flutter: def.flutter,
            fade_out_sec: def.fade_out_sec,
        }
    }
}

pub(crate) const SOFT_MELT_SEC: f32 = 0.26;

fn step_melting(p: &mut ParticleInstance, dt: f32) -> bool {
    p.melt_sec -= dt;
    if p.melt_sec <= 0.0 {
        return true;
    }
    let m = &mut p.motion;
    let damp = (-5.0 * dt).exp();
    m.vx *= damp;
    m.vrot *= damp;
    m.pos.x += m.vx * dt;
    m.pos.y = (m.pos.y + m.vy * dt).min(p.melt_floor_y);
    m.rotation_rad += m.vrot * dt;
    p.velocity = [m.vx, m.vy];
    m.alpha = m.base_alpha * p.opacity;
    false
}

fn begin_soft_melt(p: &mut ParticleInstance, pos: WorldPointPx, baseline_y: f32, dpi: f32) {
    p.melt_sec = SOFT_MELT_SEC;
    p.melt_floor_y = baseline_y - p.motion.radius;
    p.motion.pos = pos;
    p.motion.vx *= 0.25;
    p.motion.vy = 8.0 * dpi;
    p.motion.vrot *= 0.2;
    p.velocity = [p.motion.vx, p.motion.vy];
}

impl ParticlePool {
    pub fn advance(
        &mut self,
        ctx: &ParticleStep<'_>,
        mut deposit: impl FnMut(MediumId, SurfaceKey, f32, f32),
    ) {
        for (params, def) in self.dynamics.iter_mut().zip(self.registry.particles()) {
            params.damping = (-def.drag * ctx.dt).exp();
            params.gravity_step = def.gravity_dip_s2 * ctx.dpi * ctx.dt;
            params.wind = ctx.wind_px_s * def.wind_factor;
        }
        let margin = (160.0 * ctx.dpi + 0.7 * ctx.wind_px_s.abs()).max(48.0);
        let left = ctx.bounds.left as f32 - margin;
        let right = ctx.bounds.right as f32 + 48.0;
        let bottom = ctx.bounds.bottom as f32 + 12.0;
        let mut i = 0;
        while i < self.instances.len() {
            let p = &mut self.instances[i];
            if p.melt_sec > 0.0 {
                if step_melting(p, ctx.dt) {
                    self.remove(i);
                } else {
                    i += 1;
                }
                continue;
            }
            let Some(params) = self.dynamics.get(usize::from(p.def_id.0)) else {
                self.remove(i);
                continue;
            };
            let start = p.motion.pos;
            integrate(p, params, ctx);
            let mut remove_now = false;
            if let Some(land) = params.landing {
                let window_hit = land.medium.is_none() || ctx.window_accumulation;
                let soft = land.medium.is_some() && land.splash.is_none() && !p.shed;
                let offset = if soft { p.motion.radius * 1.45 } else { 0.0 };
                if let Some((surface, pos, baseline_y)) =
                    contact(p, start, ctx.ledges, window_hit, offset)
                {
                    if let Some(medium) = land.medium
                        && p.motion.mass_px > 0.0
                    {
                        deposit(medium, surface, pos.x, p.motion.mass_px);
                    }
                    if let Some((id, count)) = land.splash {
                        self.impacts.push((id, pos, count));
                    }
                    if soft {
                        begin_soft_melt(p, pos, baseline_y, ctx.dpi);
                    } else {
                        remove_now = true;
                    }
                }
            }
            let gone =
                (p.motion.pos.y > bottom) || (p.motion.pos.x < left) || (p.motion.pos.x > right);
            let expired = (p.motion.life <= 0.0) | p.retiring && (p.opacity <= 0.04);
            if remove_now | gone | expired {
                self.remove(i);
            } else {
                i += 1;
            }
        }
        for i in 0..self.impacts.len() {
            let (id, mut pos, count) = self.impacts[i];
            pos.y -= 1.5 * ctx.dpi;
            for _ in 0..count {
                if self.spawn(id, pos, ctx.dpi).is_none() {
                    break;
                }
            }
        }
        self.impacts.clear();
    }
}

fn integrate(p: &mut ParticleInstance, def: &ParticleDynamics, ctx: &ParticleStep<'_>) {
    let motion = &mut p.motion;
    if def.gravity_step == 0.0 && def.damping == 1.0 && !p.shed {
        let relax = (-2.2 * ctx.dt).exp();
        motion.vx = motion.target_vx + (motion.vx - motion.target_vx) * relax;
        motion.vy = motion.target_vy + (motion.vy - motion.target_vy) * relax;
    } else {
        motion.vx *= def.damping;
        motion.vy = motion.vy * def.damping + def.gravity_step;
    }
    let flutter = if def.flutter == 0.0 {
        0.0
    } else {
        (motion.life * 3.8 + motion.rotation_rad).sin() * def.flutter * 24.0 * ctx.dpi
    };
    p.velocity = [motion.vx + def.wind + flutter, motion.vy];
    motion.pos.x += p.velocity[0] * ctx.dt;
    motion.pos.y += p.velocity[1] * ctx.dt;
    motion.rotation_rad += motion.vrot * ctx.dt;
    motion.life -= ctx.dt;
    let life_fade = if def.fade_out_sec > 0.0 {
        (motion.life / def.fade_out_sec).clamp(0.0, 1.0)
    } else {
        1.0
    };
    motion.alpha = motion.base_alpha * p.opacity * life_fade;
}

fn contact(
    p: &ParticleInstance,
    start: WorldPointPx,
    ledges: &[VisibleSupport],
    window_hit: bool,
    soft_offset: f32,
) -> Option<(SurfaceKey, WorldPointPx, f32)> {
    let m = &p.motion;
    let dy = m.pos.y - start.y;
    let mut best: Option<(SurfaceKey, WorldPointPx, f32)> = None;
    for ledge in ledges {
        let baseline = ledge.baseline_y as f32;
        let y = baseline - soft_offset;
        if !((start.y <= y) && (y <= m.pos.y) && (dy > 0.0)) {
            continue;
        }
        let active = match ledge.surface {
            SurfaceKey::Window { id } => window_hit && m.ignore_window != Some(id),
            SurfaceKey::Taskbar { .. } | SurfaceKey::MonitorBottomEdge { .. } => {
                !m.pass_through_taskbar
            }
        };
        if active && best.is_none_or(|(_, p, _)| y < p.y) {
            let x = start.x + (m.pos.x - start.x) * (y - start.y) / dy;
            if x >= ledge.x_start as f32 && x < ledge.x_end as f32 {
                best = Some((ledge.surface, WorldPointPx { x, y }, baseline));
            }
        }
    }
    best
}
