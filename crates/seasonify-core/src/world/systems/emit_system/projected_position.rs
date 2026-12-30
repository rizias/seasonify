use super::*;

pub(super) fn projected_position(
    monitor: &MonitorState,
    monitors: &[MonitorState],
    def: &EntityDef,
    ent: &EntityInstance,
    scale: f32,
) -> Option<LocalPointPx> {
    let [x, y] = ent.kin.pos;
    if matches!(ent.loco, LocomotionState::Perching(_)) {
        let owner = monitors.iter().find(|m| m.id == ent.monitor)?;
        let x = x + (owner.bounds.left - monitor.bounds.left) as f32;
        let s = monitor_dpi_scale(monitor);
        let rig_lift = if matches!(def.visual, VisualAssetRef::ProceduralRig { .. }) {
            6.0 * s
        } else {
            0.0
        };
        let y = y + (owner.bounds.top - monitor.bounds.top) as f32 - rig_lift;
        let margin = 24.0 * s;
        return (x >= -margin
            && x < monitor.bounds.width() as f32 + margin
            && y >= -margin
            && y < monitor.bounds.height() as f32 + margin)
            .then_some(LocalPointPx { x, y });
    }
    if ent.monitor == monitor.id {
        return Some(LocalPointPx { x, y });
    }
    let owner = monitors.iter().find(|m| m.id == ent.monitor)?;
    if !super::super::locomotion_system::share_ground_seam(owner, monitor) {
        return None;
    }
    let offset = x + (owner.bounds.left - monitor.bounds.left) as f32;
    let margin = def.size_dip[0] * monitor_dpi_scale(owner) * scale;
    (offset >= -margin && offset <= monitor.bounds.width() as f32 + margin).then_some(
        LocalPointPx {
            x: offset,
            y: super::super::system_ctx::monitor_ground_local_y(monitor),
        },
    )
}

pub(super) fn entity_pose(
    ent: &EntityInstance,
    rig: &RigDef,
    bones: Vec<EvaluatedBone>,
    registry: &ContentRegistry,
    compiled: &crate::world::CompiledEntityDef,
) -> EvaluatedPose {
    let sample = ent.anim.sample.evaluate(registry, compiled);
    let mut pose = evaluate_into(&sample, rig.bones.len(), bones);
    if matches!(
        ent.loco,
        LocomotionState::Ballistic { .. } | LocomotionState::Retained { .. }
    ) {
        rotate_root_bones(&mut pose, rig, ent.kin.rotation_rad);
        if let Some(cut) = ent.loco.cut_piece() {
            for bone in &mut pose.bones {
                if rig.bones[usize::from(bone.bone_index)].parent.is_none() {
                    bone.scale = cut.scale;
                }
            }
        }
    }
    pose
}

pub(super) fn percher_sprite_plastics(
    ent: &EntityInstance,
    def: &EntityDef,
    ent_scale: f32,
    dpi_scale: f32,
) -> (f32, [f32; 2], f32) {
    use crate::world::entity::perch::PerchActivity;
    use crate::world::{EventPhase, LocomotionSpec, MotionIntent, PercherGroundGait};
    use std::f32::consts::{PI, TAU};
    let (LocomotionState::Perching(m), VisualAssetRef::SpriteSheet { frame_h_px, .. }) =
        (ent.loco, &def.visual)
    else {
        return (0.0, [1.0, 1.0], 0.0);
    };
    let locked_in_place = ent.brain.active.is_some_and(|act| {
        matches!(act.phase, EventPhase::Perform | EventPhase::Transferring)
            && matches!(act.intent, MotionIntent::HoldInPlace)
    });
    if locked_in_place {
        return (0.0, [1.0, 1.0], 0.0);
    }
    let walks_on_ground = matches!(
        def.locomotion,
        LocomotionSpec::Percher {
            ground_gait: PercherGroundGait::Walk,
            ..
        }
    );
    let dir = if ent.kin.facing_right { 1.0 } else { -1.0 };
    match m.state {
        PerchActivity::Perched
        | PerchActivity::OnSocket
        | PerchActivity::Sleeping
        | PerchActivity::Digging => (0.0, [1.0, 1.0], 0.0),
        PerchActivity::Pecking => {
            if walks_on_ground {
                return (0.0, [1.0, 1.0], 0.0);
            }
            let u = m.anim_phase.rem_euclid(TAU) / TAU;
            let strike = if u < 0.38 {
                ((u / 0.38) * PI).sin()
            } else {
                0.0
            };
            (
                0.0,
                [1.0 + 0.03 * strike, 1.0 - 0.03 * strike],
                dir * 0.28 * strike,
            )
        }
        PerchActivity::Walking | PerchActivity::HoppingToCursor => {
            if walks_on_ground {
                return (0.0, [1.0, 1.0], 0.0);
            }
            let u = m.anim_phase.rem_euclid(TAU) / TAU;
            if u < 0.16 {
                let c = ((u / 0.16) * PI).sin();
                (0.0, [1.0 + 0.025 * c, 1.0 - 0.035 * c], 0.0)
            } else if u <= 0.68 {
                let p = (u - 0.16) / 0.52;
                let lift = 4.0 * p * (1.0 - p) * 4.6 * dpi_scale;
                (lift, [1.0, 1.0], dir * (-0.09 * (1.0 - 2.0 * p)))
            } else {
                let l = (((u - 0.68) / 0.32) * PI).sin();
                (0.0, [1.0 + 0.02 * l, 1.0 - 0.025 * l], 0.0)
            }
        }
        PerchActivity::Flying | PerchActivity::ToSocket => {
            let dh = f32::from(*frame_h_px) * ent_scale * dpi_scale;
            let climb = (ent.kin.vel[1]).atan2(ent.kin.vel[0].abs().max(60.0)) * 0.30;
            let tilt = (dir * climb).clamp(-0.22, 0.22);
            (-0.24 * dh, [1.0, 1.0], tilt)
        }
    }
}

fn resolve_worn_head_visual(
    ent: &EntityInstance,
    head_anchors: Option<&crate::world::HeadAnchorMap>,
    pose: &crate::world::PoseBuf,
    registry: &ContentRegistry,
) -> Option<crate::render::WornHeadVisual> {
    let worn_def_id = ent.worn_def?;
    let anchor = head_anchors?.resolve(pose.sprite_row, pose.sprite_col)?;
    let worn_def = registry.entity_by_id(worn_def_id)?;
    let worn_compiled = registry.compiled_by_id(worn_def_id)?;
    let VisualAssetRef::SpriteSheet {
        frame_w_px,
        frame_h_px,
        ..
    } = worn_def.visual
    else {
        return None;
    };
    let sheet_id = worn_compiled.sprite_sheet_id?;
    Some(crate::render::WornHeadVisual {
        atlas: registry.atlas(sheet_id).cloned(),
        frame_w_px,
        frame_h_px,
        head_uv: [anchor.u, anchor.v],
        scale: anchor.scale,
        rot_rad: anchor.rot_deg.to_radians(),
    })
}

pub(super) struct EmitExtras {
    pub(super) bones: Vec<EvaluatedBone>,
    pub(super) squash: [f32; 2],
    pub(super) has_delivery: bool,
}

pub(super) fn build_entity_visual(
    ent: &EntityInstance,
    compiled: &crate::world::registry::CompiledEntityDef,
    def: &EntityDef,
    registry: &ContentRegistry,
    theme: RenderThemeId,
    extras: EmitExtras,
) -> Option<EntityVisualKind> {
    let EmitExtras {
        bones,
        squash,
        has_delivery: has_delivery_attachment,
    } = extras;
    match &def.visual {
        VisualAssetRef::ProceduralRig { .. } => {
            let rig = registry.shared_rig(compiled.rig_id?)?;
            if ent.assembly.motion == ConstructionMotion::Building {
                let bp = registry.blueprint(compiled.blueprint_id?)?;
                let state = AssemblyPose {
                    filled: ent.assembly.filled,
                    stage: ent.life.stage,
                    wave: ent.assembly_wave(),
                    rotation: ent.kin.rotation_rad,
                };
                return assembly_visual(registry, def, bp, state, theme, bones);
            }
            Some(EntityVisualKind::Rig {
                rig: rig.clone(),
                palette: compiled.appearance.resolve(ent.life.stage, theme).clone(),
                pose: entity_pose(ent, rig, bones, registry, compiled),
            })
        }
        VisualAssetRef::SpriteSheet {
            frame_w_px,
            frame_h_px,
            pixel_art,
            attachment_offset_dip,
            head_anchors,
            ..
        } => {
            let sheet = compiled.sprite_sheet_id?;
            let pose = ent.anim.sample.evaluate(registry, compiled);
            let attachment_rig = has_delivery_attachment
                .then_some(compiled.attachment_rig_id)
                .flatten()
                .and_then(|rid| registry.shared_rig(rid))
                .cloned();
            let worn_head = resolve_worn_head_visual(ent, head_anchors.as_ref(), &pose, registry);
            Some(EntityVisualKind::Sprite {
                sheet,
                atlas: registry.atlas(sheet).cloned(),
                frame_w_px: *frame_w_px,
                frame_h_px: *frame_h_px,
                col: pose.sprite_col,
                row: pose.sprite_row,
                pixel_art: *pixel_art,
                squash,
                attachment_rig,
                attachment_offset_dip: *attachment_offset_dip,
                worn_head,
            })
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct AssemblyPose {
    pub filled: PartMask,
    pub stage: u8,
    pub wave: f32,
    pub rotation: f32,
}

fn pose_bone(pose: &mut EvaluatedPose, index: u8) -> &mut EvaluatedBone {
    let pos = pose
        .bones
        .iter()
        .position(|b| b.bone_index == index)
        .unwrap_or_else(|| {
            pose.bones.push(EvaluatedBone {
                bone_index: index,
                offset: [0.0; 2],
                rotation_rad: 0.0,
                scale: [1.0; 2],
                alpha: 1.0,
            });
            pose.bones.len() - 1
        });
    &mut pose.bones[pos]
}

pub(crate) fn rotate_root_bones(pose: &mut EvaluatedPose, rig: &RigDef, angle: f32) {
    for (idx, bone) in rig.bones.iter().enumerate() {
        if bone.parent.is_none() {
            pose_bone(pose, idx as u8).rotation_rad += angle;
        }
    }
}

pub(crate) fn assembly_visual(
    registry: &ContentRegistry,
    def: &EntityDef,
    blueprint: &BlueprintDef,
    state: AssemblyPose,
    theme: RenderThemeId,
    mut bones: Vec<EvaluatedBone>,
) -> Option<EntityVisualKind> {
    let compiled = registry.compiled_for(&def.id)?;
    let rig = registry.shared_rig(compiled.rig_id?)?;
    bones.clear();
    let mut pose = EvaluatedPose {
        bones,
        ..EvaluatedPose::default()
    };
    for (slot, time) in [
        (AnimSlot::Move, state.rotation),
        (AnimSlot::Interact, state.wave),
    ] {
        let Some(clip) = compiled
            .anim_slots
            .get(&slot)
            .and_then(|id| registry.clip(*id))
        else {
            continue;
        };
        for track in &clip.bone_tracks {
            if let Some(idx) = rig.bone_index(&track.bone)
                && let Some(key) = track.sample_with_travel(time, Some(state.rotation))
            {
                let bone = pose_bone(&mut pose, idx);
                bone.offset = key.offset;
                bone.rotation_rad = key.rotation_deg.to_radians();
                bone.scale = key.scale;
                bone.alpha = key.alpha;
            }
        }
    }
    for (idx, part) in blueprint.parts.iter().enumerate() {
        if !state.filled.contains(idx)
            && let Some(bone) = part.socket.bone.as_deref().and_then(|b| rig.bone_index(b))
        {
            pose_bone(&mut pose, bone).alpha = 0.0;
        }
    }
    Some(EntityVisualKind::Rig {
        rig: rig.clone(),
        palette: compiled.appearance.resolve(state.stage, theme).clone(),
        pose,
    })
}

pub(super) type SharedPalette = Arc<BTreeMap<String, crate::ColorRgba>>;

pub(super) type ThemePalettes = [SharedPalette; 3];

#[derive(Clone, Debug)]
pub(crate) struct EntityAppearance {
    pub(crate) catalog_id: Arc<str>,
    pub(super) base: ThemePalettes,
    pub(super) stages: Vec<(u8, ThemePalettes)>,
}
