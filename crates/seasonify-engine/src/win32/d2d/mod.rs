mod atlas_cache;
mod draw;
mod sprites;
pub use atlas_cache::GpuAtlasCache;
pub use draw::D2DSurface;
use sprites::{
    CachedPathGeometry, create_snowflake_sprite, create_target_bitmap, get_or_build_cached_geometry,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use seasonify_core::render::TintTransform;
use seasonify_core::{
    ColorRgba, DecodedAtlas, DrawTarget, FROST_CANVAS_H, FROST_CANVAS_W, FROST_GRID_CELLS,
    FROST_GRID_COLS, FROST_GRID_ROWS, FrostFieldVisual, FrostPatternLut, MAX_TOTAL_ATLAS_BYTES,
    SpriteDrawParams, SpriteSheetId,
};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_CAP_STYLE_ROUND, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_INTERPOLATION_MODE_LINEAR,
    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_LINE_JOIN_ROUND, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES1, D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device,
    ID2D1DeviceContext, ID2D1Factory1, ID2D1PathGeometry, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_11_0,
    D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
};
use windows::core::{Interface, Result};
use windows_numerics::{Matrix3x2, Vector2 as D2D_POINT_2F};

const MAX_GEO_CACHE_ENTRIES: usize = 512;

pub(super) struct CachedBitmap {
    pub(super) bitmap: ID2D1Bitmap1,
    pub(super) generation: u64,
    pub(super) tint: Option<TintTransform>,
    pub(super) bytes: usize,
}

pub(super) fn tinted_bytes(atlas: &DecodedAtlas, tint: TintTransform) -> Vec<u8> {
    let mut data = atlas.bgra_premul.to_vec();
    for px in data.chunks_exact_mut(4) {
        let src = std::array::from_fn(|i| f32::from(px[i]));
        let dst = tint.premultiplied_bgra(src);
        px.copy_from_slice(&dst.map(|v| v.round() as u8));
    }
    data
}

pub type FrostDoodleKey = [(u8, i16, i16, u8, u8); 4];
pub type FrostCacheKey = (
    [u8; FROST_GRID_CELLS],
    u8,
    Option<[i32; 4]>,
    u16,
    u16,
    FrostDoodleKey,
);

pub struct GpuContext {
    pub d3d_device: ID3D11Device,
    pub dxgi_factory: IDXGIFactory2,
    pub d2d_factory: ID2D1Factory1,
    pub d2d_device: ID2D1Device,
    pub dcomp_device: Option<IDCompositionDevice>,
    pub atlas_cache: Rc<RefCell<GpuAtlasCache>>,
}

impl GpuContext {
    pub fn new(with_dcomp: bool) -> Result<Self> {
        Self::new_with_epoch(with_dcomp, 1)
    }

    #[allow(unsafe_code)]
    pub fn new_with_epoch(with_dcomp: bool, gpu_epoch: u64) -> Result<Self> {
        let levels = [
            D3D_FEATURE_LEVEL_11_1,
            D3D_FEATURE_LEVEL_11_0,
            D3D_FEATURE_LEVEL_10_0,
        ];
        let mut device: Option<ID3D11Device> = None;

        // SAFETY: `levels` and `device` are valid stack arguments for Direct3D 11 device creation with BGRA support.
        let hr = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&raw mut device),
                None,
                None,
            )
        };
        if hr.is_err() {
            // SAFETY: Identical stack parameters falling back to Microsoft's built-in `D3D_DRIVER_TYPE_WARP` device.
            unsafe {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&raw mut device),
                    None,
                    None,
                )?;
            }
        }
        let d3d_device = device.ok_or_else(windows::core::Error::from_win32)?;
        let dxgi_device: IDXGIDevice = d3d_device.cast()?;
        // SAFETY: `dxgi_device` is a live COM interface queried from `d3d_device`; `GetAdapter`/`GetParent`/`D2D1CreateFactory`/`CreateDevice` follow standard COM lifetimes.
        let (dxgi_factory, d2d_factory, d2d_device, dcomp_device) = unsafe {
            let adapter = dxgi_device.GetAdapter()?;
            let dxgi_factory: IDXGIFactory2 = adapter.GetParent()?;
            let d2d_factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d_device = d2d_factory.CreateDevice(&dxgi_device)?;
            let dcomp_device = if with_dcomp {
                Some(DCompositionCreateDevice(&dxgi_device)?)
            } else {
                None
            };
            (dxgi_factory, d2d_factory, d2d_device, dcomp_device)
        };

        Ok(Self {
            d3d_device,
            dxgi_factory,
            d2d_factory,
            d2d_device,
            dcomp_device,
            atlas_cache: Rc::new(RefCell::new(GpuAtlasCache::new(gpu_epoch))),
        })
    }

    pub fn clear_atlas_cache(&self) {
        self.atlas_cache.borrow_mut().clear();
    }

    #[allow(unsafe_code)]
    pub fn create_hwnd_surface(&self, hwnd: HWND, width: u32, height: u32) -> Result<D2DSurface> {
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width.max(1),
            Height: height.max(1),
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: 0,
        };
        // SAFETY: `self.d3d_device` and `hwnd` are live handles and `desc` is a valid flip-discard swap chain descriptor.
        let swap_chain = unsafe {
            self.dxgi_factory.CreateSwapChainForHwnd(
                &self.d3d_device,
                hwnd,
                &raw const desc,
                None,
                None,
            )?
        };
        self.build_surface(swap_chain, width, height, None, None)
    }

    #[allow(unsafe_code)]
    pub fn create_dcomp_surface(&self, hwnd: HWND, width: u32, height: u32) -> Result<D2DSurface> {
        let dcomp = self
            .dcomp_device
            .as_ref()
            .ok_or_else(windows::core::Error::from_win32)?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width.max(1),
            Height: height.max(1),
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };
        // SAFETY: `dcomp`, `self.d3d_device`, and `hwnd` are valid; the composition visual tree is bound and committed atomically.
        let (swap_chain, target, visual) = unsafe {
            let sc = self.dxgi_factory.CreateSwapChainForComposition(
                &self.d3d_device,
                &raw const desc,
                None,
            )?;
            let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = dcomp.CreateVisual()?;
            visual.SetContent(&sc)?;
            target.SetRoot(&visual)?;
            dcomp.Commit()?;
            (sc, target, visual)
        };
        self.build_surface(swap_chain, width, height, Some(target), Some(visual))
    }

    #[allow(unsafe_code)]
    fn build_surface(
        &self,
        swap_chain: IDXGISwapChain1,
        width: u32,
        height: u32,
        dcomp_target: Option<IDCompositionTarget>,
        dcomp_visual: Option<IDCompositionVisual>,
    ) -> Result<D2DSurface> {
        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES1 {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            ..Default::default()
        };
        // SAFETY: `self.d2d_device` and `swap_chain` belong to the same `ID3D11Device` domain; locks D2D context to 96 DPI (1:1 physical pixels).
        let (ctx, target_bitmap, brush, round_stroke) = unsafe {
            let ctx = self
                .d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            ctx.SetDpi(96.0, 96.0);
            let target_bitmap = create_target_bitmap(&ctx, &swap_chain)?;
            ctx.SetTarget(&target_bitmap);
            let brush = ctx.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                },
                None,
            )?;
            let round_stroke: ID2D1StrokeStyle = self
                .d2d_factory
                .CreateStrokeStyle(&raw const stroke_props, None)?
                .into();
            (ctx, target_bitmap, brush, round_stroke)
        };

        let snowflake_sprite =
            create_snowflake_sprite(&ctx, &target_bitmap, &brush, &round_stroke).ok();

        Ok(D2DSurface {
            width: width.max(1),
            height: height.max(1),
            swap_chain,
            ctx,
            factory: self.d2d_factory.clone(),
            _target_bitmap: target_bitmap,
            brush,
            round_stroke,
            snowflake_sprite,
            frost_canvas_bmp: None,
            frost_lut: None,
            frost_staging_bgra: Vec::new(),
            frost_last_key: None,
            atlas_cache: Rc::clone(&self.atlas_cache),
            fill_geo_cache: HashMap::with_capacity(64),
            stroke_geo_cache: HashMap::with_capacity(32),
            frame_seq: 0,
            origin_offset: (0.0, 0.0),
            _dcomp_target: dcomp_target,
            _dcomp_visual: dcomp_visual,
        })
    }

    #[allow(unsafe_code)]
    pub fn commit_dcomp(&self) -> Result<()> {
        if let Some(dcomp) = &self.dcomp_device {
            // SAFETY: `dcomp` is a live `IDCompositionDevice` created on this thread.
            unsafe { dcomp.Commit()? };
        }
        Ok(())
    }
}

#[allow(unsafe_code)]
#[cfg(test)]
mod tests;
