use super::validator::MAX_ATMOSPHERE_LAYERS;
use super::{AtmosphereId, ContentRegistry, ToggleId};
use crate::config::{PrecipitationMode, WeatherStyle};
use crate::packs::SeasonId;
use crate::render::{RenderThemeId, pack_color};
use crate::world::{AtmosphereLayerDef, AtmosphereLayerSpec as Spec, WeatherFilter};

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct LayerMask([u64; MAX_ATMOSPHERE_LAYERS.div_ceil(64)]);

impl LayerMask {
    pub(crate) fn contains(&self, index: usize) -> bool {
        self.0[index / 64] & (1 << (index % 64)) != 0
    }

    fn insert(&mut self, id: AtmosphereId) {
        let index = usize::from(id.0);
        self.0[index / 64] |= 1 << (index % 64);
    }

    pub(crate) fn retain(&mut self, keep: impl Fn(usize) -> bool) {
        for (index, word) in self.0.iter_mut().enumerate() {
            let mut remaining = *word;
            while remaining != 0 {
                let bit = remaining.trailing_zeros() as usize;
                if !keep(index * 64 + bit) {
                    *word &= !(1 << bit);
                }
                remaining &= remaining - 1;
            }
        }
    }

    pub(crate) fn include(&mut self, layers: Self) {
        for (word, bits) in self.0.iter_mut().zip(layers.0) {
            *word |= bits;
        }
    }

    pub(crate) fn exclude(&mut self, layers: Self) {
        for (word, bits) in self.0.iter_mut().zip(layers.0) {
            *word &= !bits;
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ClimateFilter {
    seasons: u8,
    styles: [u8; 4],
}

impl ClimateFilter {
    fn compile(seasons: &[SeasonId], styles: &[WeatherFilter]) -> Self {
        use SeasonId::{Autumn, Spring, Summer, Winter};
        use WeatherStyle::{Blizzard, Calm, Thaw};
        let mut filter = Self {
            seasons: 0,
            styles: [0; 4],
        };
        for season in [Winter, Spring, Summer, Autumn] {
            if seasons.is_empty() || seasons.contains(&season) {
                filter.seasons |= 1 << season as u8;
            }
            for style in [Calm, Thaw, Blizzard] {
                if styles.is_empty() || styles.iter().any(|s| s.matches_runtime(style, season)) {
                    filter.styles[season as usize] |= 1 << style as u8;
                }
            }
        }
        filter
    }

    pub fn matches(self, season: SeasonId, style: WeatherStyle, sandbox: bool) -> bool {
        (sandbox || self.seasons & (1 << season as u8) != 0)
            && self.styles[season as usize] & (1 << style as u8) != 0
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct WeatherRoute {
    pub pack_index: crate::world::PackIndex,
    pub gate: Option<ToggleId>,
    pub layers: LayerMask,
    pub filter: ClimateFilter,
    modes: u8,
}

impl WeatherRoute {
    pub fn accepts(&self, mode: PrecipitationMode, dry: bool) -> bool {
        if self.modes == 0 {
            return !dry;
        }
        (!dry || mode == PrecipitationMode::Off) && self.modes & (1 << mode as u8) != 0
    }
}

pub(crate) type LayerColors = [[u8; 4]; 5];

#[derive(Debug, Clone)]
pub(crate) struct CompiledLayer {
    pub gate: Option<ToggleId>,
    pub lightning: Option<ToggleId>,
    pub flash_color: [u8; 4],
    pub filters: [ClimateFilter; 2],
    palettes: [LayerColors; 3],
}

impl CompiledLayer {
    pub fn colors(&self, theme: RenderThemeId) -> &LayerColors {
        &self.palettes[theme as usize]
    }
}

fn palette(layer: &AtmosphereLayerDef, theme: RenderThemeId, spectrum: &[String]) -> LayerColors {
    let (key, alias) = crate::world::rig_painter::theme_palette_keys(theme);
    let base: &[String] = match &layer.spec {
        Spec::Rainbow { colors, .. } if colors.is_empty() => spectrum,
        Spec::Rainbow { colors, .. }
        | Spec::CloudBand { colors, .. }
        | Spec::FogBank { colors, .. } => colors,
        Spec::Tint { color_hex, .. }
        | Spec::Glow { color_hex, .. }
        | Spec::WindStreaks { color_hex, .. }
        | Spec::CornerFrost { color_hex, .. } => std::slice::from_ref(color_hex),
        Spec::WaveArc { .. } => &[],
    };
    let colors = layer
        .palette_by_theme
        .get(key)
        .or_else(|| layer.palette_by_theme.get(alias))
        .filter(|p| !p.is_empty())
        .map_or(base, Vec::as_slice);
    std::array::from_fn(|i| {
        let mut color = colors
            .get(i)
            .or_else(|| colors.last())
            .and_then(|hex| pack_color(hex))
            .unwrap_or([255; 4]);
        if !matches!(layer.spec, Spec::Rainbow { .. }) {
            color[3] = (f32::from(color[3]) * layer.opacity).round() as u8;
        }
        color
    })
}

#[derive(Debug, Clone, Default)]
pub(crate) struct AtmosphereRoutes {
    pub all_layers: LayerMask,
    pub weather: Vec<WeatherRoute>,
    pub layers: Vec<CompiledLayer>,
}

impl AtmosphereRoutes {
    pub(super) fn compile(reg: &ContentRegistry) -> Self {
        use RenderThemeId::{CompactCozy, NeutralFluent, PixelArt};
        let mut routes = Self::default();
        let gate = |name: &Option<String>| name.as_deref().and_then(|id| reg.toggle_id_for(id));
        for mapping in reg.weather_mappings() {
            if mapping.atmosphere.is_empty() {
                continue;
            }
            let mut ids = LayerMask::default();
            for name in &mapping.atmosphere {
                if let Some(&id) = reg.atmosphere_index.get(name) {
                    ids.insert(id);
                }
            }
            let when = &mapping.when;
            routes.weather.push(WeatherRoute {
                pack_index: mapping.pack_index,
                gate: gate(&mapping.gate),
                layers: ids,
                modes: when
                    .modes
                    .iter()
                    .fold(0, |mask, &mode| mask | (1 << mode as u8)),
                filter: ClimateFilter::compile(&when.seasons, &when.styles),
            });
        }
        let spectrum = reg
            .atmosphere_layers()
            .iter()
            .find_map(|layer| match &layer.spec {
                Spec::Rainbow { colors, .. } if !colors.is_empty() => Some(colors.as_slice()),
                _ => None,
            })
            .unwrap_or_default();
        for (idx, layer) in reg.atmosphere_layers().iter().enumerate() {
            let id = AtmosphereId(idx as u16);
            routes.all_layers.insert(id);
            let lightning = match &layer.spec {
                Spec::CloudBand { lightning, .. } => lightning.as_ref(),
                _ => None,
            };
            routes.layers.push(CompiledLayer {
                gate: gate(&layer.gate),
                lightning: lightning.and_then(|lt| gate(&lt.gate)),
                flash_color: lightning
                    .and_then(|lt| pack_color(&lt.color_hex))
                    .unwrap_or([255; 4]),
                filters: [
                    ClimateFilter::compile(&layer.seasons, &layer.weather_styles),
                    ClimateFilter::compile(&layer.when.seasons, &layer.when.weather),
                ],
                palettes: [CompactCozy, NeutralFluent, PixelArt]
                    .map(|theme| palette(layer, theme, spectrum)),
            });
        }
        routes
    }
}
