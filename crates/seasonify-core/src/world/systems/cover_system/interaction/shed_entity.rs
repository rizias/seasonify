use super::*;

pub(super) struct ShedEntity<'a> {
    pub(super) def: EntityDefId,
    pub(super) monitor: &'a MonitorState,
    pub(super) commands: &'a mut WorldCommandBuffer,
}

pub(super) struct Emitter<'a> {
    pub(super) pool: &'a mut ParticlePool,
    pub(super) particle: Option<ParticleId>,
    pub(super) entity: Option<ShedEntity<'a>>,
    pub(super) min_depth: f32,
}

impl Emitter<'_> {
    pub(super) fn emit(&mut self, impulse: &ShedImpulse) {
        if let Some(entity) = &mut self.entity {
            let pos = impulse.pos.to_monitor_local(entity.monitor.bounds);
            entity.commands.push(
                u32::MAX,
                WorldCommand::SpawnChild {
                    source: None,
                    blueprint_slot: None,
                    def: entity.def,
                    monitor: entity.monitor.id,
                    pos: [pos.x, pos.y],
                    vel: [impulse.vx, impulse.vy],
                },
            );
        }
        if let Some(id) = self.particle {
            self.pool.emit_shed(id, impulse);
        }
    }
}
