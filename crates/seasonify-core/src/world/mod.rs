pub mod animation;
pub mod arena;
pub mod atlas;
pub mod behavior;
pub mod entity;
pub mod gen_arena;
pub mod registry;
pub mod rig_painter;
pub mod schema;
pub mod socket;
pub mod systems;
pub mod types;

pub use animation::{AnimationPlayer, EvaluatedBone, EvaluatedPose, FiredAnimCue};
pub use arena::{
    ArenaEmitBuffers, ArenaEmitContext, ArenaStepContext, ArenaStepOutput, WorldArena,
};
pub use atlas::{
    DecodedAtlas, MAX_ATLAS_DIM_PX, MAX_SINGLE_ATLAS_BYTES, MAX_SPRITE_PNG_FILE_BYTES,
    MAX_TOTAL_ATLAS_BYTES, SpriteAtlasStore, SpriteDrawParams, parse_and_validate_png_ihdr,
    validate_relative_sheet_path,
};
pub use behavior::{
    ActionMotionIntent, BehaviorDecision, BehaviorEvaluator, EvadeInput, FiredPackRule,
    HostWindowEventFlags, MicroEventOutcome, MicroEventSpec, MicroEventStepCtx,
    MicroEventTriggerCtx, PackRuleMicroEvent, PackRuleRunner, PackRuleTickOutput, RuleEvalContext,
    SocketActionPhase, SocketActionRunner, ThreatQueryFn, eval_trigger_predicate,
};
pub use entity::{
    ActiveEvent, Anchor, AnimState, AssemblyState, BrainState, COMMANDS_PER_ENTITY_SLOT,
    CompactBonePose, EntityFlags, EntityInstance, EventPhase, Genome, Kinematics, LifeState,
    LocomotionState, MAX_BLUEPRINT_PARTS, MAX_ENTITY_BEHAVIORS, MAX_ENTITY_SOCKETS, MAX_TAG_BITS,
    MotionIntent, PartMask, PoseBuf, QueuedWorldCommand, SplitMix64, SurfaceRef, TagMask,
    WorldCommand, WorldCommandBuffer,
};
pub use gen_arena::{
    DEFAULT_ARENA_CAPACITY, FlatSpatialGrid, GenArena, MAX_ARENA_CAPACITY, MIN_ARENA_CAPACITY,
    SPATIAL_CELL_DIP, SpatialCellEntry, SpatialHit, SpatialMaskQuery, SpatialQuery,
    clamp_arena_capacity,
};
pub use registry::{
    CompiledEmitterSummary, CompiledEntityDef, CompiledRuleSummary, CompiledSocketDef,
    CompiledStageSummary, ContentRegistry, ContentRegistryStats, MAX_CATALOG_ITEMS,
    MAX_PACK_FILE_BYTES, MAX_PREVIEW_BATCH_IDS, MAX_PREVIEW_PNG_BYTES, PackValidationReport,
    TagInterner, validate_pack_file,
};
pub use rig_painter::{
    RigDrawContext, SpriteFrameDrawContext, draw_rig, draw_rig_with_context,
    draw_sprite_frame_with_context,
};
pub use schema::*;
pub use socket::is_point_occluded;
