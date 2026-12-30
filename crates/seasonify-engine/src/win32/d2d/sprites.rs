use super::*;

#[allow(unsafe_code)]
pub(super) fn create_target_bitmap(
    ctx: &ID2D1DeviceContext,
    swap_chain: &IDXGISwapChain1,
) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        ..Default::default()
    };
    // SAFETY: Buffer 0 of `swap_chain` shares `ctx`'s underlying DXGI device and matches `B8G8R8A8_UNORM`.
    unsafe {
        let surface: IDXGISurface = swap_chain.GetBuffer(0)?;
        ctx.CreateBitmapFromDxgiSurface(&surface, Some(&raw const props))
    }
}

#[allow(unsafe_code)]
fn draw_snowflake_crystal_arms(
    ctx: &ID2D1DeviceContext,
    brush: &ID2D1SolidColorBrush,
    round_stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    r: f32,
) {
    // SAFETY: Called strictly between `ctx.BeginDraw()` and `ctx.EndDraw()` on the same `ID2D1Device` domain as `brush` and `round_stroke`.
    unsafe {
        for arm in 0..3 {
            let ang = (arm as f32) * (std::f32::consts::PI / 3.0);
            let dx = ang.cos() * r;
            let dy = ang.sin() * r;
            ctx.DrawLine(
                D2D_POINT_2F {
                    X: cx - dx,
                    Y: cy - dy,
                },
                D2D_POINT_2F {
                    X: cx + dx,
                    Y: cy + dy,
                },
                brush,
                4.2,
                round_stroke,
            );
            for sign in [-1.0_f32, 1.0] {
                let bx = cx + ang.cos() * r * 0.62 * sign;
                let by = cy + ang.sin() * r * 0.62 * sign;
                for fork in [-0.72_f32, 0.72] {
                    let fang = ang + fork;
                    let fx = bx + fang.cos() * 6.5 * sign;
                    let fy = by + fang.sin() * 6.5 * sign;
                    ctx.DrawLine(
                        D2D_POINT_2F { X: bx, Y: by },
                        D2D_POINT_2F { X: fx, Y: fy },
                        brush,
                        2.8,
                        round_stroke,
                    );
                }
            }
        }
    }
}

#[allow(unsafe_code)]
pub(super) fn create_snowflake_sprite(
    ctx: &ID2D1DeviceContext,
    main_target: &ID2D1Bitmap1,
    brush: &ID2D1SolidColorBrush,
    round_stroke: &ID2D1StrokeStyle,
) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
        ..Default::default()
    };
    // SAFETY: Allocates an uninitialized 64x64 GPU render-target bitmap on `ctx`, renders the crystal sprite, and restores `main_target` before propagating `EndDraw`.
    let bmp = unsafe {
        let bmp = ctx.CreateBitmap(
            D2D_SIZE_U {
                width: 64,
                height: 64,
            },
            None,
            0,
            &raw const props,
        )?;
        ctx.SetTarget(&bmp);
        ctx.BeginDraw();
        ctx.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
        let (cx, cy, r) = (32.0_f32, 32.0_f32, 24.0_f32);
        brush.SetColor(&D2D1_COLOR_F {
            r: 0.78,
            g: 0.90,
            b: 1.0,
            a: 0.22,
        });
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { X: cx, Y: cy },
                radiusX: 22.0,
                radiusY: 22.0,
            },
            brush,
        );
        brush.SetColor(&D2D1_COLOR_F {
            r: 0.84,
            g: 0.94,
            b: 1.0,
            a: 0.96,
        });
        draw_snowflake_crystal_arms(ctx, brush, round_stroke, cx, cy, r);
        brush.SetColor(&D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        });
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { X: cx, Y: cy },
                radiusX: 5.5,
                radiusY: 5.5,
            },
            brush,
        );
        let draw_res = ctx.EndDraw(None, None);
        ctx.SetTarget(main_target);
        draw_res?;
        bmp
    };
    Ok(bmp)
}

pub(super) fn hash_polygon_points(points: &[(f32, f32)]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    points.len().hash(&mut h);
    for &(x, y) in points {
        x.to_bits().hash(&mut h);
        y.to_bits().hash(&mut h);
    }
    h.finish()
}

pub(super) struct CachedPathGeometry {
    pub(super) last_seen: u64,
    points: Vec<(f32, f32)>,
    geometry: ID2D1PathGeometry,
}

#[allow(unsafe_code)]
pub(super) fn build_path_geometry(
    factory: &ID2D1Factory1,
    points: &[(f32, f32)],
    closed_filled: bool,
) -> Option<ID2D1PathGeometry> {
    if points.is_empty() {
        return None;
    }
    let (fig_begin, fig_end) = if closed_filled {
        (D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED)
    } else {
        (D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN)
    };
    // SAFETY: `factory` is a valid single-threaded `ID2D1Factory1`; opens a geometry sink, records `points`, and closes the sink before returning.
    unsafe {
        let geo = factory.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        sink.BeginFigure(
            D2D_POINT_2F {
                X: points[0].0,
                Y: points[0].1,
            },
            fig_begin,
        );
        for &(px, py) in &points[1..] {
            sink.AddLine(D2D_POINT_2F { X: px, Y: py });
        }
        sink.EndFigure(fig_end);
        sink.Close().ok()?;
        Some(geo.into())
    }
}

pub(super) fn get_or_build_cached_geometry(
    cache: &mut HashMap<u64, CachedPathGeometry>,
    factory: &ID2D1Factory1,
    frame_seq: u64,
    points: &[(f32, f32)],
    closed_filled: bool,
) -> Option<ID2D1PathGeometry> {
    let key = hash_polygon_points(points);
    if let Some(entry) = cache.get_mut(&key)
        && entry.points.as_slice() == points
    {
        entry.last_seen = frame_seq;
        return Some(entry.geometry.clone());
    }
    let geo = build_path_geometry(factory, points, closed_filled)?;
    if cache.len() < MAX_GEO_CACHE_ENTRIES || cache.contains_key(&key) {
        cache.insert(
            key,
            CachedPathGeometry {
                last_seen: frame_seq,
                points: points.to_vec(),
                geometry: geo.clone(),
            },
        );
    }
    Some(geo)
}
