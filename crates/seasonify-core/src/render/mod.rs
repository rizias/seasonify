use crate::ColorRgba;
use crate::geometry::{Dpi, LocalPointPx, MonitorInstanceId, SurfaceKey};
use crate::world::{ContentRegistry, ParticleDef, ParticleId, ParticleShapeSpec};
use crate::world::{
    DecodedAtlas, EntityCategory, EntityDefId, EntityInstanceId, EvaluatedPose, RigDef,
    SpriteSheetId, SurfaceRenderStyle, TagMask,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

mod entity_visual_kind;
mod frost_doodle_stamp;
mod render_theme_id;

pub use entity_visual_kind::*;
pub use frost_doodle_stamp::*;
pub use render_theme_id::*;

mod rig_palette {
    use super::*;
    use serde::ser::SerializeMap;

    pub(super) fn serialize<S: serde::Serializer>(
        map: &BTreeMap<String, ColorRgba>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let mut out = serializer.serialize_map(Some(map.len()))?;
        for (slot, &color) in map {
            let [r, g, b, _] = color_bytes(color);
            out.serialize_entry(slot, &format_args!("#{r:02X}{g:02X}{b:02X}"))?;
        }
        out.end()
    }

    pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Arc<BTreeMap<String, ColorRgba>>, D::Error> {
        BTreeMap::<String, String>::deserialize(deserializer)?
            .into_iter()
            .map(|(slot, hex)| {
                let [r, g, b] = crate::packs::parse_hex_rgb(&hex)
                    .ok_or_else(|| serde::de::Error::custom("invalid rig color"))?;
                Ok((slot, ColorRgba::from_u8(r, g, b, 255)))
            })
            .collect::<Result<_, _>>()
            .map(Arc::new)
    }
}
