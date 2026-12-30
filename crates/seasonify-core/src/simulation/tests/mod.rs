mod assembly_fixtures;
mod ecosystem_v2;
mod physics;
mod weather_and_snowman;

use super::*;
use crate::geometry::{DisplayKey, Dpi, WindowGeometry, WindowSurface};

pub(super) fn make_monitor(id: u32, key: &str, left: i32) -> MonitorState {
    MonitorState {
        id: MonitorInstanceId(id),
        display_key: DisplayKey(key.into()),
        friendly_name: key.into(),
        bounds: DesktopRectPx::new(left, 0, left + 1920, 1080),
        work_area: DesktopRectPx::new(left, 0, left + 1920, 1040),
        taskbar_rect: Some(DesktopRectPx::new(left, 1040, left + 1920, 1080)),
        dpi: Dpi::default(),
    }
}

pub(super) fn make_win(token: u64, rect: DesktopRectPx, foreground: bool) -> WindowSurface {
    WindowSurface {
        id: WindowInstanceId {
            token,
            generation: 1,
        },
        geometry: WindowGeometry {
            visible_frame: rect,
            client_rect: None,
        },
        is_own_overlay: false,
        is_shell_desktop: false,
        is_cloaked: false,
        is_minimized: false,
        is_foreground: foreground,
        is_maximized_with_chrome: false,
    }
}

pub(super) fn pose(entity: &crate::render::EntityVisual) -> &str {
    entity.state.pose_tag.as_deref().unwrap_or_default()
}

pub(super) fn first_percher(world: &SimulationWorld) -> &crate::world::EntityInstance {
    match world
        .world_arena()
        .entities()
        .iter()
        .find(|(_, ent)| matches!(ent.loco, crate::world::LocomotionState::Perching(_)))
    {
        Some((_, ent)) => ent,
        None => panic!("expected a live percher"),
    }
}

pub(super) fn current_flight(
    world: &SimulationWorld,
) -> Option<crate::world::entity::perch::FlightArc> {
    match first_percher(world).loco {
        crate::world::LocomotionState::Perching(m) => m.flight,
        _ => None,
    }
}

#[test]
fn reused_frames_match_owned_snapshots_across_desktop_and_pack_changes() {
    let mut obs = DesktopObservation {
        monitors: vec![make_monitor(1, "one", 0), make_monitor(2, "two", 1920)],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(40, 100, 800, 900), true),
            make_win(2, DesktopRectPx::new(200, 300, 1600, 900), false),
        ],
        topology_epoch: 1,
        ..Default::default()
    };
    let mut prefs = AppPreferences::default();
    let mut scene = crate::PresetDefinition::new_year().spec;
    scene.climate_mode = crate::ClimateMode::Sandbox;
    scene.bird_count = 25;
    let mut world = SimulationWorld::new(2026);
    let mut reference = world.clone();
    let mut frames = Vec::new();
    for tick_index in 1..=90 {
        obs.seq = tick_index;
        match tick_index {
            12 => obs.windows_front_to_back.swap(0, 1),
            18 => obs.windows_front_to_back[0].geometry.visible_frame.left += 225,
            25 => obs.windows_front_to_back[1].is_minimized = true,
            31 => prefs.user_paused = true,
            33 => prefs.user_paused = false,
            40 => {
                obs.topology_epoch += 1;
                obs.monitors.remove(0);
                obs.monitors[0].dpi.x = 144;
            }
            46 => scene.theme = crate::RenderThemeId::PixelArt,
            54 => {
                let registry = Arc::new(ContentRegistry::with_built_ins());
                world.set_content_registry(registry.clone());
                reference.set_content_registry(registry);
            }
            65 => {
                obs.topology_epoch += 1;
                obs.monitors.push(make_monitor(1, "one", 0));
            }
            _ => {}
        }
        let tick = FixedTick {
            tick_index,
            dt_sec: FixedTick::HZ_60,
        };
        let input = SimInput {
            observation: &obs,
            preferences: &prefs,
            active_scene: &scene,
        };
        reference.layout = Arc::default();
        let snapshot = reference.step(tick, &input);
        world.step_into(tick, &input, &mut frames);
        assert_eq!(frames, snapshot, "tick {tick_index}");
        if tick_index == 31 {
            assert!(frames.iter().all(|f| f.clear_surface
                && f.entities.is_empty()
                && f.particles.is_empty()
                && f.decor.is_empty()
                && f.cover.is_empty()
                && f.atmosphere.is_empty()));
        }
    }
}
