use super::geometry::MAX_STRAND_ORNAMENTS;
use super::{Body, DecorField, Key, Pendant, Wire, monitor_dpi_scale};
use crate::render::{DecorAppearance, DecorVisual, ParticleVisual};
use crate::world::{ArenaEmitContext, DecorId, DecorKind};
use std::sync::Arc;

const MAX_MONITOR_ORNAMENTS: usize = 1024;

struct DecorOutput<'a> {
    items: &'a mut Vec<DecorVisual>,
    used: usize,
    ornaments_left: usize,
}

impl DecorOutput<'_> {
    fn next(
        &mut self,
        id: DecorId,
        kind: DecorKind,
        colors: &Arc<[crate::ColorRgba]>,
    ) -> &mut DecorVisual {
        if self.used == self.items.len() {
            self.items.push(DecorVisual {
                decor_id: id,
                kind,
                points: Vec::new(),
                colors: colors.clone(),
                ornaments: Vec::new(),
                width_px: 0.0,
                phase: 0.0,
                glow: 0.0,
                sway_x_px: 0.0,
                sway_y_px: 0.0,
                is_stub: false,
            });
        }
        let item = &mut self.items[self.used];
        self.used += 1;
        item.decor_id = id;
        item.kind = kind;
        item.points.clear();
        item.colors.clone_from(colors);
        item.ornaments.clear();
        item
    }
}

impl DecorField {
    pub(crate) fn emit(&self, ctx: &ArenaEmitContext<'_>, out: &mut Vec<DecorVisual>) {
        let mut output = DecorOutput {
            items: out,
            used: 0,
            ornaments_left: MAX_MONITOR_ORNAMENTS,
        };
        for key in self.visible.iter().filter(|k| k.monitor == ctx.monitor.id) {
            let Some(state) = self.attached.get(key) else {
                continue;
            };
            let Some(style) = ctx.registry.decor_styles.get(usize::from(key.id.0)) else {
                continue;
            };
            match &state.body {
                Body::Hanger(p) => emit_pendant(ctx, &mut output, key.id, *p, style),
                Body::Strand { wire, gaps, .. } => {
                    emit_wire(ctx, &mut output, *key, style, *wire, gaps, state.age);
                }
            }
        }
        output.items.truncate(output.used);
    }
}

fn emit_pendant(
    ctx: &ArenaEmitContext<'_>,
    out: &mut DecorOutput<'_>,
    id: DecorId,
    p: Pendant,
    style: &DecorAppearance,
) {
    if p.length <= 0.0 {
        return;
    }
    let item = out.next(
        id,
        DecorKind::Hanger,
        &style.colors[ctx.scene.theme as usize],
    );
    item.points.extend([p.anchor, p.tip()]);
    item.width_px = p.width;
    item.phase = 0.0;
    item.glow = 0.0;
    item.sway_x_px = 0.0;
    item.sway_y_px = 0.0;
    item.is_stub = p.stub;
}

fn emit_wire(
    ctx: &ArenaEmitContext<'_>,
    out: &mut DecorOutput<'_>,
    key: Key,
    style: &DecorAppearance,
    wire: Wire,
    gaps: &[bool],
    age: f32,
) {
    let Some(spec) = &ctx.registry.decor_defs()[usize::from(key.id.0)].strand else {
        return;
    };
    let dpi = monitor_dpi_scale(ctx.monitor);
    let theme = ctx.scene.theme;
    let base = out.used;
    let mut start = 0;
    for end in gaps
        .iter()
        .enumerate()
        .filter_map(|(i, &gap)| gap.then_some(i))
        .chain([wire.segments()])
    {
        if start < end {
            let item = out.next(key.id, DecorKind::Strand, &style.colors[theme as usize]);
            item.points.extend((start..=end).map(|i| wire.point(i)));
            item.width_px = (spec.rope.width_dip * dpi).max(1.0);
            item.phase = age * spec.twinkle_hz * std::f32::consts::TAU;
            item.glow = spec.glow * if ctx.climate.solar_is_night { 1.0 } else { 0.7 };
            item.sway_x_px = wire.sway[0];
            item.sway_y_px = wire.sway[1];
            item.is_stub = false;
        }
        start = end + 1;
    }
    let mut remaining = MAX_STRAND_ORNAMENTS.min(out.ornaments_left);
    for (orn, appearance) in spec.ornaments.iter().zip(&style.ornaments) {
        if remaining == 0 {
            break;
        }
        let mut sections = out.items[base..out.used].iter_mut().peekable();
        for (i, (segment, pos)) in wire.ornaments(orn, dpi).take(remaining).enumerate() {
            if gaps.get(segment).copied().unwrap_or(false) {
                continue;
            }
            while sections
                .peek()
                .is_some_and(|s| s.points.last().is_some_and(|p| p.x < pos.x))
            {
                sections.next();
            }
            let Some(section) = sections.peek_mut() else {
                break;
            };
            remaining -= 1;
            out.ornaments_left -= 1;
            section.ornaments.push(ParticleVisual {
                def_id: key.id,
                appearance: appearance.clone(),
                color_rgba: appearance.color(theme, i + 1),
                velocity: [0.0; 2],
                pos,
                radius: orn.radius_dip * dpi,
                rotation_rad: 0.0,
                alpha: 1.0,
            });
        }
    }
}
