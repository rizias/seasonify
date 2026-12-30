pub mod climate;
pub mod config;
pub mod geometry;
pub mod i18n;
pub mod occlusion;
pub mod offscreen;
pub mod packs;
pub mod painter;
pub mod render;
pub mod simulation;
pub mod traits;
pub mod world;

#[cfg(test)]
#[allow(clippy::needless_raw_string_hashes)]
mod regression;

pub use climate::{ClimateDirector, ClimateField};
pub use config::{
    AmbientCadence, AppPreferences, ClimateMode, ContentSelection, EditablePreset,
    EligibilityReason, EngineInstanceId, EntityPopulationStatus, HolidayPolicy,
    InactiveFrostConfig, InactiveFrostMode, LiveWeatherState, LiveWeatherStatus,
    MAX_COMPOSITION_AUTO_PERCHER, MAX_COMPOSITION_PACKS, MAX_MANUAL_POPULATION_PER_ENTITY,
    MonitorSelection, ObservedMonitorInfo, PackSelection, PopulationRule, PrecipitationMode,
    PresetDefinition, RegionSource, Revision, RuntimeStatus, SceneComposition, SceneLayers,
    SceneStatusResponse, SolarRhythmMode, StateSnapshot, StateToken, StyleSource, WeatherConfig,
    WeatherProviderKind, WeatherSource, WeatherStyle,
};
pub use geometry::{
    CursorSample, DesktopObservation, DesktopPointPx, DesktopRectPx, DisplayKey, Dpi, LocalPointPx,
    MonitorInstanceId, MonitorState, SurfaceKey, SurfaceMotion, VisibleSupport, WindowGeometry,
    WindowInstanceId, WindowSurface, WorldPointPx,
};
pub use i18n::{AppLanguage, LocaleCatalog, LocaleOption, TrayStrings, resolve_localized_map};
pub use occlusion::compute_visible_ledges;
pub use offscreen::{
    FROST_CANVAS_H, FROST_CANVAS_W, FrostPatternLut, SoftwareSurface, encode_png_rgba,
};
pub use packs::{FaunaPackSummary, SeasonId, normalize_legacy_creature_id};
pub use painter::WinterScenePainter;
pub use render::{
    AtmosphereVisual, CornerFrostVisual, CoverSpriteVisual, CoverVisual, DecorVisual,
    EffectivePrecipitation, EntityVisual, EntityVisualKind, EntityVisualState, FROST_GRID_CELLS,
    FROST_GRID_COLS, FROST_GRID_ROWS, FrostCells, FrostFieldVisual, MonitorFrame,
    ParticleAppearance, ParticleVisual, RainbowArcVisual, RenderThemeId, StormCloudVisual,
    WaveArcVisual, WindStreakVisual,
};
pub use simulation::{FixedTick, PausePolicy, PauseReasons, SimInput, SimulationWorld};
pub use traits::{
    CaptureStatus, ColorRgba, ConfigStore, DrawTarget, OverlayHost, OverlayWindowPolicy, Presenter,
    ScenePainter, WindowTracker,
};
pub use world::{
    AnimationClip, AnimationPlayer, ArenaEmitBuffers, ArenaEmitContext, ArenaStepContext,
    ArenaStepOutput, AtmosphereLayerDef, BehaviorAction, BehaviorEffect, BehaviorEvaluator,
    BehaviorRuleDef, BlueprintDef, BoneShape, CalendarOverlayDef, CatalogItemSummary,
    CategorySelection, CompiledEntityDef, ContentRegistry, DEFAULT_ARENA_CAPACITY, DecodedAtlas,
    DecorDef, DecorId, DecorKind, EmitterDef, EntityCategory, EntityDef, EntityDefId,
    EntityInstanceId, EntityPreviewData, FiredPackRule, FlatSpatialGrid, GenArena, GenomeRanges,
    GradientStop, HealthDef, HostWindowEventFlags, LifecycleDef, LocomotionSpec,
    MAX_ACTIVE_ENTITIES, MAX_ARENA_CAPACITY, MAX_ATLAS_DIM_PX, MAX_EXTERNAL_PACK_ENTITIES,
    MAX_PACK_FILE_BYTES, MAX_SINGLE_ATLAS_BYTES, MAX_SPRITE_PNG_FILE_BYTES, MAX_TOTAL_ATLAS_BYTES,
    MIN_ARENA_CAPACITY, MicroEventOutcome, MicroEventSpec, MicroEventStepCtx, MicroEventTriggerCtx,
    PackFileV3, PackKind, PackRuleMicroEvent, PackRuleRunner, PackTagDef, PackToggleDef,
    PackValidationReport, ParticleDef, PathSegment, PriorityBand, RigDef, RigDrawContext,
    SPATIAL_CELL_DIP, ShapeFill, SocketDef, SocketKind, SpawnRule, SpriteAtlasStore,
    SpriteDrawParams, SpriteFrameDrawContext, SpriteSheetId, SurfaceMediumDef, TagId,
    TriggerPredicate, VisualAssetRef, WeatherMappingDef, WorldArena, clamp_arena_capacity,
    validate_pack_file,
};
