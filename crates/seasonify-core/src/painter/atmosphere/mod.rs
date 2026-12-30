use super::WinterScenePainter;
use crate::geometry::LocalPointPx;
use crate::render::{
    CornerFrostVisual, CoverVisual, ParticleVisual, RainbowArcVisual, RenderThemeId,
    StormCloudVisual, WaveArcVisual, WindStreakVisual,
};
use crate::traits::{ColorRgba, DrawTarget};
use crate::world::SurfaceRenderStyle;

mod corner_frost_rime;
mod rgba;
mod storm_cloud;
#[cfg(test)]
mod tests;

use rgba::*;
