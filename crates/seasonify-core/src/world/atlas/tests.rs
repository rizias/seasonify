use super::*;
use crate::offscreen::SoftwareSurface;
use crate::traits::{ColorRgba, DrawTarget};

#[test]
fn tiny_sprite_sheets_hit_the_index_limit_before_the_byte_limit() -> Result<(), String> {
    let mut store = SpriteAtlasStore::new();
    for i in 0..MAX_SPRITE_SHEETS {
        let id = store.insert_premul_bgra(format!("sheet-{i}"), 1, 1, vec![0; 4])?;
        assert_eq!(usize::from(id.0), i);
    }
    assert!(store.len() < usize::from(u16::MAX));
    let mut extra = SpriteAtlasStore::new();
    extra.insert_premul_bgra("extra", 1, 1, vec![0; 4])?;
    assert!(store.merge_pack(&mut extra).is_err());
    assert!(store.insert_premul_bgra("extra", 1, 1, vec![0; 4]).is_err());
    assert!(store.get_by_key("extra").is_none());
    assert_eq!(store.total_bytes(), 4 * MAX_SPRITE_SHEETS);
    Ok(())
}

#[test]
fn sprite_atlas_store_blocks_traversal_and_oversized_png_bombs() {
    assert!(validate_relative_sheet_path("../escape.png").is_err());
    assert!(validate_relative_sheet_path("/etc/passwd").is_err());
    assert!(validate_relative_sheet_path("sprites\\bad.png").is_err());
    assert!(validate_relative_sheet_path("C:/windows/win.ini").is_err());
    assert!(validate_relative_sheet_path("sprites/star.png").is_ok());

    let mut bomb = vec![0u8; 33];
    bomb[..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    bomb[8..12].copy_from_slice(&13u32.to_be_bytes());
    bomb[12..16].copy_from_slice(b"IHDR");
    bomb[16..20].copy_from_slice(&4097u32.to_be_bytes());
    bomb[20..24].copy_from_slice(&4096u32.to_be_bytes());
    let mut store = SpriteAtlasStore::new();
    assert_eq!(MAX_ATLAS_DIM_PX, 4096);
    assert_eq!(MAX_SINGLE_ATLAS_BYTES, 64 * 1024 * 1024);
    assert_eq!(MAX_TOTAL_ATLAS_BYTES, 512 * 1024 * 1024);
    let Err(err) = store.decode_png_bytes("bomb", &bomb) else {
        panic!("4097x4096 PNG must be rejected before allocation");
    };
    assert!(err.contains("4097x4096") && err.contains("4096"));
}

#[test]
fn sprite_atlas_store_decodes_png_and_premultiplies_bgra() {
    let mut store = SpriteAtlasStore::new();
    let mut surf = SoftwareSurface::new(16, 16);
    surf.fill_rounded_rect(
        2.0,
        2.0,
        12.0,
        12.0,
        2.0,
        ColorRgba::from_u8(240, 80, 40, 255),
    );
    let png_bytes = surf.to_png_over_bg(0, 0, 0);
    let Ok(id) = store.decode_png_bytes("test-sprite", &png_bytes) else {
        panic!("expected valid PNG decode");
    };
    let Some(atlas) = store.get(id) else {
        panic!("expected stored atlas");
    };
    assert_eq!((atlas.width_px, atlas.height_px), (16, 16));
    let idx = (8 * 16 + 8) * 4;
    assert_eq!(atlas.bgra_premul[idx], 40);
    assert_eq!(atlas.bgra_premul[idx + 1], 80);
    assert_eq!(atlas.bgra_premul[idx + 2], 240);
    assert_eq!(atlas.bgra_premul[idx + 3], 255);
    assert_eq!(store.total_bytes(), 16 * 16 * 4);
}
