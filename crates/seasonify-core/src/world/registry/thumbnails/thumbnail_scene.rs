use super::*;

pub(super) const THUMB_W: u32 = 96;

pub(super) const THUMB_H: u32 = 72;

#[derive(Default)]
pub(super) struct ThumbnailScene {
    pub(super) dpi_x: u32,
    pub(super) drift_y: f32,
    pub(super) rooted: bool,
    pub(super) entities: Vec<EntityVisual>,
}

pub(crate) fn render_entity_thumbnail(
    painter: &mut WinterScenePainter,
    registry: &ContentRegistry,
    atlas: Option<&DecodedAtlas>,
    ent: &EntityDef,
) -> Option<EntityPreviewData> {
    let mut surf = SoftwareSurface::new(THUMB_W, THUMB_H);
    if !draw_sprite_thumbnail(&mut surf, registry, atlas, ent) {
        let mut scene = ThumbnailScene {
            dpi_x: 96,
            drift_y: 60.0,
            rooted: ent.is_rooted_ground_cover(),
            ..ThumbnailScene::default()
        };
        populate_thumbnail_scene(&mut scene, registry, ent)?;
        let frame = build_thumbnail_frame(scene, registry);
        painter.draw(&frame, &mut surf).ok()?;
    }
    let png = surf.to_compressed_png_over_bg(186, 198, 212);
    if png.len() > MAX_PREVIEW_PNG_BYTES {
        return None;
    }
    Some(EntityPreviewData {
        entity_id: ent.id.clone(),
        width_px: THUMB_W as u16,
        height_px: THUMB_H as u16,
        png_base64: encode_base64(&png),
    })
}

fn idle_preview_cell(registry: &ContentRegistry, ent: &EntityDef) -> (u16, u16) {
    let Some(clip_id) = ent.anim_map.get(&AnimSlot::Idle) else {
        return (0, 0);
    };
    registry
        .clip_by_name(clip_id)
        .and_then(|(_, clip)| clip.sprite_frames.first())
        .map_or((0, 0), |f| (f.col, f.row))
}

fn cell_opaque_bbox(
    atlas: &DecodedAtlas,
    col: u16,
    row: u16,
    frame_w: u16,
    frame_h: u16,
) -> [f32; 4] {
    let cw = u32::from(frame_w.max(1));
    let ch = u32::from(frame_h.max(1));
    let x0 = u32::from(col).saturating_mul(cw).min(atlas.width_px);
    let y0 = u32::from(row).saturating_mul(ch).min(atlas.height_px);
    let x1 = x0.saturating_add(cw).min(atlas.width_px);
    let y1 = y0.saturating_add(ch).min(atlas.height_px);
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (x1, y1, x0, y0);
    let stride = atlas.width_px as usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = ((y as usize) * stride + (x as usize)) * 4 + 3;
            if atlas.bgra_premul.get(idx).copied().unwrap_or(0) >= 18 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x + 1);
                max_y = max_y.max(y + 1);
            }
        }
    }
    if max_x > min_x && max_y > min_y {
        [
            min_x as f32,
            min_y as f32,
            (max_x - min_x) as f32,
            (max_y - min_y) as f32,
        ]
    } else {
        [
            x0 as f32,
            y0 as f32,
            x1.saturating_sub(x0).max(1) as f32,
            y1.saturating_sub(y0).max(1) as f32,
        ]
    }
}

fn draw_sprite_thumbnail(
    surf: &mut SoftwareSurface,
    registry: &ContentRegistry,
    atlas: Option<&DecodedAtlas>,
    ent: &EntityDef,
) -> bool {
    let VisualAssetRef::SpriteSheet {
        frame_w_px,
        frame_h_px,
        pixel_art,
        ..
    } = &ent.visual
    else {
        return false;
    };
    let Some(atlas) = atlas else {
        return false;
    };
    let (col, row) = idle_preview_cell(registry, ent);
    let src = cell_opaque_bbox(atlas, col, row, *frame_w_px, *frame_h_px);
    let fit_scale = ((THUMB_W as f32 - 6.0) / src[2].max(1.0))
        .min((THUMB_H as f32 - 6.0) / src[3].max(1.0))
        .clamp(0.05, 4.0);
    let dw = (src[2] * fit_scale).max(1.0);
    let dh = (src[3] * fit_scale).max(1.0);
    let dx = (THUMB_W as f32 - dw) * 0.5;
    let dy = (THUMB_H as f32 - dh) * 0.5;
    surf.draw_sprite(
        atlas,
        SpriteDrawParams {
            tint: None,
            src_px: src,
            dst_px: [dx, dy, dw, dh],
            rotation_rad: 0.0,
            flip_x: false,
            alpha: 1.0,
            nearest_neighbor: *pixel_art,
        },
    )
}

fn populate_thumbnail_scene(
    scene: &mut ThumbnailScene,
    registry: &ContentRegistry,
    ent: &EntityDef,
) -> Option<()> {
    match &ent.visual {
        VisualAssetRef::SpriteSheet { .. } => None,
        VisualAssetRef::ProceduralRig { .. } => {
            if scene.rooted {
                return Some(());
            }
            if let Some(visual) = registry.preview_rig(ent, 0.0, RenderThemeId::CompactCozy) {
                let (pos, scale) = thumbnail_placement(ent, scene.drift_y, &visual);
                let mut item = EntityVisual::preview(registry, &ent.id, pos, scale, visual)?;
                item.z_layer = 10;
                scene.entities.push(item);
                return Some(());
            }
            None
        }
    }
}

fn thumbnail_placement(
    ent: &EntityDef,
    baseline: f32,
    visual: &EntityVisualKind,
) -> (LocalPointPx, f32) {
    if matches!(ent.locomotion, LocomotionSpec::Wheeled { .. })
        && let EntityVisualKind::Rig {
            rig, palette, pose, ..
        } = visual
        && let Some([left, top, right, bottom]) =
            crate::world::rig_painter::rig_bounds(&crate::world::RigDrawContext {
                rig,
                pose,
                origin: LocalPointPx { x: 0.0, y: 0.0 },
                scale: 1.0,
                palette_overrides: palette,
                entity_palette_by_theme: None,
                theme: RenderThemeId::CompactCozy,
                flip_x: false,
            })
    {
        let scale = ((THUMB_W as f32 - 4.0) / (right - left).max(1.0))
            .min((baseline - 2.0) / (bottom - top).max(1.0))
            .min(1.0);
        let x = THUMB_W as f32 * 0.5 - (left + right) * 0.5 * scale;
        return (
            LocalPointPx {
                x,
                y: baseline - bottom * scale,
            },
            scale,
        );
    }
    let (y, scale) = rig_thumbnail_placement(ent, baseline);
    (
        LocalPointPx {
            x: THUMB_W as f32 * 0.5,
            y,
        },
        scale,
    )
}

fn rig_thumbnail_placement(ent: &EntityDef, baseline: f32) -> (f32, f32) {
    if let Some(layout) = ent.spawn.window_layout {
        if layout.offset_y_dip > 0.0 {
            return (THUMB_H as f32 * 0.5, 1.35);
        }
        let scale =
            ((baseline - 2.0) / ent.size_dip[1]).min((THUMB_W as f32 - 6.0) / ent.size_dip[0]);
        return (baseline, scale.min(1.4));
    }
    let centered = matches!(
        ent.locomotion,
        LocomotionSpec::FreeFlyer { .. }
            | LocomotionSpec::Percher {
                can_cling_vertical: true,
                ..
            }
            | LocomotionSpec::StaticAnchored {
                stable_window_pin: true,
                ..
            }
    );
    (
        if centered {
            THUMB_H as f32 * 0.5
        } else {
            baseline - 2.0
        },
        1.35,
    )
}
