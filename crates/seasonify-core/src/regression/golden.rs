use std::io::Cursor;
use std::path::{Path, PathBuf};

use crate::offscreen::SoftwareSurface;
use crate::packs::SeasonId;
use crate::render::RenderThemeId;
use crate::traits::DrawTarget;
use crate::world::ContentRegistry;

use super::probe::golden_specs::{
    GOLDEN_SEASONS, GOLDEN_THEMES, PortraitFileSpec, build_portrait_frame,
    build_seasonal_scene_frame, load_all_portrait_specs,
};
use super::probe::render_to_surface;

const PORTRAIT_W: u32 = 128;
const PORTRAIT_H: u32 = 128;
const SCENE_W: u32 = 1920;
const SCENE_H: u32 = 1080;
const MIN_OPAQUE_PIXELS: usize = 20;
const SILHOUETTE_ALPHA_THRESHOLD: u8 = 8;
const CHANNEL_DIFF_TOLERANCE: u8 = 24;
const MIN_PIXEL_MATCH_PCT: f64 = 97.0;
const MIN_SILHOUETTE_IOU: f64 = 0.95;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PortraitComparison {
    pub pixel_match_pct: f64,
    pub silhouette_iou: f64,
}

impl PortraitComparison {
    pub(super) fn is_match(self) -> bool {
        self.pixel_match_pct >= MIN_PIXEL_MATCH_PCT && self.silhouette_iou >= MIN_SILHOUETTE_IOU
    }
}

pub(super) fn compare_portrait_rgba(expected: &[u8], actual: &[u8]) -> PortraitComparison {
    assert_eq!(
        expected.len(),
        actual.len(),
        "portrait RGBA byte lengths must match"
    );
    let total_pixels = expected.len() / 4;
    if total_pixels == 0 {
        return PortraitComparison {
            pixel_match_pct: 0.0,
            silhouette_iou: 0.0,
        };
    }

    let mut matching_pixels = 0usize;
    let mut intersection = 0usize;
    let mut union = 0usize;

    for (exp, act) in expected.chunks_exact(4).zip(actual.chunks_exact(4)) {
        let max_diff = exp[0]
            .abs_diff(act[0])
            .max(exp[1].abs_diff(act[1]))
            .max(exp[2].abs_diff(act[2]))
            .max(exp[3].abs_diff(act[3]));
        if max_diff <= CHANNEL_DIFF_TOLERANCE {
            matching_pixels += 1;
        }

        let exp_fg = exp[3] > SILHOUETTE_ALPHA_THRESHOLD;
        let act_fg = act[3] > SILHOUETTE_ALPHA_THRESHOLD;
        if exp_fg && act_fg {
            intersection += 1;
        }
        if exp_fg || act_fg {
            union += 1;
        }
    }

    let pixel_match_pct = (matching_pixels as f64 / total_pixels as f64) * 100.0;
    let silhouette_iou = if union == 0 {
        0.0
    } else {
        intersection as f64 / union as f64
    };
    PortraitComparison {
        pixel_match_pct,
        silhouette_iou,
    }
}

pub(super) fn surface_to_rgba(surface: &SoftwareSurface) -> Vec<u8> {
    let bgra = surface.pixels_bgra();
    let mut rgba = Vec::with_capacity(bgra.len());
    for px in bgra.chunks_exact(4) {
        rgba.push(px[2]);
        rgba.push(px[1]);
        rgba.push(px[0]);
        rgba.push(px[3]);
    }
    rgba
}

pub(super) fn encode_surface_png_fast(surface: &SoftwareSurface) -> Result<Vec<u8>, String> {
    let rgba = surface_to_rgba(surface);
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, surface.width_px(), surface.height_px());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG write_header failed: {e}"))?;
        writer
            .write_image_data(&rgba)
            .map_err(|e| format!("PNG write_image_data failed: {e}"))?;
    }
    Ok(out)
}

pub(super) fn decode_png_rgba(raw: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(Cursor::new(raw));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("PNG read_info failed: {e}"))?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("PNG next_frame failed: {e}"))?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(format!(
            "unexpected PNG format {:?}/{:?}",
            info.color_type, info.bit_depth
        ));
    }
    buf.truncate(info.buffer_size());
    Ok((info.width, info.height, buf))
}

fn count_opaque_rgba(rgba: &[u8], min_alpha: u8) -> usize {
    rgba.chunks_exact(4).filter(|px| px[3] > min_alpha).count()
}

fn count_border_opaque(surface: &SoftwareSurface) -> usize {
    let w = surface.width_px();
    let h = surface.height_px();
    let mut border_hits = 0usize;
    for x in 0..w {
        if surface.pixel_bgra(x, 0).is_some_and(|p| p[3] > 0) {
            border_hits += 1;
        }
        if h > 1 && surface.pixel_bgra(x, h - 1).is_some_and(|p| p[3] > 0) {
            border_hits += 1;
        }
    }
    for y in 1..h.saturating_sub(1) {
        if surface.pixel_bgra(0, y).is_some_and(|p| p[3] > 0) {
            border_hits += 1;
        }
        if w > 1 && surface.pixel_bgra(w - 1, y).is_some_and(|p| p[3] > 0) {
            border_hits += 1;
        }
    }
    border_hits
}

fn golden_root_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("spec")
        .join("golden")
}

fn render_verified_portrait(
    reg: &ContentRegistry,
    spec: &PortraitFileSpec,
    phase_idx: usize,
    theme_name: &str,
    theme: RenderThemeId,
) -> (SoftwareSurface, Vec<u8>) {
    let frame = build_portrait_frame(reg, spec, phase_idx, theme);
    let surface = render_to_surface(&frame);
    assert_eq!(
        (surface.width_px(), surface.height_px()),
        (PORTRAIT_W, PORTRAIT_H)
    );
    let border = count_border_opaque(&surface);
    assert_eq!(
        border, 0,
        "portrait '{}' ({theme_name}, phase {phase_idx}) clipped canvas edge ({border} border px)",
        spec.species_id
    );
    let rgba = surface_to_rgba(&surface);
    let opaque = count_opaque_rgba(&rgba, SILHOUETTE_ALPHA_THRESHOLD);
    assert!(
        opaque >= MIN_OPAQUE_PIXELS,
        "portrait '{}' ({theme_name}, phase {phase_idx}) has only {opaque} opaque pixels (< {MIN_OPAQUE_PIXELS})",
        spec.species_id
    );
    (surface, rgba)
}

fn render_verified_scene(
    season_name: &str,
    season: SeasonId,
    theme_name: &str,
    theme: RenderThemeId,
) -> (SoftwareSurface, Vec<u8>) {
    let frame = build_seasonal_scene_frame(season, theme);
    let surface = render_to_surface(&frame);
    assert_eq!(
        (surface.width_px(), surface.height_px()),
        (SCENE_W, SCENE_H)
    );
    let rgba = surface_to_rgba(&surface);
    let opaque = count_opaque_rgba(&rgba, SILHOUETTE_ALPHA_THRESHOLD);
    assert!(
        opaque >= MIN_OPAQUE_PIXELS,
        "seasonal scene '{season_name}-{theme_name}' has only {opaque} opaque pixels"
    );
    (surface, rgba)
}

fn write_png_file(path: &Path, surface: &SoftwareSurface) {
    if let Some(parent) = path.parent()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        panic!("failed creating golden dir '{}': {err}", parent.display());
    }
    let bytes = match encode_surface_png_fast(surface) {
        Ok(b) => b,
        Err(err) => panic!("failed encoding PNG '{}': {err}", path.display()),
    };
    if let Err(err) = std::fs::write(path, bytes) {
        panic!("failed writing golden PNG '{}': {err}", path.display());
    }
}

fn write_all_golden_files(reg: &ContentRegistry, specs: &[PortraitFileSpec], golden_dir: &Path) {
    let mut written = 0usize;
    for spec in specs {
        let sp_dir = golden_dir.join("portraits").join(&spec.species_id);
        for &(theme_name, theme) in &GOLDEN_THEMES {
            for phase_idx in 0..4 {
                let (surface, _) =
                    render_verified_portrait(reg, spec, phase_idx, theme_name, theme);
                let out_path = sp_dir.join(format!("{theme_name}-{phase_idx}.png"));
                write_png_file(&out_path, &surface);
                written += 1;
            }
        }
    }
    let scenes_dir = golden_dir.join("scenes");
    for &(season_name, season) in &GOLDEN_SEASONS {
        for &(theme_name, theme) in &GOLDEN_THEMES {
            let (surface, _) = render_verified_scene(season_name, season, theme_name, theme);
            let out_path = scenes_dir.join(format!("{season_name}-{theme_name}.png"));
            write_png_file(&out_path, &surface);
            written += 1;
        }
    }
    assert_eq!(
        written, 408,
        "expected 396 portraits + 12 scenes = 408 PNGs"
    );
}

fn verify_all_golden_files(reg: &ContentRegistry, specs: &[PortraitFileSpec], golden_dir: &Path) {
    for spec in specs {
        let sp_dir = golden_dir.join("portraits").join(&spec.species_id);
        for &(theme_name, theme) in &GOLDEN_THEMES {
            for phase_idx in 0..4 {
                let png_path = sp_dir.join(format!("{theme_name}-{phase_idx}.png"));
                let raw = match std::fs::read(&png_path) {
                    Ok(b) => b,
                    Err(err) => panic!("missing golden portrait '{}': {err}", png_path.display()),
                };
                let (w, h, expected_rgba) = match decode_png_rgba(&raw) {
                    Ok(decoded) => decoded,
                    Err(err) => panic!("corrupt golden portrait '{}': {err}", png_path.display()),
                };
                assert_eq!((w, h), (PORTRAIT_W, PORTRAIT_H));
                let (_, actual_rgba) =
                    render_verified_portrait(reg, spec, phase_idx, theme_name, theme);
                let cmp = compare_portrait_rgba(&expected_rgba, &actual_rgba);
                assert!(
                    cmp.is_match(),
                    "golden mismatch for '{}' ({theme_name}-{phase_idx}): match={:.2}% (need >={MIN_PIXEL_MATCH_PCT}%), IoU={:.4} (need >={MIN_SILHOUETTE_IOU})",
                    spec.species_id,
                    cmp.pixel_match_pct,
                    cmp.silhouette_iou
                );
            }
        }
    }
    verify_golden_scenes_on_disk(&golden_dir.join("scenes"));
}

fn verify_golden_scenes_on_disk(scenes_dir: &Path) {
    for &(season_name, _) in &GOLDEN_SEASONS {
        for &(theme_name, _) in &GOLDEN_THEMES {
            let png_path = scenes_dir.join(format!("{season_name}-{theme_name}.png"));
            let raw = match std::fs::read(&png_path) {
                Ok(b) => b,
                Err(err) => panic!("missing golden scene '{}': {err}", png_path.display()),
            };
            let (w, h, rgba) = match decode_png_rgba(&raw) {
                Ok(decoded) => decoded,
                Err(err) => panic!("corrupt golden scene '{}': {err}", png_path.display()),
            };
            assert_eq!(
                (w, h),
                (SCENE_W, SCENE_H),
                "golden scene '{}' dimensions must be 1920x1080",
                png_path.display()
            );
            let opaque = count_opaque_rgba(&rgba, SILHOUETTE_ALPHA_THRESHOLD);
            assert!(
                opaque >= MIN_OPAQUE_PIXELS,
                "golden scene '{}' has insufficient opaque pixels ({opaque})",
                png_path.display()
            );
        }
    }
}

fn verify_in_memory_portraits_and_scenes(reg: &ContentRegistry, specs: &[PortraitFileSpec]) {
    assert_eq!(specs.len(), 33);
    for (idx, spec) in specs.iter().enumerate() {
        for &(theme_name, theme) in &GOLDEN_THEMES {
            for phase_idx in 0..4 {
                let (surface, rgba) =
                    render_verified_portrait(reg, spec, phase_idx, theme_name, theme);
                if idx == 0 && phase_idx == 0 {
                    let encoded = match encode_surface_png_fast(&surface) {
                        Ok(b) => b,
                        Err(err) => panic!("in-memory PNG encode failed: {err}"),
                    };
                    let (w, h, decoded) = match decode_png_rgba(&encoded) {
                        Ok(d) => d,
                        Err(err) => panic!("in-memory PNG decode failed: {err}"),
                    };
                    assert_eq!((w, h), (PORTRAIT_W, PORTRAIT_H));
                    let cmp = compare_portrait_rgba(&rgba, &decoded);
                    assert_eq!(cmp.pixel_match_pct, 100.0);
                    assert_eq!(cmp.silhouette_iou, 1.0);
                }
            }
        }
    }

    let sample_scenes = [
        (
            "winter",
            SeasonId::Winter,
            "cozy",
            RenderThemeId::CompactCozy,
        ),
        (
            "spring",
            SeasonId::Spring,
            "fluent",
            RenderThemeId::NeutralFluent,
        ),
        (
            "summer",
            SeasonId::Summer,
            "pixelart",
            RenderThemeId::PixelArt,
        ),
        (
            "autumn",
            SeasonId::Autumn,
            "cozy",
            RenderThemeId::CompactCozy,
        ),
    ];
    for (s_name, season, t_name, theme) in sample_scenes {
        let _ = render_verified_scene(s_name, season, t_name, theme);
    }
}

#[test]
fn golden_portraits_and_scenes_match_or_generate() {
    let reg = ContentRegistry::with_built_ins();
    let specs = load_all_portrait_specs();
    let golden_dir = golden_root_dir();

    if std::env::var("SEASONIFY_WRITE_GOLDEN").ok().as_deref() == Some("1") {
        write_all_golden_files(&reg, &specs, &golden_dir);
        return;
    }

    let portraits_dir = golden_dir.join("portraits");
    if portraits_dir.exists() {
        verify_all_golden_files(&reg, &specs, &golden_dir);
    } else if golden_dir.join("manifest.sha256").exists() {
        panic!("golden directory missing while manifest exists");
    } else {
        verify_in_memory_portraits_and_scenes(&reg, &specs);
    }
}

#[test]
fn portrait_comparator_enforces_channel_tolerance_and_silhouette_iou() {
    let reg = ContentRegistry::with_built_ins();
    let specs = load_all_portrait_specs();
    let (_, base_rgba) =
        render_verified_portrait(&reg, &specs[0], 0, "cozy", RenderThemeId::CompactCozy);

    let mut within_tol = base_rgba.clone();
    for px in within_tol.chunks_exact_mut(4) {
        if px[3] > 30 {
            px[0] = px[0].saturating_add(10);
        }
    }
    let ok_cmp = compare_portrait_rgba(&base_rgba, &within_tol);
    assert!(ok_cmp.is_match());

    let mut shifted = vec![0u8; base_rgba.len()];
    let row_bytes = (PORTRAIT_W as usize) * 4;
    let shift_rows = 24 * row_bytes;
    shifted[shift_rows..].copy_from_slice(&base_rgba[..base_rgba.len() - shift_rows]);
    let bad_iou = compare_portrait_rgba(&base_rgba, &shifted);
    assert!(!bad_iou.is_match());
    assert!(bad_iou.silhouette_iou < MIN_SILHOUETTE_IOU);
}
