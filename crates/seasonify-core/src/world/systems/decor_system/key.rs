use super::*;

#[derive(Debug, Clone, Copy, Hash, Eq, PartialEq)]
pub(super) struct Key {
    pub(super) id: DecorId,
    pub(super) monitor: MonitorInstanceId,
    pub(super) window: Option<WindowInstanceId>,
    pub(super) slot: usize,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Pendant {
    pub(super) anchor: Point,
    pub(super) width: f32,
    pub(super) length: f32,
    pub(super) stub: bool,
}

impl Pendant {
    pub(super) fn tip(self) -> Point {
        Point {
            x: self.anchor.x,
            y: self.anchor.y + self.length,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) enum Body {
    Hanger(Pendant),
    Strand {
        spring: Spring,
        wire: Wire,
        gaps: Vec<bool>,
    },
}

#[derive(Debug, Clone)]
pub(super) struct Attachment {
    pub(super) body: Body,
    pub(super) age: f32,
    pub(super) visible: bool,
}

#[derive(Debug, Clone, Default)]
pub struct DecorField {
    pub(super) attached: HashMap<Key, Attachment>,
    pub(super) visible: Vec<Key>,
    #[cfg(test)]
    pub(crate) ornament_samples: usize,
}

pub(super) struct Tick<'a> {
    pub(super) ctx: &'a SystemTickCtx<'a>,
    pub(super) topology: &'a TopologyState,
    pub(super) cuts: &'a [DecorCutEvent],
    pub(super) arena: &'a mut GenArena<EntityInstance>,
    pub(super) particles: &'a mut crate::world::ArenaStepOutput,
}

pub fn decor_system(
    ctx: &SystemTickCtx<'_>,
    field: &mut DecorField,
    topology: &TopologyState,
    arena: &mut GenArena<EntityInstance>,
    effects: &mut SystemSideEffects,
) {
    #[cfg(test)]
    {
        field.ornament_samples = 0;
    }
    let mut tick = Tick {
        ctx,
        topology,
        cuts: &effects.decor_cuts,
        arena,
        particles: &mut effects.particles,
    };
    for key in field.visible.drain(..) {
        if let Some(item) = field.attached.get_mut(&key) {
            item.visible = false;
        }
    }
    for (index, def) in ctx.registry.decor_defs().iter().enumerate() {
        if !tick.enabled(def) {
            continue;
        }
        let id = DecorId(index as u16);
        for &mon in ctx.active_monitors {
            field.place(&mut tick, mon, id, def);
        }
    }
    field
        .attached
        .retain(|key, state| state.visible || ctx.find_monitor(key.monitor).is_none());
    effects.decor_cuts.clear();
}

pub(crate) fn shatter_piece(
    ctx: &SystemTickCtx<'_>,
    arena: &mut GenArena<EntityInstance>,
    id: crate::world::EntityInstanceId,
    topology: &TopologyState,
    particles: &mut crate::world::ArenaStepOutput,
) -> bool {
    let Some(ent) = arena.get(id) else {
        return false;
    };
    let Some(piece) = ent.loco.cut_piece() else {
        return false;
    };
    if let Some(particle) = piece.particle.filter(|_| piece.count > 0) {
        let [x, y] = ent.kin.pos;
        super::super::particle_system::emit_single_burst(
            ctx,
            topology,
            ParticleBurstEvent {
                monitor: ent.monitor,
                particle_id: particle.0,
                pos: [x, y - 3.0 * ctx.dpi_scale_for(ent.monitor)],
                speed_dip_s: 0.0,
                count: piece.count,
                color_rgba: None,
            },
            particles,
        );
    }
    remove_entity_cleanly(arena, id);
    true
}

impl Tick<'_> {
    pub(super) fn gate(&self, name: Option<&str>) -> bool {
        name.is_none_or(|name| {
            self.ctx
                .registry
                .toggle_id_for(name)
                .is_some_and(|id| self.topology.is_toggle_enabled(id))
        })
    }

    pub(super) fn matches(&self, condition: &DecorWhenDef) -> bool {
        let season = self.ctx.climate.effective_season;
        self.ctx.climate.is_sandbox
            || ((condition.seasons.is_empty() || condition.seasons.contains(&season))
                && (condition.weather.is_empty()
                    || condition
                        .weather
                        .iter()
                        .any(|w| w.matches_runtime(self.ctx.scene.weather_style, season))))
    }

    pub(super) fn enabled(&self, def: &DecorDef) -> bool {
        self.ctx
            .registry
            .pack_decor_active(def.pack_index, &self.topology.scope)
            && self.gate(def.gate.as_deref())
            && (!def.calendar_only || self.ctx.climate.holiday_active)
            && (self.ctx.climate.is_sandbox
                || def.seasons.is_empty()
                || def.seasons.contains(&self.ctx.climate.effective_season))
            && self.matches(&def.when)
    }

    pub(super) fn hit(
        &self,
        key: Key,
        def: &DecorDef,
        edge: Edge,
        [a, b]: [Point; 2],
        width: f32,
    ) -> Option<f32> {
        let cut = def.cut.as_ref();
        if def.cuttable == Some(false) || (def.cuttable.is_none() && cut.is_none()) {
            return None;
        }
        let cursor = edge.cursor.filter(|_| {
            def.cuttable
                .unwrap_or_else(|| cut.is_some_and(|c| c.by_cursor))
                && self.topology.cursor_speed_dip_s >= cut.map_or(0.0, |c| c.min_cursor_speed_dip_s)
        });
        contact(a, b, cursor, width * 0.5, self.cuts, key.monitor, edge.dpi)
    }

    pub(super) fn sever(&mut self, key: Key, def: &DecorDef, pos: Point, piece: Option<Pendant>) {
        let Some(cut) = &def.cut else { return };
        let dpi = self.ctx.dpi_scale_for(key.monitor);
        let dx = self.topology.cursor_vel_px_s[0] * self.ctx.dt_sec;
        let vel = [(dx * 0.6).clamp(-45.0 * dpi, 45.0 * dpi), 20.0 * dpi];
        let shattering = piece.filter(|_| cut.shatter_on_impact && cut.piece.is_some());
        let origin = shattering.map_or(pos, Pendant::tip);
        let spawned = cut
            .piece
            .as_deref()
            .and_then(|name| self.ctx.registry.def_id_for(name))
            .and_then(|child_def| {
                super::super::command_system::apply_spawn_child(
                    self.ctx,
                    self.arena,
                    self.topology,
                    child_def,
                    key.monitor,
                    [origin.x, origin.y],
                    vel,
                )
            });
        if let Some(body) = shattering
            && let Some(child) = spawned.and_then(|id| self.arena.get_mut(id))
            && let Some(template) = self.ctx.registry.entity_by_id(child.def)
            && let LocomotionState::Ballistic { cut: impact, .. } = &mut child.loco
        {
            *impact = Some(CutPiece {
                scale: [
                    body.width / (template.size_dip[0] * dpi),
                    body.length / (template.size_dip[1] * dpi),
                ],
                particle: cut
                    .emit_particle
                    .as_deref()
                    .and_then(|p| self.ctx.registry.particle_id_for(p)),
                count: cut.count,
            });
        }
        if shattering.is_none()
            && let Some(particle) = cut.emit_particle.as_deref().and_then(|p| self.particle(p))
        {
            self.emit(key, particle, pos, cut.count);
        }
    }

    pub(super) fn due(&self, age: f32, rate: f32) -> u8 {
        let rate = rate * self.ctx.scene.particle_density();
        ((age * rate).floor() - ((age - self.ctx.dt_sec) * rate).floor()) as u8
    }

    pub(super) fn drip(&mut self, key: Key, def: &DecorDef, tip: Point, age: f32) {
        let (particle, rate) = if let Some(thaw) = &def.on_thaw {
            if self.ctx.scene.weather_style != WeatherStyle::Thaw
                || !self.gate(thaw.gate.as_deref())
            {
                return;
            }
            (&thaw.emit_particle, 1.0 / thaw.interval_sec)
        } else if let Some(drip) = def.hanger.as_ref().and_then(|h| h.drip.as_ref()) {
            (&drip.particle, drip.rate_per_sec)
        } else {
            return;
        };
        let count = self.due(age, rate);
        if count > 0
            && let Some(particle) = self.particle(particle)
        {
            self.emit(key, particle, tip, count);
        }
    }

    pub(super) fn particle(&self, name: &str) -> Option<ParticleId> {
        let id = self.ctx.registry.particle_id_for(name)?;
        let def = self.ctx.registry.particle_by_id(id)?;
        (self
            .ctx
            .registry
            .pack_particles_active(def.pack_index, &self.topology.scope)
            && self.gate(def.gate.as_deref()))
        .then_some(id)
    }

    pub(super) fn emit(&mut self, key: Key, def_id: ParticleId, pos: Point, count: u8) {
        let remaining = self.particles.remaining_particles(key.monitor);
        for _ in 0..usize::from(count).min(remaining) {
            self.particles.emit_particle(
                key.monitor,
                ParticleEmission {
                    def_id,
                    pos,
                    impulse: [0.0; 2],
                    color: None,
                    shed: false,
                    pass_through_taskbar: false,
                    ignore_window: key.window,
                },
            );
        }
    }
}
