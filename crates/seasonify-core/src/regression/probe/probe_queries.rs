use crate::geometry::{SurfaceKey, WindowInstanceId};
use crate::render::{
    AtmosphereVisual, DecorVisual, EntityVisual, EntityVisualKind, RainbowArcVisual,
    StormCloudVisual,
};
use crate::world::{DecorKind, EntityCategory};

use super::{FrameProbe, ObservedEntity, ObservedParticle};

impl<'a> FrameProbe<'a> {
    pub(in crate::regression) fn entities(&self) -> Vec<ObservedEntity<'a>> {
        self.frame.entities.iter().map(observe_entity).collect()
    }

    pub(in crate::regression) fn entities_of(&self, catalog_id: &str) -> Vec<ObservedEntity<'a>> {
        self.frame
            .entities
            .iter()
            .filter(|entity| catalog_name(entity) == catalog_id)
            .map(observe_entity)
            .collect()
    }

    pub(in crate::regression) fn entity_count(&self, catalog_id: &str) -> usize {
        self.frame
            .entities
            .iter()
            .filter(|entity| catalog_name(entity) == catalog_id)
            .count()
    }

    pub(in crate::regression) fn entities_with_prefix(
        &self,
        prefix: &str,
    ) -> Vec<ObservedEntity<'a>> {
        self.frame
            .entities
            .iter()
            .filter(|entity| catalog_name(entity).starts_with(prefix))
            .map(observe_entity)
            .collect()
    }

    pub(in crate::regression) fn total_entity_count(&self) -> usize {
        self.frame.entities.len()
    }

    pub(in crate::regression) fn birds(&self) -> Vec<ObservedEntity<'a>> {
        let mut out = Vec::new();
        for ent in &self.frame.entities {
            if ent.category == EntityCategory::Bird {
                out.push(observe_entity(ent));
            }
        }
        out
    }

    pub(in crate::regression) fn bird_count(&self) -> usize {
        self.frame
            .entities
            .iter()
            .filter(|e| e.category == EntityCategory::Bird)
            .count()
    }

    pub(in crate::regression) fn particles(&self) -> Vec<ObservedParticle<'a>> {
        self.frame
            .particles
            .iter()
            .map(|p| ObservedParticle {
                id: &p.appearance.id,
                kind: particle_tag(&p.appearance.id),
                pos: p.pos,
                alpha: p.alpha,
                size: p.radius,
            })
            .collect()
    }

    pub(in crate::regression) fn particles_of(&self, kind: &str) -> Vec<ObservedParticle<'a>> {
        self.particles()
            .into_iter()
            .filter(|p| p.id == kind || p.kind == kind)
            .collect()
    }

    pub(in crate::regression) fn particle_count(&self, kind: &str) -> usize {
        self.frame
            .particles
            .iter()
            .filter(|p| p.appearance.id == kind || particle_tag(&p.appearance.id) == kind)
            .count()
    }

    pub(in crate::regression) fn total_particles(&self) -> usize {
        self.frame.particles.len()
    }

    pub(in crate::regression) fn mean_particle_alpha(&self, kind: &str) -> f32 {
        let mut sum = 0.0_f32;
        let mut count = 0usize;
        for p in &self.frame.particles {
            if p.appearance.id == kind || particle_tag(&p.appearance.id) == kind {
                sum += p.alpha;
                count += 1;
            }
        }
        if count == 0 { 0.0 } else { sum / count as f32 }
    }

    fn ground_cover<'b>(
        &'b self,
        medium: &'b str,
    ) -> impl Iterator<Item = &'b crate::render::CoverVisual> {
        self.frame.cover.iter().filter(move |strip| {
            is_ground_surface(strip.surface)
                && (strip.medium_id == medium
                    || strip.medium_id.strip_prefix("builtin.") == Some(medium))
        })
    }

    pub(in crate::regression) fn taskbar_cover_max_height(&self, medium: &str) -> f32 {
        self.ground_cover(medium)
            .flat_map(|d| d.heights.iter().copied())
            .fold(0.0, f32::max)
    }

    pub(in crate::regression) fn taskbar_cover_sum(&self, medium: &str) -> f32 {
        self.ground_cover(medium)
            .flat_map(|d| d.heights.iter().copied())
            .map(|h| h.max(0.0))
            .sum()
    }

    pub(in crate::regression) fn taskbar_cover_height_at_x(
        &self,
        medium: &str,
        x_local: f32,
    ) -> f32 {
        self.ground_cover(medium)
            .map(|d| sample_polyline_at_x(d.origin_x, d.segment_px, &d.heights, x_local))
            .fold(0.0, f32::max)
    }

    pub(in crate::regression) fn window_snow_max_height(&self, win: WindowInstanceId) -> f32 {
        self.frame
            .cover
            .iter()
            .filter(|d| d.medium_id == "builtin.snow")
            .filter(|d| d.surface == SurfaceKey::Window { id: win })
            .flat_map(|d| d.heights.iter().copied())
            .fold(0.0_f32, f32::max)
    }

    pub(in crate::regression) fn window_snow_sum(&self, win: WindowInstanceId) -> f32 {
        self.frame
            .cover
            .iter()
            .filter(|d| d.medium_id == "builtin.snow")
            .filter(|d| d.surface == SurfaceKey::Window { id: win })
            .flat_map(|d| d.heights.iter().copied())
            .map(|h| h.max(0.0))
            .sum()
    }

    pub(in crate::regression) fn window_snow_height_at_x(
        &self,
        win: WindowInstanceId,
        x_local: f32,
    ) -> f32 {
        self.frame
            .cover
            .iter()
            .filter(|d| d.medium_id == "builtin.snow")
            .filter(|d| d.surface == SurfaceKey::Window { id: win })
            .map(|d| sample_polyline_at_x(d.origin_x, d.segment_px, &d.heights, x_local))
            .fold(0.0_f32, f32::max)
    }

    pub(in crate::regression) fn all_drifts_snow_sum(&self) -> f32 {
        self.frame
            .cover
            .iter()
            .filter(|d| d.medium_id == "builtin.snow")
            .flat_map(|d| d.heights.iter().copied())
            .map(|h| h.max(0.0))
            .sum()
    }

    fn decor_of(&self, kind: DecorKind) -> impl Iterator<Item = &DecorVisual> {
        self.frame
            .decor
            .iter()
            .filter(move |item| item.kind == kind)
    }

    pub(in crate::regression) fn icicle_count(&self) -> usize {
        self.attached_icicle_count() + self.falling_icicle_count()
    }

    pub(in crate::regression) fn falling_icicle_count(&self) -> usize {
        self.frame
            .entities
            .iter()
            .filter(|entity| catalog_name(entity) == "prop.cut-hanger" && entity.state.airborne)
            .count()
    }

    pub(in crate::regression) fn attached_icicle_count(&self) -> usize {
        self.decor_of(DecorKind::Hanger).count()
    }

    pub(in crate::regression) fn max_icicle_length(&self) -> f32 {
        self.decor_of(DecorKind::Hanger)
            .map(DecorVisual::length_px)
            .fold(0.0_f32, f32::max)
    }

    pub(in crate::regression) fn garland_count(&self) -> usize {
        self.decor_of(DecorKind::Strand).count()
    }

    pub(in crate::regression) fn garland_max_horizontal_deflection(&self) -> f32 {
        self.decor_of(DecorKind::Strand)
            .map(|g| g.sway_x_px.abs())
            .fold(0.0_f32, f32::max)
    }

    fn storm_clouds(&self) -> impl Iterator<Item = &StormCloudVisual> {
        self.frame
            .atmosphere
            .iter()
            .filter_map(|layer| match layer {
                AtmosphereVisual::StormCloud(cloud) => Some(cloud),
                _ => None,
            })
    }

    pub(in crate::regression) fn storm_cloud_count(&self) -> usize {
        self.storm_clouds().count()
    }

    pub(in crate::regression) fn max_storm_lightning_alpha(&self) -> f32 {
        self.storm_clouds()
            .map(|c| c.lightning_alpha)
            .fold(0.0_f32, f32::max)
    }

    fn rainbows(&self) -> impl Iterator<Item = &RainbowArcVisual> {
        self.frame
            .atmosphere
            .iter()
            .filter_map(|layer| match layer {
                AtmosphereVisual::Rainbow(arc) => Some(arc),
                _ => None,
            })
    }

    pub(in crate::regression) fn rainbow_count(&self) -> usize {
        self.rainbows().count()
    }

    pub(in crate::regression) fn max_rainbow_center_y(&self) -> Option<f32> {
        self.rainbows().map(|r| r.center.y).reduce(f32::max)
    }

    pub(in crate::regression) fn wind_streak_count(&self) -> usize {
        self.frame
            .atmosphere
            .iter()
            .filter(|layer| matches!(layer, AtmosphereVisual::WindStreaks(_)))
            .count()
    }

    fn frost_corners(&self) -> impl Iterator<Item = &[f32; 4]> {
        self.frame
            .atmosphere
            .iter()
            .filter_map(|layer| match layer {
                AtmosphereVisual::CornerFrost(frost) => Some(&frost.corners),
                _ => None,
            })
    }

    pub(in crate::regression) fn corner_frost_total(&self) -> f32 {
        self.frost_corners().flatten().copied().sum()
    }

    pub(in crate::regression) fn corner_frost_at(&self, corner_idx: usize) -> f32 {
        self.frost_corners()
            .filter_map(|corners| corners.get(corner_idx))
            .copied()
            .sum()
    }

    pub(in crate::regression) fn sound_wave_count(&self) -> usize {
        self.frame
            .atmosphere
            .iter()
            .filter(|layer| matches!(layer, AtmosphereVisual::WaveArc(_)))
            .count()
    }
}

const fn is_ground_surface(surface: SurfaceKey) -> bool {
    matches!(
        surface,
        SurfaceKey::Taskbar { .. } | SurfaceKey::MonitorBottomEdge { .. }
    )
}

fn sample_polyline_at_x(origin_x: f32, segment_px: f32, heights: &[f32], x_local: f32) -> f32 {
    if heights.is_empty() || segment_px <= 0.0 || !x_local.is_finite() {
        return 0.0;
    }
    let rel = x_local - origin_x;
    if rel < 0.0 {
        return 0.0;
    }
    let idx = (rel / segment_px).floor() as usize;
    heights.get(idx).copied().unwrap_or(0.0).max(0.0)
}

fn particle_tag(id: &str) -> &str {
    match id.strip_prefix("builtin.").unwrap_or(id) {
        "snowflake" => "snow",
        "snow-slab" | "snow-spray" => "slab",
        "ice-shard" => "ice_shard",
        "raindrop" | "water-drip" => "rain",
        "grass-clipping" => "grass_clipping",
        "sakura-petal" => "petal",
        "dandelion-seed" => "seed",
        "wood-chip" | "wood_chip" => "spark",
        "chirp-note" => "chirp_note",
        name => name,
    }
}

fn catalog_name(src: &EntityVisual) -> std::borrow::Cow<'_, str> {
    if src.entity_id.starts_with("prop.snowball-") {
        "prop.snowball".into()
    } else {
        src.entity_id.as_ref().into()
    }
}

fn observe_entity(src: &EntityVisual) -> ObservedEntity<'_> {
    let mut out = ObservedEntity::base(catalog_name(src).into_owned(), src.pos, src.z_layer);
    out.tags = src.tags;
    out.carrying_kind = src.attachment.as_deref();
    out.facing_right = src.facing_right;
    out.scale = src.scale;
    out.rotation_rad = src.rotation_rad;
    out.stage = src.stage;
    match &src.visual {
        EntityVisualKind::Sprite { col, .. }
            if src.state.pose_tag.is_none() && src.state.charges.is_none() && src.stage == 0 =>
        {
            out.stage = (*col).min(255) as u8;
            out.pose_tag = "sprite";
        }
        _ => observe_pose(&src.state, &mut out),
    }
    out
}

fn observe_pose<'a>(state: &'a crate::render::EntityVisualState, out: &mut ObservedEntity<'a>) {
    use crate::world::AnimSlot;
    if let Some(count) = state.charges {
        out.stage = count;
        out.part_count = usize::from(count);
    }
    if let Some(count) = state.part_count {
        out.part_count = usize::from(count);
    }
    out.emerge_frac = state.emerge_frac.unwrap_or(1.0);
    out.airborne = state.airborne;
    out.pose_tag = if let Some(tag) = state.pose_tag.as_deref() {
        out.happy = matches!(tag, "happy" | "waving");
        out.sleeping = tag == "sleeping";
        out.charging = tag == "charging";
        out.sheltered = tag == "sheltered";
        tag
    } else if let Some(fraction) = state.emerge_frac {
        out.sheltered = fraction <= 0.15;
        if out.sheltered {
            "burrowed"
        } else {
            "crawling"
        }
    } else {
        out.sheltered = state.motion_slot == Some(AnimSlot::Sleep);
        match state.motion_slot {
            Some(AnimSlot::Sleep) => "sheltered",
            Some(AnimSlot::Airborne) => "hopping",
            Some(AnimSlot::Crouch) => "crouching",
            Some(_) => "resting",
            None if state.airborne => "flying",
            None => "rig",
        }
    };
}
