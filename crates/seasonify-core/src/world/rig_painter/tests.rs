use super::*;
use crate::offscreen::SoftwareSurface;

#[test]
fn rig_painter_evaluates_hierarchical_bones_and_draws_non_empty_pixels() {
    let json = r##"{
        "id": "test.mini-carriage",
        "defaultPalette": { "body": "#D64045", "window": "#FFE082" },
        "bones": [
            {
                "name": "chassis",
                "pivot": [0.0, 0.0],
                "shapes": [{
                    "shape": "roundedRect",
                    "x": -16.0, "y": -18.0, "w": 32.0, "h": 16.0, "radius": 3.0,
                    "colorSlot": "body"
                }]
            },
            {
                "name": "cabin",
                "parent": "chassis",
                "pivot": [0.0, -10.0],
                "shapes": [{
                    "shape": "ellipse",
                    "cx": 0.0, "cy": 0.0, "rx": 6.0, "ry": 4.0,
                    "colorSlot": "window"
                }]
            }
        ]
    }"##;
    let Ok(rig) = serde_json::from_str::<RigDef>(json) else {
        panic!("valid rig JSON must parse");
    };
    let pose = EvaluatedPose {
        sprite_col: 0,
        sprite_row: 0,
        bones: vec![EvaluatedBone {
            bone_index: 1,
            offset: [2.0, -1.0],
            rotation_rad: 0.1,
            scale: [1.0, 1.0],
            alpha: 1.0,
        }],
    };
    let mut surf = SoftwareSurface::new(64, 48);
    let overrides = BTreeMap::new();
    draw_rig(
        &mut surf,
        &rig,
        &overrides,
        &pose,
        LocalPointPx { x: 32.0, y: 40.0 },
        1.0,
        false,
    );
    assert!(surf.non_transparent_count(0, 0, 64, 48) > 250);
}

const V3_PRIMITIVES_RIG_JSON: &str = r##"{
    "id": "test.v3-primitives",
    "defaultPalette": {
        "gradTop": "#FF2020",
        "gradBot": "#2040FF",
        "arcCol": "#30E070",
        "strokeCol": "#FFFFFF"
    },
    "paletteByTheme": {
        "fluent": { "arcCol": "#FFAA00" }
    },
    "bones": [{
        "name": "root",
        "pivot": [0.0, 0.0],
        "shapes": [
            {
                "shape": "path",
                "start": [-18.0, 0.0],
                "segments": [
                    { "op": "cubicTo", "c1": [-18.0, -24.0], "c2": [18.0, -24.0], "to": [18.0, 0.0] },
                    { "op": "lineTo", "to": [14.0, 16.0] },
                    { "op": "lineTo", "to": [-14.0, 16.0] }
                ],
                "closed": true,
                "fill": {
                    "kind": "linearGradient",
                    "from": [0.0, -20.0],
                    "to": [0.0, 16.0],
                    "stops": [
                        { "offset": 0.0, "colorSlot": "gradTop" },
                        { "offset": 1.0, "colorSlot": "gradBot" }
                    ]
                },
                "strokeColorSlot": "strokeCol",
                "strokeWidth": 1.5,
                "alpha": 0.75
            },
            {
                "shape": "arc",
                "cx": 0.0,
                "cy": -22.0,
                "radius": 12.0,
                "startDeg": 200.0,
                "sweepDeg": 140.0,
                "width": 3.0,
                "colorSlot": "arcCol",
                "alpha": 0.9
            }
        ]
    }]
}"##;

#[test]
fn rig_painter_renders_bezier_path_arc_linear_gradient_alpha_and_theme_palettes() {
    let Ok(rig) = serde_json::from_str::<RigDef>(V3_PRIMITIVES_RIG_JSON) else {
        panic!("v3 primitive rig must parse");
    };
    assert!(rig.validate().is_ok());

    let pose = EvaluatedPose::default();
    let overrides = BTreeMap::new();
    let mut cozy_surf = SoftwareSurface::new(80, 80);
    let mut fluent_surf = SoftwareSurface::new(80, 80);

    draw_rig_with_context(
        &mut cozy_surf,
        &RigDrawContext {
            rig: &rig,
            palette_overrides: &overrides,
            entity_palette_by_theme: None,
            theme: RenderThemeId::CompactCozy,
            pose: &pose,
            origin: LocalPointPx { x: 40.0, y: 48.0 },
            scale: 1.0,
            flip_x: false,
        },
    );
    draw_rig_with_context(
        &mut fluent_surf,
        &RigDrawContext {
            rig: &rig,
            palette_overrides: &overrides,
            entity_palette_by_theme: None,
            theme: RenderThemeId::NeutralFluent,
            pose: &pose,
            origin: LocalPointPx { x: 40.0, y: 48.0 },
            scale: 1.0,
            flip_x: false,
        },
    );

    assert!(cozy_surf.non_transparent_count(0, 0, 80, 80) > 400);
    let Some(top_px) = cozy_surf.pixel_bgra(40, 33) else {
        panic!("expected top pixel");
    };
    let Some(bot_px) = cozy_surf.pixel_bgra(40, 60) else {
        panic!("expected bottom pixel");
    };
    assert!(
        top_px[2] > top_px[0],
        "top of gradient must be redder: {top_px:?}"
    );
    assert!(
        bot_px[0] > bot_px[2],
        "bottom of gradient must be bluer: {bot_px:?}"
    );
    assert!(
        top_px[3] > 120 && top_px[3] < 245,
        "alpha=0.75 expected: {top_px:?}"
    );
    assert!(cozy_surf.non_transparent_count(30, 10, 50, 22) > 20);
    assert_ne!(cozy_surf.pixels_bgra(), fluent_surf.pixels_bgra());
}
