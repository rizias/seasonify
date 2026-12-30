use super::super::{DecorCutEvent, TopologyState, monitor_dpi_scale};
use crate::geometry::{LocalPointPx as Point, MonitorState, WindowInstanceId};
use crate::world::{StrandDecorSpec, SwayPhysics};

#[derive(Debug, Copy, Clone, Default)]
pub(super) struct Spring {
    pub offset: [f32; 2],
    velocity: [f32; 2],
}

impl Spring {
    pub fn step(
        &mut self,
        edge: &Edge,
        spec: &StrandDecorSpec,
        physics: Option<&SwayPhysics>,
        wind: f32,
        dt: f32,
    ) {
        let spring = physics.map_or(80.0 * spec.stiffness, |p| p.spring);
        let damping = physics.map_or(4.6, |p| p.damping);
        let limit = physics.map_or(15.0, |p| p.max_sway_dip) * edge.dpi;
        let drag = physics.map_or(14.0, |p| p.window_factor);
        let brush = physics.map_or(0.06, |p| p.cursor_factor);
        let reach = spec
            .sag_dip
            .map_or(edge.width * spec.sag_fraction, |s| s * edge.dpi);
        let near = edge.cursor.is_some_and(|[a, b]| {
            let r = 12.0 * edge.dpi;
            a.x.min(b.x) <= edge.start.x + edge.width + r
                && a.x.max(b.x) >= edge.start.x - r
                && a.y.min(b.y) <= edge.start.y + reach + r
                && a.y.max(b.y) >= edge.start.y - r
        });
        let force = [wind * spec.wind_factor * edge.dpi, 0.0];
        for (i, force) in force.into_iter().enumerate() {
            let impulse = if near {
                edge.cursor_vel[i] * brush
            } else {
                0.0
            };
            let v = self.velocity[i] + impulse - edge.window_vel[i] * dt * drag;
            let v = v.clamp(-limit * 10.0, limit * 10.0);
            self.velocity[i] = (v + (force - spring * self.offset[i]) * dt) / (1.0 + damping * dt);
            self.offset[i] = (self.offset[i] + self.velocity[i] * dt).clamp(-limit, limit);
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Edge {
    pub window: Option<WindowInstanceId>,
    pub start: Point,
    pub width: f32,
    pub right: f32,
    pub full_width: f32,
    pub dpi: f32,
    pub cursor: Option<[Point; 2]>,
    pub window_vel: [f32; 2],
    pub cursor_vel: [f32; 2],
}

impl Edge {
    pub fn new(mon: &MonitorState, topology: &TopologyState) -> Self {
        let width = mon.bounds.width() as f32;
        let cursor = topology
            .prev_cursor
            .zip(topology.cursor_pos)
            .filter(|(a, b)| a != b)
            .map(|(a, b)| {
                [a, b].map(|p| Point {
                    x: (i64::from(p.x) - i64::from(mon.bounds.left)) as f32,
                    y: (i64::from(p.y) - i64::from(mon.bounds.top)) as f32,
                })
            });
        Self {
            window: None,
            start: Point::default(),
            width,
            right: width,
            full_width: width,
            dpi: monitor_dpi_scale(mon),
            window_vel: [0.0; 2],
            cursor,
            cursor_vel: topology.cursor_vel_px_s,
        }
    }
}

pub(super) const MAX_STRAND_ORNAMENTS: usize = 256;

#[derive(Debug, Clone, Copy)]
pub(super) struct Wire {
    start: Point,
    span: f32,
    spans: usize,
    steps: usize,
    sag: f32,
    curvature: f32,
    pub sway: [f32; 2],
}

impl Wire {
    pub fn new(edge: &Edge, spec: &StrandDecorSpec, spring: Spring) -> Self {
        let nominal = spec.span_dip.map_or(edge.width, |s| s * edge.dpi);
        let spans = (edge.width / nominal).round().clamp(1.0, 1024.0) as usize;
        let span = edge.width / spans as f32;
        let steps = (nominal / (spec.segment_dip * edge.dpi))
            .round()
            .clamp(2.0, (8192 / spans) as f32) as usize;
        let mut sway = spring.offset;
        sway[0] = sway[0].clamp(-0.2 * span, 0.2 * span);
        let sag = spec
            .sag_dip
            .map_or(spec.sag_fraction * span, |s| s * edge.dpi);
        let sag = (sag + sway[1]).max(0.0);
        Self {
            start: Point {
                x: edge.start.x,
                y: edge.start.y + edge.dpi,
            },
            span,
            spans,
            steps,
            sag,
            curvature: catenary_curvature(span, sag),
            sway,
        }
    }

    pub fn segments(self) -> usize {
        self.steps * self.spans
    }

    pub fn point(self, i: usize) -> Point {
        self.sample(i / self.steps, (i % self.steps) as f32 / self.steps as f32)
    }

    fn sample(self, span: usize, t: f32) -> Point {
        let belly = if self.curvature < 0.001 {
            4.0 * t * (1.0 - t)
        } else {
            let ratio = ((2.0 * t - 1.0) * self.curvature).sinh() / self.curvature.sinh();
            1.0 - ratio * ratio
        };
        Point {
            x: self.start.x + (span as f32 + t) * self.span + belly * self.sway[0],
            y: self.start.y + belly * self.sag,
        }
    }

    pub fn ornaments(
        self,
        orn: &crate::world::StrandOrnamentDef,
        dpi: f32,
    ) -> impl Iterator<Item = (usize, Point)> {
        let spacing = orn.every_dip.max(6.0) * dpi;
        let radius = orn.radius_dip * dpi;
        let n = (self.span / spacing)
            .round()
            .clamp(1.0, (4096 / self.spans) as f32) as usize;
        (0..self.spans)
            .flat_map(move |s| {
                (1..n).map(move |i| {
                    let segment = s * self.steps + i * self.steps / n;
                    let t = (i * self.steps % n) as f32 / n as f32;
                    let a = self.point(segment);
                    let b = self.point(segment + 1);
                    (
                        segment,
                        Point {
                            x: a.x + (b.x - a.x) * t,
                            y: a.y + (b.y - a.y) * t + radius,
                        },
                    )
                })
            })
            .take(MAX_STRAND_ORNAMENTS)
    }
}

fn catenary_curvature(span: f32, sag: f32) -> f32 {
    let (mut lo, mut hi) = (0.0_f32, 12.0_f32);
    for _ in 0..16 {
        let q = (lo + hi) * 0.5;
        if span * q.sinh().powi(2) < 2.0 * q * sag {
            lo = q;
        } else {
            hi = q;
        }
    }
    lo
}

fn project(a: Point, b: Point, p: Point, radius: f32) -> Option<f32> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    if len2 < f32::EPSILON {
        return None;
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0);
    ((p.x - a.x - t * dx).hypot(p.y - a.y - t * dy) <= radius).then_some(t)
}

pub(super) fn contact(
    a: Point,
    b: Point,
    cursor: Option<[Point; 2]>,
    radius: f32,
    cuts: &[DecorCutEvent],
    monitor: crate::MonitorInstanceId,
    dpi: f32,
) -> Option<f32> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    if let Some([p, q]) = cursor {
        let (vx, vy) = (q.x - p.x, q.y - p.y);
        let cross = dx * vy - dy * vx;
        if cross.abs() > f32::EPSILON {
            let t = ((p.x - a.x) * vy - (p.y - a.y) * vx) / cross;
            let u = ((p.x - a.x) * dy - (p.y - a.y) * dx) / cross;
            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                return Some(t);
            }
        }
        if let Some(t) = project(a, b, q, radius).or_else(|| project(a, b, p, radius)) {
            return Some(t);
        }
        match (project(p, q, a, radius), project(p, q, b, radius)) {
            (Some(_), Some(_)) => return Some(0.5),
            (Some(_), None) => return Some(0.0),
            (None, Some(_)) => return Some(1.0),
            (None, None) => {}
        }
    }
    cuts.iter()
        .filter(|cut| cut.monitor == monitor)
        .find_map(|cut| {
            project(
                a,
                b,
                Point {
                    x: cut.pos[0],
                    y: cut.pos[1],
                },
                radius + cut.radius_dip * dpi,
            )
        })
}
