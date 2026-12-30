use super::{SimInput, SimulationWorld};
use crate::config::EditablePreset;
use crate::geometry::{MonitorState, WorldPointPx};
use crate::world::EntityCategory;
use crate::world::systems::particle_system::pool::ShedImpulse;
use crate::world::systems::percher_system::DeliveryEffects;

impl SimulationWorld {
    fn update_foreground_target(&mut self, windows: &[crate::geometry::WindowSurface]) {
        let curr_fg_window = windows
            .iter()
            .find(|w| w.is_participating() && w.is_foreground)
            .map(|w| w.id);
        if curr_fg_window != self.prev_foreground_window {
            self.prev_foreground_window = curr_fg_window;
            if curr_fg_window.is_some() {
                self.flock.pending_fg = curr_fg_window;
            }
        }
    }

    fn refresh_flock_roster(&mut self, scene: &EditablePreset, region_code: &str) {
        let scope = &self.world_arena.topology.scope;
        if let Some(comp) = &scene.composition {
            let active_season = self.last_climate_field.effective_season;
            let cache_hit = self
                .cached_composed_flock
                .as_ref()
                .is_some_and(|(s, c)| *s == active_season && *c == comp.content);
            if cache_hit {
                return;
            }
            self.active_bird_ids.clear();
            for compiled in self.content_registry.compiled() {
                if !self
                    .content_registry
                    .pack_entities_active(compiled.pack_index, scope)
                {
                    continue;
                }
                if let Some(def) = self.content_registry.entity_by_id(compiled.def_id)
                    && let Some(pack) = comp.find_pack(&def.pack_id)
                {
                    let rule = pack.resolve_entity(&def.id);
                    let eligible_manual_percher = matches!(
                        compiled.locomotion,
                        crate::world::LocomotionSpec::Percher { .. }
                    )
                        && crate::world::systems::spawn_system::is_explicit_manual_rule(rule);
                    if (compiled.flocking || eligible_manual_percher)
                        && !matches!(rule, crate::config::PopulationRule::Off)
                    {
                        self.active_bird_ids.push(def.id.clone());
                    }
                }
            }
            self.cached_composed_flock = Some((active_season, comp.content.clone()));
            return;
        }
        let selected =
            self.content_registry
                .category_filter(scene, EntityCategory::Bird, scope.exclusive);
        if selected == Some(&[]) {
            self.active_bird_ids.clear();
            self.flock.roster.clear();
            self.cached_roster_key = None;
            return;
        }
        let manual_bird_ids = selected.unwrap_or_default();
        let active_season = self.last_climate_field.effective_season;
        let cache_hit = self.cached_roster_key.as_ref().is_some_and(|(r, s, c, e)| {
            !*c && r == region_code && *s == active_season && e == manual_bird_ids
        });
        if !cache_hit {
            self.active_bird_ids = match selected {
                Some(ids) => self
                    .content_registry
                    .resolve_manual_bird_ids(ids, scope)
                    .unwrap_or_default(),
                None => self
                    .content_registry
                    .auto_bird_ids(region_code, active_season, scope),
            };
            self.cached_roster_key = Some((
                region_code.to_string(),
                active_season,
                false,
                manual_bird_ids.to_vec(),
            ));
        }
    }

    pub(super) fn apply_delivery(&mut self, effects: DeliveryEffects, monitors: &[&MonitorState]) {
        if let Some((mid, window, pos, dir)) = effects.excavation {
            let Some(mon) = monitors.iter().find(|m| m.id == mid) else {
                return;
            };
            let dpi = (mon.dpi.x as f32 / 96.0).max(0.5);
            let beak_x = pos.x + dir * 15.0 * dpi;
            let Some(id) =
                self.world_arena
                    .cover
                    .forage(&self.content_registry, mon, window, beak_x)
            else {
                return;
            };
            let Some(particles) = self.particles.get_mut(&mid) else {
                return;
            };
            for (vx_mul, vy_mul) in [(24.0, -78.0), (48.0, -56.0)] {
                particles.emit_shed(
                    id,
                    &ShedImpulse {
                        pos: WorldPointPx {
                            x: beak_x,
                            y: pos.y - 2.0 * dpi,
                        },
                        vx: dir * vx_mul * dpi,
                        vy: vy_mul * dpi,
                        mass_px: 0.0,
                        ignore_window: None,
                        pass_through_taskbar: false,
                    },
                );
            }
        }
    }

    pub(super) fn prepare_flock(&mut self, input: &SimInput<'_>, blizzard_wind_vx: f32) {
        self.update_foreground_target(&input.observation.windows_front_to_back);
        self.flock.blizzard_wind_vx = blizzard_wind_vx;
        if input.active_scene.composition.is_none() && input.active_scene.bird_count == 0 {
            return;
        }
        let prefs = input.preferences;
        let region =
            if !prefs.weather.auto_detect_region && prefs.weather.country_code.trim().len() == 2 {
                prefs.weather.country_code.as_str()
            } else {
                prefs.region_code.as_str()
            };
        self.refresh_flock_roster(input.active_scene, region);
    }
}
