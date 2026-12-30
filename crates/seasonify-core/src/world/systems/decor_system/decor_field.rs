use super::*;

impl DecorField {
    pub(crate) fn clear(&mut self) {
        self.attached.clear();
        self.visible.clear();
    }

    pub(crate) fn retain_monitors(&mut self, monitors: &[MonitorInstanceId]) {
        self.attached
            .retain(|key, _| monitors.contains(&key.monitor));
        self.visible.retain(|key| monitors.contains(&key.monitor));
    }

    pub(super) fn place(
        &mut self,
        tick: &mut Tick<'_>,
        mon: &MonitorState,
        id: DecorId,
        def: &DecorDef,
    ) {
        let screen = Edge::new(mon, tick.topology);
        let mut key = Key {
            id,
            monitor: mon.id,
            window: None,
            slot: 0,
        };
        if def.attach_to.contains(&SpawnSurfaceKind::ScreenTop) {
            self.place_edge(tick, key, def, screen);
        }
        if !def.attach_to.is_empty() && !def.attach_to.contains(&SpawnSurfaceKind::WindowTop) {
            return;
        }
        for ledge in tick
            .ctx
            .visible_ledges
            .iter()
            .filter(|l| l.monitor == mon.id)
        {
            let SurfaceKey::Window { id } = ledge.surface else {
                continue;
            };
            let Some(motion) = tick.topology.window_motion(id) else {
                continue;
            };
            let edge = Edge {
                window: Some(id),
                start: Point {
                    x: ledge.x_start as f32 - mon.bounds.left as f32,
                    y: ledge.baseline_y as f32 - mon.bounds.top as f32,
                },
                width: (ledge.x_end as f32 - ledge.x_start as f32).max(0.0),
                right: motion.rect.right as f32 - mon.bounds.left as f32,
                full_width: motion.rect.width() as f32,
                window_vel: motion.vel_px_s,
                ..screen
            };
            key.slot = if key.window == edge.window {
                key.slot + 1
            } else {
                0
            };
            key.window = edge.window;
            self.place_edge(tick, key, def, edge);
        }
    }

    pub(super) fn place_edge(&mut self, tick: &mut Tick<'_>, key: Key, def: &DecorDef, edge: Edge) {
        match def.kind {
            DecorKind::Strand => {
                if let Some(spec) = &def.strand {
                    self.strand(tick, key, def, edge, spec);
                }
            }
            DecorKind::Hanger => {
                if let Some(spec) = &def.hanger {
                    self.row(tick, key, def, edge, spec);
                }
            }
        }
    }

    fn hanger_slot_layout(
        edge: Edge,
        spec: &HangerDecorSpec,
        limit: Option<f32>,
        slot: usize,
        count: usize,
    ) -> (f32, f32, f32) {
        if let Some(profile) = spec.profile.get(slot) {
            (
                edge.right - profile.offset_from_right_dip * edge.dpi,
                profile.length_dip,
                profile.width_dip,
            )
        } else {
            (
                edge.right - (slot as f32 + 0.5) * edge.full_width / count as f32,
                limit.or(spec.initial_length_dip).unwrap_or(24.0),
                4.0,
            )
        }
    }

    fn cut_or_drip_hanger(
        tick: &mut Tick<'_>,
        key: Key,
        def: &DecorDef,
        edge: Edge,
        pendant: &mut Pendant,
        age: f32,
    ) {
        let min_stub = 2.2 * edge.dpi;
        if let Some(t) = tick.hit(
            key,
            def,
            edge,
            [pendant.anchor, pendant.tip()],
            pendant.width,
        ) {
            let old_len = pendant.length;
            let mut piece = *pendant;
            let keep = if pendant.stub {
                min_stub.min(old_len * 0.25)
            } else {
                old_len * t.clamp(0.10, 0.70)
            };
            pendant.length = keep;
            pendant.stub = true;
            piece.anchor = pendant.tip();
            piece.length = (old_len - keep).max(1.0 * edge.dpi);
            piece.width *= 0.85;
            tick.sever(key, def, piece.anchor, Some(piece));
        } else if !pendant.stub {
            tick.drip(key, def, pendant.tip(), age);
        }
    }

    pub(super) fn row(
        &mut self,
        tick: &mut Tick<'_>,
        key: Key,
        def: &DecorDef,
        edge: Edge,
        spec: &HangerDecorSpec,
    ) {
        if edge.full_width < spec.min_width_dip * edge.dpi {
            return;
        }
        let spacing = spec.spacing_dip * edge.dpi;
        let count = if spec.profile.is_empty() {
            (edge.full_width / spacing).floor().clamp(1.0, 4096.0) as usize
        } else {
            spec.profile.len()
        };
        let limit = spec.growth.as_ref().map(|g| g.max_len_dip);
        for slot in 0..count {
            let (x, length, width) = Self::hanger_slot_layout(edge, spec, limit, slot, count);
            if x < edge.start.x || x >= edge.start.x + edge.width {
                continue;
            }
            let key = Key { slot, ..key };
            let max_length = length.min(limit.unwrap_or(length)) * edge.dpi;
            let initial =
                spec.initial_length_dip
                    .unwrap_or(if spec.growth.is_some() { 0.0 } else { length });
            let body = Pendant {
                anchor: Point {
                    x,
                    y: edge.start.y + 2.0 * edge.dpi,
                },
                width: width * edge.dpi,
                length: (initial * edge.dpi).min(max_length),
                stub: false,
            };
            let item = self.attached.entry(key).or_insert(Attachment {
                body: Body::Hanger(body),
                age: 0.0,
                visible: false,
            });
            let Body::Hanger(pendant) = &mut item.body else {
                continue;
            };
            pendant.anchor = body.anchor;
            pendant.width = body.width;
            item.visible = true;
            item.age += tick.ctx.dt_sec;
            self.visible.push(key);
            if !pendant.stub
                && let Some(growth) = &spec.growth
                && tick.matches(&growth.when)
            {
                pendant.length = (pendant.length + growth.rate_dip_s * tick.ctx.dt_sec * edge.dpi)
                    .min(max_length);
            }
            if pendant.length <= 0.0 || (pendant.stub && pendant.length <= 5.0 * edge.dpi) {
                continue;
            }
            Self::cut_or_drip_hanger(tick, key, def, edge, pendant, item.age);
        }
    }

    pub(super) fn strand(
        &mut self,
        tick: &mut Tick<'_>,
        key: Key,
        def: &DecorDef,
        edge: Edge,
        spec: &StrandDecorSpec,
    ) {
        let item = self.attached.entry(key).or_insert_with(|| Attachment {
            body: Body::Strand {
                spring: Spring::default(),
                wire: Wire::new(&edge, spec, Spring::default()),
                gaps: Vec::new(),
            },
            age: 0.0,
            visible: false,
        });
        let Body::Strand { spring, wire, gaps } = &mut item.body else {
            return;
        };
        item.visible = true;
        item.age += tick.ctx.dt_sec;
        self.visible.push(key);
        spring.step(
            &edge,
            spec,
            def.sway_physics.as_ref(),
            tick.ctx.climate.wind_vx_dip_s,
            tick.ctx.dt_sec,
        );
        *wire = Wire::new(&edge, spec, *spring);
        if def.cut.is_some() || def.cuttable == Some(true) {
            gaps.resize(wire.segments(), false);
            if edge.cursor.is_some() || !tick.cuts.is_empty() {
                for (i, gap) in gaps.iter_mut().enumerate().filter(|(_, g)| !**g) {
                    let a = wire.point(i);
                    let b = wire.point(i + 1);
                    if let Some(t) =
                        tick.hit(key, def, edge, [a, b], spec.rope.width_dip * edge.dpi)
                    {
                        *gap = true;
                        let pos = Point {
                            x: a.x + (b.x - a.x) * t,
                            y: a.y + (b.y - a.y) * t,
                        };
                        tick.sever(key, def, pos, None);
                        break;
                    }
                }
            }
        }
        if tick.particles.remaining_particles(key.monitor) == 0 {
            return;
        }
        for ornament in &spec.ornaments {
            let Some(em) = &ornament.emitter else {
                continue;
            };
            let count = tick.due(item.age, em.rate_per_sec);
            if count > 0
                && let Some(particle) = tick.particle(&em.particle)
            {
                for (i, pos) in wire.ornaments(ornament, edge.dpi) {
                    #[cfg(test)]
                    {
                        self.ornament_samples += 1;
                    }
                    if !gaps.get(i).copied().unwrap_or(false) {
                        tick.emit(key, particle, pos, count);
                        if tick.particles.remaining_particles(key.monitor) == 0 {
                            return;
                        }
                    }
                }
            }
        }
    }
}
