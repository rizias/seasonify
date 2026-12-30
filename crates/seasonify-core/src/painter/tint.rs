use crate::render::{AtmosphereVisual, TintTransform};
use crate::traits::{ColorRgba, DrawTarget};
use crate::world::{DecodedAtlas, SpriteDrawParams, TintBlendMode};

pub(super) struct TintTarget<'a, T> {
    inner: &'a mut T,
    transform: TintTransform,
}

impl<'a, T: DrawTarget> TintTarget<'a, T> {
    pub(super) fn new(inner: &'a mut T, layers: &[AtmosphereVisual], origin: (f32, f32)) -> Self {
        let mut transform = TintTransform {
            gain: [1.0; 3],
            bias: [0.0; 3],
        };
        let mut background = [0.0; 3];
        let mut alpha = 0.0;
        for layer in layers {
            let AtmosphereVisual::Tint { color_rgba, blend } = layer else {
                continue;
            };
            let a = f32::from(color_rgba[3]) / 255.0;
            for (i, dst) in background.iter_mut().enumerate() {
                let src = f32::from(color_rgba[i]) / 255.0 * a;
                let (gain, bias) = match blend {
                    TintBlendMode::Normal => (1.0 - a, src),
                    TintBlendMode::Multiply => (1.0 - a + src, 0.0),
                    TintBlendMode::Screen => (1.0 - src, src),
                };
                transform.gain[i] *= gain;
                transform.bias[i] = transform.bias[i] * gain + bias;
                *dst = *dst * gain + bias * alpha + src * (1.0 - alpha);
            }
            alpha += a * (1.0 - alpha);
        }
        if alpha > 0.0 {
            let [r, g, b] = background.map(|channel| channel / alpha);
            inner.fill_rounded_rect(
                origin.0 - 1.0,
                origin.1 - 1.0,
                inner.width_px() as f32 + 2.0,
                inner.height_px() as f32 + 2.0,
                0.0,
                ColorRgba::new(r, g, b, alpha),
            );
        }
        Self { inner, transform }
    }

    fn color(&self, c: ColorRgba) -> ColorRgba {
        let [r, g, b] = self.transform.rgb([c.r, c.g, c.b], 1.0);
        ColorRgba::new(r, g, b, c.a)
    }
}

impl<T: DrawTarget> DrawTarget for TintTarget<'_, T> {
    fn width_px(&self) -> u32 {
        self.inner.width_px()
    }
    fn height_px(&self) -> u32 {
        self.inner.height_px()
    }
    fn clear_transparent(&mut self) {
        self.inner.clear_transparent();
    }

    fn fill_circle(&mut self, x: f32, y: f32, radius: f32, c: ColorRgba) {
        self.inner.fill_circle(x, y, radius, self.color(c));
    }
    fn fill_ellipse(&mut self, x: f32, y: f32, rx: f32, ry: f32, c: ColorRgba) {
        self.inner.fill_ellipse(x, y, rx, ry, self.color(c));
    }
    fn fill_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        radius: f32,
        color: ColorRgba,
    ) {
        self.inner
            .fill_rounded_rect(x, y, width, height, radius, self.color(color));
    }
    fn fill_polygon(&mut self, pts: &[(f32, f32)], c: ColorRgba) {
        self.inner.fill_polygon(pts, self.color(c));
    }
    fn stroke_polyline(&mut self, pts: &[(f32, f32)], width: f32, c: ColorRgba) {
        self.inner.stroke_polyline(pts, width, self.color(c));
    }
    fn draw_sprite(&mut self, atlas: &DecodedAtlas, mut params: SpriteDrawParams) -> bool {
        params.tint = Some(self.transform);
        self.inner.draw_sprite(atlas, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SoftwareSurface, world::SpriteSheetId};

    #[test]
    fn tint_blends_vectors_and_premultiplied_sprites_over_transparency() -> Result<(), String> {
        let atlas = DecodedAtlas::try_new(SpriteSheetId(1), 1, 1, [64, 128, 192, 255].into())?;
        for (mode, expected) in [
            (TintBlendMode::Normal, [32, 64, 224, 255]),
            (TintBlendMode::Multiply, [32, 64, 192, 255]),
            (TintBlendMode::Screen, [64, 128, 224, 255]),
        ] {
            let mut canvas = SoftwareSurface::new(12, 4);
            let mut target = TintTarget::new(
                &mut canvas,
                &[AtmosphereVisual::Tint {
                    color_rgba: [255, 0, 0, 128],
                    blend: mode,
                }],
                (0.0, 0.0),
            );
            target.fill_rounded_rect(
                0.0,
                0.0,
                4.0,
                4.0,
                0.0,
                ColorRgba::from_u8(192, 128, 64, 255),
            );
            assert!(target.draw_sprite(
                &atlas,
                SpriteDrawParams {
                    src_px: [0.0, 0.0, 1.0, 1.0],
                    dst_px: [4.0, 0.0, 4.0, 4.0],
                    rotation_rad: 0.0,
                    flip_x: false,
                    alpha: 1.0,
                    nearest_neighbor: true,
                    tint: None,
                }
            ));
            assert_eq!(canvas.pixel_bgra(2, 2), Some(expected), "{mode:?} vector");
            assert_eq!(canvas.pixel_bgra(6, 2), Some(expected), "{mode:?} sprite");
            assert_eq!(canvas.pixel_bgra(10, 2), Some([0, 0, 128, 128]));
        }
        Ok(())
    }
}
