use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowMotionSample {
    pub id: WindowInstanceId,
    pub rect: DesktopRectPx,
    pub vel_px_s: [f32; 2],
    pub impulse_dip_s: f32,
    pub minimized: bool,
    pub dragged: bool,
    pub shaken: bool,
    pub participating: bool,
    pub events: HostWindowEventFlags,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PrevWindowTrack {
    pub rect: DesktopRectPx,
    pub minimized: bool,
    pub prev_vel_px_s: [f32; 2],
    pub prev_dx: i32,
}

#[derive(Debug, Default, Clone)]
pub struct TopologyState {
    pub(crate) scope: crate::world::registry::ActiveWorldScope,
    pub(crate) last_ambient_cadence: AmbientCadence,
    pub(crate) prev_windows: HashMap<WindowInstanceId, PrevWindowTrack>,
    pub(crate) next_windows: HashMap<WindowInstanceId, PrevWindowTrack>,
    pub window_motions: Vec<WindowMotionSample>,
    pub closed_windows: Vec<WindowInstanceId>,
    pub(crate) prev_cursor: Option<DesktopPointPx>,
    pub cursor_pos: Option<DesktopPointPx>,
    pub cursor_changed: bool,
    pub cursor_vel_px_s: [f32; 2],
    pub cursor_speed_dip_s: f32,
    pub(super) cached_layers: Option<SceneLayers>,
    pub(super) cached_overrides: std::collections::BTreeMap<String, bool>,
    pub(super) cached_toggle_count: usize,
    pub(super) active_toggles: Vec<bool>,
}

impl TopologyState {
    pub(crate) fn invalidate_toggle_gates(&mut self) {
        self.cached_layers = None;
    }

    pub fn sync_toggle_gates(&mut self, registry: &ContentRegistry, scene: &EditablePreset) {
        let layers = &scene.layers;
        let toggles = registry.toggles();
        if self.cached_toggle_count == toggles.len()
            && self.cached_layers.as_ref() == Some(layers)
            && self.cached_overrides == scene.pack_toggles
        {
            return;
        }
        self.active_toggles.clear();
        self.active_toggles.reserve(toggles.len());
        let layer_val = serde_json::to_value(layers).ok();
        let layer_obj = layer_val.as_ref().and_then(serde_json::Value::as_object);

        for tog in toggles {
            let enabled = tog
                .legacy_layer_field
                .as_deref()
                .and_then(|field| layer_obj.and_then(|m| m.get(field)))
                .and_then(serde_json::Value::as_bool)
                .or_else(|| scene.pack_toggles.get(&tog.id).copied())
                .unwrap_or(tog.default);
            let scope_allows = (self.scope.composed && tog.legacy_layer_field.is_some())
                || registry.pack_toggles_active(tog.pack_index, &self.scope);
            self.active_toggles.push(enabled && scope_allows);
        }
        self.cached_layers = Some(layers.clone());
        self.cached_overrides.clone_from(&scene.pack_toggles);
        self.cached_toggle_count = toggles.len();
    }

    pub fn is_toggle_enabled(&self, id: ToggleId) -> bool {
        self.active_toggles
            .get(usize::from(id.0))
            .copied()
            .unwrap_or(true)
    }

    pub fn is_non_legacy_gate_enabled(&self, registry: &ContentRegistry, id: ToggleId) -> bool {
        let is_legacy = registry
            .toggles()
            .get(usize::from(id.0))
            .is_some_and(|t| t.legacy_layer_field.is_some());
        is_legacy || self.is_toggle_enabled(id)
    }

    pub(crate) fn entity_enabled(
        &self,
        registry: &ContentRegistry,
        def: &CompiledEntityDef,
    ) -> bool {
        registry.pack_entities_active(def.pack_index, &self.scope)
            && def.gate.is_none_or(|id| self.is_toggle_enabled(id))
    }

    pub fn window_motion(&self, id: WindowInstanceId) -> Option<&WindowMotionSample> {
        self.window_motions.iter().find(|w| w.id == id)
    }

    pub fn window_events(&self, id: WindowInstanceId) -> HostWindowEventFlags {
        self.window_motion(id).map_or_else(
            || HostWindowEventFlags {
                closed: self.closed_windows.contains(&id),
                ..Default::default()
            },
            |sample| sample.events,
        )
    }

    pub fn cursor_in_monitor(&self, mon: &MonitorState) -> Option<LocalPointPx> {
        let c = self.cursor_pos?;
        let margin = 120;
        if c.x < mon.bounds.left - margin
            || c.x > mon.bounds.right + margin
            || c.y < mon.bounds.top - margin
            || c.y > mon.bounds.bottom + margin
        {
            return None;
        }
        Some(LocalPointPx {
            x: (c.x - mon.bounds.left) as f32,
            y: (c.y - mon.bounds.top) as f32,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoverModEvent {
    pub surface: SurfaceRef,
    pub medium_id: crate::world::MediumId,
    pub center_x: f32,
    pub change: crate::world::entity::CoverChange,
    pub radius_dip: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DecorCutEvent {
    pub monitor: MonitorInstanceId,
    pub pos: [f32; 2],
    pub radius_dip: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleBurstEvent {
    pub monitor: MonitorInstanceId,
    pub particle_id: u16,
    pub pos: [f32; 2],
    pub speed_dip_s: f32,
    pub count: u8,
    pub color_rgba: Option<[u8; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisualWaveEvent {
    pub monitor: MonitorInstanceId,
    pub pos: [f32; 2],
    pub facing_right: bool,
    pub color_rgba: [u8; 4],
    pub rings: u8,
}

#[derive(Debug, Default, Clone)]
pub struct SystemSideEffects {
    pub cover_mods: Vec<CoverModEvent>,
    pub decor_cuts: Vec<DecorCutEvent>,
    pub particles: crate::world::ArenaStepOutput,
    pub visual_waves: Vec<VisualWaveEvent>,
    pub(crate) id_scratch: Vec<EntityInstanceId>,
    pub(crate) secondary_ids: Vec<EntityInstanceId>,
    pub(crate) monitor_idx_scratch: Vec<usize>,
    pub(crate) rare_clocks: HashMap<
        (crate::world::EntityDefId, Option<MonitorInstanceId>),
        super::super::spawn_system::RareClock,
    >,
}

impl SystemSideEffects {
    pub fn begin_tick(&mut self, monitors: &[&MonitorState]) {
        self.begin_tick_with_density(monitors, 100);
    }

    pub(crate) fn begin_tick_with_density(&mut self, monitors: &[&MonitorState], density_pct: u16) {
        self.particles
            .begin_frame_with_density(monitors, density_pct);
        self.cover_mods.clear();
        self.decor_cuts.clear();
        self.visual_waves.clear();
        self.id_scratch.clear();
        self.secondary_ids.clear();
        self.monitor_idx_scratch.clear();
    }
}

pub struct SystemTickCtx<'a> {
    pub tick_index: u64,
    pub dt_sec: f32,
    pub world_seed: u64,
    pub day_of_year: u16,
    pub scene: &'a EditablePreset,
    pub climate: &'a ClimateField,
    pub registry: &'a ContentRegistry,
    pub active_monitors: &'a [&'a MonitorState],
    pub connected_monitors: &'a [MonitorInstanceId],
    pub active_bird_ids: &'a [String],
    pub windows: &'a [WindowSurface],
    pub visible_ledges: &'a [crate::geometry::VisibleSupport],
    pub cursor: Option<CursorSample>,
    pub cover: &'a super::super::CoverField,
    pub ambient_cadence: AmbientCadence,
}

impl<'a> SystemTickCtx<'a> {
    pub fn find_monitor(&self, id: MonitorInstanceId) -> Option<&'a MonitorState> {
        self.active_monitors.iter().copied().find(|m| m.id == id)
    }

    pub(crate) fn health_fraction(&self, ent: &EntityInstance) -> Option<f32> {
        let max = self.registry.compiled_by_id(ent.def)?.max_hp?;
        Some(ent.life.hp / max)
    }

    pub fn cover_depth_dip(&self, monitor: MonitorInstanceId, name: &str, span: [f32; 2]) -> f32 {
        let Some(mon) = self.find_monitor(monitor) else {
            return 0.0;
        };
        let Some(id) = self.registry.medium_id_for(name) else {
            return 0.0;
        };
        self.cover
            .depth_dip(mon, SurfaceRef::TaskbarTop(monitor), id, span)
    }

    pub fn dpi_scale_for(&self, id: MonitorInstanceId) -> f32 {
        self.find_monitor(id).map_or(1.0, monitor_dpi_scale)
    }
}

pub fn monitor_dpi_scale(mon: &MonitorState) -> f32 {
    (mon.dpi.x as f32 / 96.0).max(0.75)
}

pub fn monitor_ground_screen_y(mon: &MonitorState) -> i32 {
    if let Some(tb) = mon.taskbar_rect {
        if tb.top > mon.bounds.top + mon.bounds.height() as i32 / 2 {
            tb.top
        } else {
            mon.work_area.bottom
        }
    } else if !mon.work_area.is_empty() {
        mon.work_area.bottom.min(mon.bounds.bottom)
    } else {
        mon.bounds.bottom
    }
}

pub fn monitor_ground_local_y(mon: &MonitorState) -> f32 {
    (monitor_ground_screen_y(mon) - mon.bounds.top) as f32
}

pub fn remove_entity_cleanly(
    arena: &mut GenArena<EntityInstance>,
    victim_id: EntityInstanceId,
) -> Option<EntityInstance> {
    let removed = arena.remove(victim_id)?;
    release_removed_entity_links(arena, victim_id, &removed);
    Some(removed)
}

pub fn try_evict_one_cleanly(arena: &mut GenArena<EntityInstance>) -> bool {
    let Some((victim_id, evicted)) = arena.evict_one_evictable(EntityInstance::eviction_score)
    else {
        return false;
    };
    release_removed_entity_links(arena, victim_id, &evicted);
    true
}

pub(crate) fn decrement_host_socket(
    arena: &mut GenArena<EntityInstance>,
    host: EntityInstanceId,
    socket: u8,
) {
    if let Some(occupied) = arena
        .get_mut(host)
        .and_then(|h| h.assembly.socket_occupancy.get_mut(usize::from(socket)))
    {
        *occupied = occupied.saturating_sub(1);
    }
}

fn release_removed_entity_links(
    arena: &mut GenArena<EntityInstance>,
    victim_id: EntityInstanceId,
    removed: &EntityInstance,
) {
    if let Some((host, socket)) = removed.carried_by {
        if let Some(owner) = arena.get_mut(host).filter(|e| e.carry == Some(victim_id)) {
            owner.carry = None;
        }
        decrement_host_socket(arena, host, socket);
    } else if let Anchor::Socket { host, socket } = removed.anchor
        && let Some(host_ent) = arena.get_mut(host)
    {
        if host_ent.carry == Some(victim_id) {
            host_ent.carry = None;
        }
        if removed.assembly.parent == Some(host) {
            host_ent
                .assembly
                .filled
                .remove(usize::from(removed.assembly.parent_part));
        } else if removed.assembly.parent.is_none() {
            decrement_host_socket(arena, host, socket);
        }
    }
    release_guests(arena, victim_id, removed);
}
