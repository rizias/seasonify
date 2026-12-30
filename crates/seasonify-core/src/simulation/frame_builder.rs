use crate::config::EditablePreset;
use crate::geometry::{MonitorState, VisibleSupport};
use crate::render::{MonitorFrame, ParticleVisual};
use crate::world::systems::particle_system::collision::SOFT_MELT_SEC;

use super::{DesktopLayout, SimulationWorld};
use std::sync::Arc;

impl SimulationWorld {
    fn emit_frame_particles(
        &self,
        monitor: &MonitorState,
        scene: &EditablePreset,
        particles: &mut Vec<ParticleVisual>,
    ) {
        let origin = monitor.bounds;
        let Some(list) = self.particles.get(&monitor.id) else {
            particles.clear();
            return;
        };
        let mut len = 0;
        for p in list.instances.iter() {
            let Some(a) = self.appearances.get(usize::from(p.def_id.0)) else {
                continue;
            };
            let motion = &p.motion;
            let pos = motion.pos.to_monitor_local(origin);
            let mut color_rgba = p.colors[scene.theme as usize];
            let mut radius = motion.radius;
            if p.melt_sec > 0.0 {
                let melt = (p.melt_sec / SOFT_MELT_SEC).clamp(0.0, 1.0);
                color_rgba[3] = (f32::from(color_rgba[3]) * melt * melt).round() as u8;
                radius *= 0.45 + 0.55 * melt;
            }
            if let Some(item) = particles.get_mut(len) {
                if !Arc::ptr_eq(&item.appearance, a) {
                    item.appearance = a.clone();
                }
                item.def_id = p.def_id;
                item.pos = pos;
                item.radius = radius;
                item.rotation_rad = motion.rotation_rad;
                item.alpha = motion.alpha;
                item.velocity = p.velocity;
                item.color_rgba = color_rgba;
            } else {
                particles.push(ParticleVisual {
                    def_id: p.def_id,
                    appearance: a.clone(),
                    pos,
                    radius,
                    rotation_rad: motion.rotation_rad,
                    alpha: motion.alpha,
                    velocity: p.velocity,
                    color_rgba,
                });
            }
            len += 1;
        }
        particles.truncate(len);
    }

    pub(super) fn emit_all_monitor_frames(
        &mut self,
        frames: &mut Vec<MonitorFrame>,
        layout: &DesktopLayout,
        obs: &crate::geometry::DesktopObservation,
        scene: &EditablePreset,
    ) {
        for frame in frames.iter_mut().skip(obs.monitors.len()) {
            self.world_arena.cover.recycle(&mut frame.cover);
        }
        frames.truncate(obs.monitors.len());
        let mut active = layout.active.iter().peekable();
        for (index, monitor) in obs.monitors.iter().enumerate() {
            if index == frames.len() {
                frames.push(MonitorFrame {
                    target: monitor.id,
                    topology_epoch: obs.topology_epoch,
                    width_px: 0,
                    height_px: 0,
                    dpi: monitor.dpi,
                    theme: scene.theme,
                    clear_surface: true,
                    particles: Vec::new(),
                    cover: Vec::new(),
                    decor: Vec::new(),
                    entities: Vec::new(),
                    atmosphere: Vec::new(),
                });
            }
            let frame = &mut frames[index];
            frame.target = monitor.id;
            frame.topology_epoch = obs.topology_epoch;
            frame.width_px = monitor.bounds.width() as u32;
            frame.height_px = monitor.bounds.height() as u32;
            frame.dpi = monitor.dpi;
            frame.theme = scene.theme;
            if let Some((_, range)) = active.next_if(|(i, _)| *i == index) {
                frame.clear_surface = false;
                self.build_monitor_frame(frame, monitor, obs, &layout.ledges[range.clone()], scene);
            } else {
                frame.clear_surface = true;
                frame.atmosphere.clear();
                frame.entities.clear();
                frame.particles.clear();
                self.world_arena.cover.recycle(&mut frame.cover);
                frame.decor.clear();
            }
        }
    }

    fn build_monitor_frame(
        &mut self,
        frame: &mut MonitorFrame,
        monitor: &MonitorState,
        observation: &crate::geometry::DesktopObservation,
        ledges: &[VisibleSupport],
        scene: &EditablePreset,
    ) {
        self.emit_frame_particles(monitor, scene, &mut frame.particles);
        self.world_arena.emit_with_context(
            &crate::world::ArenaEmitContext {
                visible_ledges: ledges,
                monitor,
                monitors: &observation.monitors,
                scene,
                climate: &self.last_climate_field,
                registry: &self.content_registry,
            },
            &mut crate::world::ArenaEmitBuffers {
                out_cover: &mut frame.cover,
                out_decor: &mut frame.decor,
                out_entities: &mut frame.entities,
                out_atmosphere: &mut frame.atmosphere,
            },
        );
        self.world_arena
            .atmosphere
            .emit_frost_field_into(monitor.id, &mut frame.atmosphere);
    }
}
