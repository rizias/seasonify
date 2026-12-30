use super::WinterScenePainter;
use crate::render::{ParticleVisual, RenderThemeId};
use crate::world::ContentRegistry;
use crate::{
    LocalPointPx, ParticleAppearance, SoftwareSurface, encode_png_rgba, validate_pack_file,
};

#[test]
fn pack_sprite_draws_the_selected_frame_and_rejects_an_outside_frame()
-> Result<(), Box<dyn std::error::Error>> {
    let dir =
        std::env::temp_dir().join(format!("seasonify-particle-sprite-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let path = dir.join("sprite.pack.json");
    let json = r#"{"schemaVersion":3,"packId":"test.sprite","kind":"world",
        "version":"1","names": {"en": "Sprite", "ru": "Sprite"},
        "particles":[{"id":"test.mark","shape":{"kind":"sprite","sheet":"mark.png",
            "frame":[1,0],"frameWPx":1,"frameHPx":1}}]}"#;
    std::fs::write(&path, json)?;
    std::fs::write(
        dir.join("mark.png"),
        encode_png_rgba(2, 1, &[255, 0, 0, 255, 0, 255, 0, 255]),
    )?;
    let report = validate_pack_file(&path);
    let (registry, warnings) = ContentRegistry::load_with_dir(&dir);
    std::fs::write(&path, json.replace("[1,0]", "[2,0]"))?;
    let invalid = validate_pack_file(&path);
    std::fs::remove_file(path)?;
    std::fs::remove_file(dir.join("mark.png"))?;
    std::fs::remove_dir(dir)?;

    assert_eq!(report?.atlases_checked, 1);
    assert!(invalid.is_err());
    assert!(warnings.is_empty(), "{warnings:?}");
    let id = registry
        .particle_id_for("test.mark")
        .ok_or("missing sprite definition")?;
    let def = registry
        .particle_by_id(id)
        .ok_or("missing sprite definition")?;
    let particle = ParticleVisual {
        def_id: id,
        appearance: ParticleAppearance::resolve(def, &registry),
        color_rgba: [255; 4],
        velocity: [0.0; 2],
        pos: LocalPointPx { x: 8.0, y: 8.0 },
        radius: 3.0,
        rotation_rad: 0.0,
        alpha: 1.0,
    };
    let mut target = SoftwareSurface::new(16, 16);
    WinterScenePainter::draw_particle(&particle, 1.0, RenderThemeId::PixelArt, &mut target);
    assert_eq!(target.pixel_bgra(8, 8), Some([0, 255, 0, 255]));
    Ok(())
}
