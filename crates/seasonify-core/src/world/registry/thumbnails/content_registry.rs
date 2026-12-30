use super::*;

impl ContentRegistry {
    pub(crate) fn preview_rig(
        &self,
        ent: &EntityDef,
        cycle: f32,
        theme: RenderThemeId,
    ) -> Option<EntityVisualKind> {
        let slot = match ent.locomotion {
            LocomotionSpec::Wheeled { .. } if ent.anim_map.contains_key(&AnimSlot::Move) => {
                let clip = self.clip_by_name(ent.anim_map.get(&AnimSlot::Move)?)?.1;
                let elapsed = cycle.rem_euclid(1.0) * clip.duration_sec;
                return self.preview_wheeled_rig(ent, elapsed, None, theme);
            }
            LocomotionSpec::FreeFlyer { .. } => AnimSlot::Airborne,
            LocomotionSpec::Percher {
                can_cling_vertical: true,
                ..
            } => AnimSlot::Climb,
            _ => AnimSlot::Idle,
        };
        let stage = ent
            .spawn
            .positions
            .first()
            .and_then(|position| position.initial_stage.as_ref())
            .and_then(|name| {
                ent.lifecycle
                    .as_ref()?
                    .stages
                    .iter()
                    .position(|stage| &stage.id == name)
            })
            .and_then(|index| u8::try_from(index).ok())
            .unwrap_or_default();
        self.preview_rig_pose(ent, slot, cycle.rem_euclid(1.0), stage, 1.0, theme)
    }

    pub(super) fn preview_sprite_visual(
        &self,
        ent: &EntityDef,
        clip: Option<&crate::world::AnimationClip>,
        time_sec: f32,
    ) -> Option<EntityVisualKind> {
        let VisualAssetRef::SpriteSheet {
            frame_w_px,
            frame_h_px,
            pixel_art,
            ..
        } = &ent.visual
        else {
            return None;
        };
        let sheet = self.compiled_for(&ent.id)?.sprite_sheet_id?;
        let atlas = self.atlas(sheet)?.clone();
        let mut pose = PoseBuf::IDENTITY;
        if let Some(clip) = clip {
            sample_clip_into_pose_buf(clip, None, time_sec, &mut pose);
        }
        Some(EntityVisualKind::Sprite {
            sheet,
            atlas: Some(atlas),
            frame_w_px: *frame_w_px,
            frame_h_px: *frame_h_px,
            col: pose.sprite_col,
            row: pose.sprite_row,
            pixel_art: *pixel_art,
            squash: [1.0, 1.0],
            attachment_rig: None,
            attachment_offset_dip: [0.0, 0.0],
            worn_head: None,
        })
    }

    pub(crate) fn preview_rig_pose(
        &self,
        ent: &EntityDef,
        slot: AnimSlot,
        progress: f32,
        stage: u8,
        exposure: f32,
        theme: RenderThemeId,
    ) -> Option<EntityVisualKind> {
        if matches!(ent.locomotion, LocomotionSpec::StaticAnchored { .. }) {
            let charges = self.compiled_for(&ent.id)?.max_charges;
            let duration = self
                .anchored_clip(ent, stage)
                .map_or(1.0, |clip| clip.duration_sec);
            return self.preview_anchored_rig(ent, stage, charges, 0.0, progress * duration, theme);
        }
        let compiled = self.compiled_for(&ent.id)?;
        let stage_clip = compiled
            .stages
            .get(usize::from(stage))
            .and_then(|st| st.anim_slots.get(&slot).copied().or(st.clip))
            .and_then(|cid| self.clip(cid));
        let clip = stage_clip.or_else(|| {
            ent.anim_map
                .get(&slot)
                .or_else(|| ent.anim_map.get(&AnimSlot::Idle))
                .and_then(|name| self.clip_by_name(name))
                .map(|(_, clip)| clip)
        });
        if matches!(ent.visual, VisualAssetRef::SpriteSheet { .. }) {
            let time_sec = clip.map_or(0.0, |c| progress.clamp(0.0, 1.0) * c.duration_sec);
            return self.preview_sprite_visual(ent, clip, time_sec);
        }
        let VisualAssetRef::ProceduralRig { rig_id, .. } = &ent.visual else {
            return None;
        };
        let rig = self.shared_rig(*self.rig_index.get(rig_id)?)?;
        let mut pose = PoseBuf::IDENTITY;
        if let Some(clip) = clip {
            let time_sec = progress.clamp(0.0, 1.0) * clip.duration_sec;
            sample_clip_into_pose_buf(clip, Some(rig), time_sec, &mut pose);
        }
        let emerge_frac =
            matches!(ent.locomotion, LocomotionSpec::Crawler { .. }).then_some(exposure);
        if let (Some(fraction), Some(def)) = (emerge_frac, self.compiled_for(&ent.id)) {
            sample_emergence_pose(self, def, rig, fraction, &mut pose);
        }
        Some(EntityVisualKind::Rig {
            rig: rig.clone(),
            palette: compiled.appearance.resolve(stage, theme).clone(),
            pose: pose_buf_to_evaluated(&pose, rig.bones.len()),
        })
    }

    pub(crate) fn preview_wheeled_rig(
        &self,
        ent: &EntityDef,
        elapsed: f32,
        travel_angle: Option<f32>,
        theme: RenderThemeId,
    ) -> Option<EntityVisualKind> {
        let compiled = self.compiled_for(&ent.id)?;
        let rig = self.shared_rig(compiled.rig_id?)?;
        let clip = self.clip(*compiled.anim_slots.get(&AnimSlot::Move)?)?;
        let mut pose = PoseBuf::IDENTITY;
        sample_clip_with_travel(clip, Some(rig), elapsed, travel_angle, &mut pose);
        Some(EntityVisualKind::Rig {
            rig: rig.clone(),
            palette: compiled.appearance.resolve(0, theme).clone(),
            pose: pose_buf_to_evaluated(&pose, rig.bones.len()),
        })
    }

    pub(super) fn anchored_clip(
        &self,
        ent: &EntityDef,
        stage: u8,
    ) -> Option<&crate::world::AnimationClip> {
        let compiled = self.compiled_for(&ent.id)?;
        let clip = compiled
            .stages
            .get(usize::from(stage))
            .and_then(|s| s.clip)
            .or_else(|| compiled.anim_slots.get(&AnimSlot::Idle).copied())?;
        self.clip(clip)
    }

    pub(crate) fn preview_anchored_rig(
        &self,
        ent: &EntityDef,
        stage: u8,
        charges: u8,
        displacement: f32,
        elapsed_sec: f32,
        theme: RenderThemeId,
    ) -> Option<EntityVisualKind> {
        let compiled = self.compiled_for(&ent.id)?;
        let clip = self.anchored_clip(ent, stage);
        if matches!(ent.visual, VisualAssetRef::SpriteSheet { .. }) {
            let is_idle = clip.is_some_and(|c| {
                compiled
                    .anim_slots
                    .get(&AnimSlot::Idle)
                    .and_then(|cid| self.clip(*cid))
                    .is_some_and(|idle| idle.id == c.id)
            });
            if is_idle
                && let Some(ch_clip) = compiled
                    .anim_slots
                    .get(&AnimSlot::Charges)
                    .and_then(|cid| self.clip(*cid))
                && !ch_clip.sprite_frames.is_empty()
            {
                let frac = f32::from(charges) / f32::from(compiled.max_charges.max(1));
                return self.preview_sprite_visual(ent, Some(ch_clip), frac * ch_clip.duration_sec);
            }
            let t = clip.map_or(0.0, |c| advance_clip_clock(0.0, elapsed_sec, c).2);
            return self.preview_sprite_visual(ent, clip, t);
        }
        let rig = self.shared_rig(compiled.rig_id?)?;
        let mut pose = PoseBuf::IDENTITY;
        if let Some(clip) = clip {
            let (_, _, t) = advance_clip_clock(0.0, elapsed_sec, clip);
            sample_clip_into_pose_buf(clip, Some(rig), t, &mut pose);
        }
        sample_anchored_channels(self, compiled, rig, charges, |_| displacement, &mut pose);
        Some(EntityVisualKind::Rig {
            rig: rig.clone(),
            palette: compiled.appearance.resolve(stage, theme).clone(),
            pose: pose_buf_to_evaluated(&pose, rig.bones.len()),
        })
    }
}

pub(super) fn build_thumbnail_frame(
    scene: ThumbnailScene,
    registry: &ContentRegistry,
) -> MonitorFrame {
    let style = if scene.rooted {
        SurfaceRenderStyle::GrassBlades
    } else {
        SurfaceRenderStyle::SmoothDrift
    };
    let mut cover = Vec::new();
    if let Some((_, def)) = registry
        .surface_media()
        .find(|(_, def)| def.render_style == style)
    {
        let (x, y, segment, heights) = if scene.rooted {
            (
                8.0,
                62.0,
                4.8,
                vec![
                    12.0, 19.0, 25.0, 21.0, 31.0, 24.0, 34.0, 28.0, 33.0, 22.0, 28.0, 21.0, 24.0,
                    16.0, 18.0, 11.0,
                ],
            )
        } else {
            (6.0, scene.drift_y, 6.0, vec![4.0; 14])
        };
        let mut strip = CoverVisual::new(
            def,
            RenderThemeId::CompactCozy,
            SurfaceKey::Taskbar {
                monitor: MonitorInstanceId(1),
            },
            LocalPointPx { x, y },
            segment,
            heights,
        );
        strip.wind_phase = 0.7;
        strip.sway_amp = 3.4 * def.sway_wind_factor;
        cover.push(strip);
    }
    MonitorFrame {
        target: MonitorInstanceId(1),
        topology_epoch: 1,
        width_px: THUMB_W,
        height_px: THUMB_H,
        dpi: Dpi {
            x: scene.dpi_x,
            y: scene.dpi_x,
        },
        theme: RenderThemeId::CompactCozy,
        clear_surface: false,
        cover,
        particles: Vec::new(),
        decor: Vec::new(),
        entities: scene.entities,
        atmosphere: Vec::new(),
    }
}

pub(crate) fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map_or(0, u32::from);
        let b2 = chunk.get(2).copied().map_or(0, u32::from);
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}
