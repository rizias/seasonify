use super::WinterScenePainter;
use crate::render::{DecorVisual, ParticleVisual, RenderThemeId};
use crate::traits::{ColorRgba, DrawTarget};
use crate::world::{DecorId, DecorKind, ParticleShapeSpec};

fn color([r, g, b, a]: [u8; 4]) -> ColorRgba {
    ColorRgba::from_u8(r, g, b, a)
}

impl WinterScenePainter {
    pub(super) fn draw_decor<T: DrawTarget>(
        item: &DecorVisual,
        scale: f32,
        theme: RenderThemeId,
        target: &mut T,
    ) {
        let [start, .., end] = item.points.as_slice() else {
            return;
        };
        match item.kind {
            DecorKind::Hanger => draw_hanger(item, scale, target),
            DecorKind::Strand => {
                for (pair, &tint) in item.points.windows(2).zip(item.colors.iter().cycle()) {
                    target.stroke_polyline(
                        &[(pair[0].x, pair[0].y), (pair[1].x, pair[1].y)],
                        item.width_px,
                        tint,
                    );
                }
            }
        }

        for (i, ornament) in item.ornaments.iter().enumerate() {
            if item.glow > 0.0 && matches!(ornament.appearance.shape, ParticleShapeSpec::Dot) {
                let x = ornament.pos.x;
                let edge = (x - start.x).abs().min((end.x - x).abs());
                let phase = item.phase + (i + 1) as f32 * 1.15;
                draw_bulb(ornament, phase, item.glow, edge, scale, target);
            } else {
                Self::draw_particle(ornament, scale, theme, target);
            }
        }
    }
}

fn draw_hanger<T: DrawTarget>(item: &DecorVisual, scale: f32, target: &mut T) {
    let ([anchor, tip], [body, facets @ ..]) = (item.points.as_slice(), item.colors.as_ref())
    else {
        return;
    };
    if item.length_px() <= 1.0 {
        return;
    }
    let half = item.width_px * 0.5;
    let tip_half = if item.is_stub {
        half * 0.45
    } else {
        half.min(0.3)
    };
    target.fill_polygon(
        &[
            (anchor.x - half, anchor.y),
            (anchor.x + half, anchor.y),
            (tip.x + tip_half, tip.y),
            (tip.x - tip_half, tip.y),
        ],
        *body,
    );
    if let Some(&facet) = facets.first() {
        let dx = tip.x - anchor.x;
        let dy = tip.y - anchor.y;
        target.fill_polygon(
            &[
                (anchor.x - half * 0.45, anchor.y),
                (anchor.x + half * 0.15, anchor.y),
                (anchor.x + dx * 0.85, anchor.y + dy * 0.85),
                (anchor.x + dx * 0.75 - half * 0.2, anchor.y + dy * 0.75),
            ],
            facet,
        );
    }
    if let Some(&rim) = facets.get(1) {
        target.fill_circle(
            anchor.x - half * 0.15,
            anchor.y + 1.5 * scale,
            scale.max(0.8),
            rim,
        );
    }
}

fn draw_bulb<T: DrawTarget>(
    bulb: &ParticleVisual<DecorId>,
    phase: f32,
    glow: f32,
    edge: f32,
    scale: f32,
    target: &mut T,
) {
    let (x, y) = (bulb.pos.x, bulb.pos.y);
    let tint = color(bulb.color_rgba);
    let alpha = tint.a * bulb.alpha;
    let wave = phase.sin() * 0.5 + 0.5;
    let pulse = 0.20 + 0.80 * wave * wave;
    let bloom = ((4.5 + 3.8 * pulse) * scale).min(edge);
    target.fill_circle(x, y, bloom, tint.with_alpha(alpha * 0.38 * pulse * glow));
    let base = ColorRgba::new(tint.r * 0.25, tint.g * 0.25, tint.b * 0.25, alpha * 0.82);
    target.fill_circle(x, y, bulb.radius + 0.1 * scale, base);
    target.fill_circle(
        x,
        y,
        bulb.radius,
        tint.with_alpha(alpha * (0.32 + 0.68 * pulse)),
    );
    if pulse > 0.68 {
        let spark = (pulse - 0.68) / 0.32;
        target.fill_circle(
            x,
            y,
            (1.1 + 0.6 * spark) * scale,
            ColorRgba::new(1.0, 1.0, 1.0, alpha * spark * glow),
        );
    }
}
