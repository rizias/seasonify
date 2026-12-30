import fs from 'node:fs';
import path from 'node:path';
import { extractBracedBody, listFiles } from './rust_lexer.mjs';

const SPECIES_PREFIX_RE =
  /^(?:critter\.|pet\.|insect\.|flora\.|vehicle\.|forest\.|holiday\.|bird\.|prop\.|eurasia\.|europe\.|global\.|jp\.|na\.|builtin\.|builtin-)/;

const NON_SPECIES_CONFIG_LITERALS = new Set([
  'builtin-',
  'builtin-snow-only',
  'builtin-cozy-winter',
  'builtin-quiet-work',
  'builtin-new-year',
  'holiday.title',
  'holiday.policyLabel',
  'holiday.autoNewYear',
  'holiday.off',
  'holiday.alwaysOn',
]);

const SPECIES_CAMEL_WORDS = new Set([
  'Goose', 'Geese', 'Frog', 'Frogs', 'Hare', 'Hares', 'Worm', 'Worms',
  'Earthworm', 'Earthworms', 'Grasshopper', 'Grasshoppers', 'Butterfly',
  'Butterflies', 'Firefly', 'Fireflies', 'Cat', 'Cats', 'Corgi', 'Corgis',
  'Woodpecker', 'Titmouse', 'Bullfinch', 'Snowman', 'Snowmen', 'Snowplow',
  'Tram', 'Lawnmower', 'Sweeper', 'Blower', 'Dandelion', 'Dandelions',
  'Berry', 'Sakura', 'Spruce', 'Icicle', 'Icicles', 'Garland', 'Garlands',
  'Cornice',
]);

const EXPLICIT_BANNED_TYPES = new Set([
  'FallingHat', 'FallingHatVisual', 'FallingBranch', 'FallingBranchVisual',
  'BirdVisualSpec', 'BirdPose', 'BirdSilhouette', 'BirdCrestStyle',
  'CarriedItem', 'AgentKind', 'AgentVisual', 'LiveTreeHost',
]);

const SPECIES_SNAKE_WORDS = new Set([
  'goose', 'geese', 'frog', 'frogs', 'hare', 'hares', 'worm', 'worms',
  'earthworm', 'earthworms', 'grasshopper', 'grasshoppers', 'butterfly',
  'butterflies', 'firefly', 'fireflies', 'cat', 'cats', 'corgi', 'woodpecker',
  'titmouse', 'bullfinch', 'bird', 'birds', 'snowman', 'snowmen', 'snowplow',
  'tram', 'lawnmower', 'sweeper', 'blower', 'dandelion', 'dandelions', 'berry',
  'sakura', 'spruce', 'icicle', 'icicles', 'garland', 'garlands', 'cornice',
  'hat', 'hats', 'branch', 'branches', 'fauna', 'vehicle', 'vehicles',
  'critter', 'critters', 'pet', 'pets',
]);

const ALLOWED_MONITOR_FRAME_FIELDS = new Set([
  'entities', 'particles', 'cover', 'decor', 'atmosphere', 'target',
  'topology_epoch', 'width_px', 'height_px', 'dpi', 'theme', 'clear_surface',
]);

const BANNED_LEGACY_FILES = [
  'crates/seasonify-core/src/world/arena/critters.rs',
  'crates/seasonify-core/src/world/arena/pets_and_woodpecker.rs',
  'crates/seasonify-core/src/world/arena/vehicles.rs',
  'crates/seasonify-core/src/world/arena/flora.rs',
  'crates/seasonify-core/src/world/arena/pack_agents.rs',
  'crates/seasonify-core/src/world/registry/builtin_packs.rs',
  'crates/seasonify-core/src/simulation/birds.rs',
  'crates/seasonify-core/src/simulation/snowman.rs',
  'crates/seasonify-core/src/simulation/icicles_and_snowplow.rs',
  'crates/seasonify-core/src/simulation/drifts.rs',
  'crates/seasonify-core/src/painter/fauna.rs',
  'crates/seasonify-core/src/painter/snowman_and_vehicles.rs',
];

function hasSpeciesTypeName(typeName) {
  if (EXPLICIT_BANNED_TYPES.has(typeName)) return true;
  const segments = typeName.match(/[A-Z]+(?=[A-Z][a-z]|$)|[A-Z][a-z0-9]*/g) || [];
  return segments.some((seg) => SPECIES_CAMEL_WORDS.has(seg));
}

function checkArenaModel(parsedProdRust, recordRatchetable) {
  const allCoreWorldCode = parsedProdRust
    .filter((f) => f.rel.startsWith('crates/seasonify-core/src/world/'))
    .map((f) => f.codeOnly)
    .join('\n');
  const arenaCode = parsedProdRust
    .filter((f) => f.rel.startsWith('crates/seasonify-core/src/world/arena/'))
    .map((f) => f.codeOnly)
    .join('\n');

  if (!arenaCode) {
    recordRatchetable('ARENA_MODEL', 'missing_WorldArena', 'Missing `WorldArena` in world/arena/');
  } else {
    const worldArenaBody = extractBracedBody(arenaCode, /\bpub\s+struct\s+WorldArena\s*\{/);
    if (!worldArenaBody) {
      recordRatchetable('ARENA_MODEL', 'missing_WorldArena', 'Missing `pub struct WorldArena` definition');
    } else {
      if (!/\bGenArena\s*<\s*EntityInstance\s*>/.test(worldArenaBody)) {
        recordRatchetable(
          'ARENA_MODEL',
          'WorldArena::missing_GenArena<EntityInstance>',
          'WorldArena does not yet store `GenArena<EntityInstance>`',
        );
      }
      for (const legacyField of [
        'slots', 'flora', 'critters', 'pets_woodpecker', 'vehicles', 'pack_agents', 'loose_props',
      ]) {
        if (new RegExp(`\\b${legacyField}\\s*:`).test(worldArenaBody)) {
          recordRatchetable(
            'ARENA_MODEL',
            `WorldArena.${legacyField}`,
            `WorldArena still holds secondary/legacy store field \`${legacyField}\``,
          );
        }
      }
    }
  }

  if (/\bstruct\s+FixedGenArena\b/.test(allCoreWorldCode)) {
    recordRatchetable('ARENA_MODEL', 'FixedGenArena', '`FixedGenArena` still exists in world/');
  }
  if (/\bstruct\s+SmallRingBuffer\b/.test(allCoreWorldCode)) {
    recordRatchetable('ARENA_MODEL', 'SmallRingBuffer', '`SmallRingBuffer` still exists in world/');
  }

  for (const f of parsedProdRust) {
    const structRe = /\b(?:pub(?:\([^)]*\))?\s+)?struct\s+([A-Za-z0-9_]+)(?:<[^>]*>)?\s*\{/g;
    let sm;
    while ((sm = structRe.exec(f.codeOnly)) !== null) {
      const structName = sm[1];
      const body = extractBracedBody(
        f.codeOnly.slice(sm.index),
        new RegExp(`^\\b(?:pub(?:\\([^)]*\\))?\\s+)?struct\\s+${structName}(?:<[^>]*>)?\\s*\\{`),
      );
      if (!body) continue;
      const fieldRe = /\b([a-z_][a-z0-9_]*)\s*:\s*([^,\n}]+)/g;
      let fm;
      while ((fm = fieldRe.exec(body)) !== null) {
        const fieldName = fm[1];
        const fieldType = fm[2].trim();
        if (
          /\b(?:Vec|Option|BTreeMap|HashMap)\s*<[^>]*(?:Agent|Runtime)\b/.test(fieldType) ||
          /\bGlobalSnowplow\b/.test(fieldType) ||
          /\bVec\s*<\s*(?:FallingHat|FallingBranch|FallingSnowmanBall)\s*>/.test(fieldType)
        ) {
          recordRatchetable(
            'ARENA_MODEL',
            `${structName}.${fieldName}`,
            `${f.rel}: \`${structName}.${fieldName}: ${fieldType}\` is a secondary entity store outside GenArena<EntityInstance>`,
          );
        }
      }
    }
  }
}

function checkRenderSurface(parsedProdRust, recordRatchetable) {
  const renderFiles = parsedProdRust.filter(
    (f) =>
      f.rel === 'crates/seasonify-core/src/render.rs' ||
      f.rel.startsWith('crates/seasonify-core/src/render/'),
  );
  if (renderFiles.length === 0) return;

  const renderCode = renderFiles.map((f) => f.codeOnly).join('\n');
  for (const enumName of ['WorldVisualKind', 'EntityVisualKind']) {
    const enumBody = extractBracedBody(
      renderCode,
      new RegExp(`\\bpub\\s+enum\\s+${enumName}\\s*\\{`),
    );
    if (!enumBody) continue;
    let depth = 0;
    let topLevel = '';
    for (const ch of enumBody) {
      if (ch === '{' || ch === '(') depth++;
      else if (ch === '}' || ch === ')') depth--;
      else if (depth === 0) topLevel += ch;
    }
    const cleaned = topLevel.replace(/#\[[^\]]*\]/g, ' ');
    const varRe = /\b([A-Z][A-Za-z0-9_]*)\b/g;
    let vm;
    while ((vm = varRe.exec(cleaned)) !== null) {
      const variant = vm[1];
      if (enumName === 'EntityVisualKind' && (variant === 'Rig' || variant === 'Sprite')) continue;
      if (enumName === 'WorldVisualKind' && variant === 'Sprite') continue;
      recordRatchetable(
        'VISUAL_KIND',
        `${enumName}::${variant}`,
        `render.rs: \`${enumName}::${variant}\` is not allowed (only EntityVisualKind::{Rig, Sprite})`,
      );
    }
  }

  const mfBody = extractBracedBody(renderCode, /\bpub\s+struct\s+MonitorFrame\s*\{/);
  if (mfBody) {
    const cleanedMf = mfBody.replace(/#\[[^\]]*\]/g, ' ');
    const fieldRe = /\bpub\s+([a-z_][a-z0-9_]*)\s*:/g;
    let mfm;
    while ((mfm = fieldRe.exec(cleanedMf)) !== null) {
      const fld = mfm[1];
      if (!ALLOWED_MONITOR_FRAME_FIELDS.has(fld)) {
        recordRatchetable(
          'VISUAL_KIND',
          `MonitorFrame.${fld}`,
          `render.rs: \`MonitorFrame.${fld}\` violates 01 §7.1 frame contract`,
        );
      }
    }
  }
}

export function checkSpeciesAndPackGuards(repoRoot, parsedProdRust, recordRatchetable) {
  checkArenaModel(parsedProdRust, recordRatchetable);

  const allProdRustCode = parsedProdRust.map((f) => f.codeOnly).join('\n');
  for (const sideSym of ['ArenaSlotMeta', 'external_actor_slots', 'retain_with_slots', 'truncate_with_slots']) {
    if (new RegExp(`\\b${sideSym}\\b`).test(allProdRustCode)) {
      recordRatchetable('ARENA_SIDE_TABLE', sideSym, `Fake side-table symbol \`${sideSym}\` exists in production Rust`);
    }
  }

  for (const f of parsedProdRust) {
    for (const s of f.strings) {
      if (SPECIES_PREFIX_RE.test(s) && !NON_SPECIES_CONFIG_LITERALS.has(s)) {
        recordRatchetable(
          'SPECIES_LITERAL',
          `rust:${s}`,
          `${f.rel} contains hardcoded species/built-in literal "${s}"`,
        );
      }
    }
    const typeRe = /\b(?:struct|enum|type)\s+([A-Z][A-Za-z0-9_]*)\b/g;
    let tm;
    while ((tm = typeRe.exec(f.codeOnly)) !== null) {
      const typeName = tm[1];
      if (hasSpeciesTypeName(typeName)) {
        recordRatchetable('SPECIES_STRUCT', `rust:${typeName}`, `${f.rel} defines species-specific type \`${typeName}\``);
      }
    }
    const fnRe = /\bfn\s+((?:draw|step)_[a-z0-9_]+)\s*(?:<|\()/g;
    let fm;
    while ((fm = fnRe.exec(f.codeOnly)) !== null) {
      const fnName = fm[1];
      if (fnName.split('_').slice(1).some((p) => SPECIES_SNAKE_WORDS.has(p))) {
        recordRatchetable('SPECIES_FN', fnName, `${f.rel} defines species-specific function \`${fnName}\``);
      }
    }
    for (const defType of ['EntityDef', 'RigDef', 'SurfaceMediumDef']) {
      const re = new RegExp(`(?<!\\b(?:struct|impl|enum)\\s+)\\b${defType}\\s*\\{`);
      if (re.test(f.codeOnly)) {
        recordRatchetable(
          'BUILTIN_RUST_CONTENT',
          `${f.rel}:${defType}`,
          `${f.rel} constructs \`${defType} { ... }\` literal in Rust instead of JSON in packs/builtin/*.pack.json`,
        );
      }
    }
  }

  checkRenderSurface(parsedProdRust, recordRatchetable);

  if (/\benum\s+ParticleKind\b/.test(allProdRustCode)) {
    recordRatchetable('PARTICLE_ENUM', 'ParticleKind', '`enum ParticleKind` still exists (must be replaced by data-driven ParticleDef)');
  }

  const builtinPacksDir = path.join(repoRoot, 'packs', 'builtin');
  const builtinJsonFiles = fs.existsSync(builtinPacksDir) ? listFiles(builtinPacksDir, '.pack.json') : [];
  const registryFiles = parsedProdRust.filter((f) => f.rel.startsWith('crates/seasonify-core/src/world/registry/'));
  const registryRustCode = registryFiles.map((f) => f.codeOnly).join('\n');
  const registryRawAll = registryFiles.map((f) => f.prodRaw).join('\n');
  const hasIncludeStrBuiltin =
    builtinJsonFiles.length > 0 &&
    builtinJsonFiles.every((bf) => registryRawAll.includes('include_str!') && registryRawAll.includes(path.basename(bf)));
  const hasBuiltInBypassFlag = /\bbuilt_in\s*:\s*bool\b/.test(registryRustCode);

  if (!hasIncludeStrBuiltin || hasBuiltInBypassFlag) {
    recordRatchetable(
      'BUILTIN_SAME_LOADER',
      'builtin_packs_not_unified_with_external_validator',
      'Built-in packs must live in packs/builtin/*.pack.json, load via include_str!, and pass the identical validator without a `built_in: bool` bypass',
    );
  }

  for (const bannedRel of BANNED_LEGACY_FILES) {
    if (fs.existsSync(path.join(repoRoot, bannedRel))) {
      recordRatchetable('SPECIES_FILE', bannedRel, `Legacy species/hardcoded module '${bannedRel}' still exists`);
    }
  }
}
