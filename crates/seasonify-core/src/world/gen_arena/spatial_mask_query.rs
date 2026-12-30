use super::*;

#[derive(Debug, Clone, Copy)]
pub struct SpatialMaskQuery {
    pub monitor: MonitorInstanceId,
    pub origin_px: LocalPointPx,
    pub radius_dip: f32,
    pub mask: TagMask,
    pub dpi_scale: f32,
    pub exclude: Option<EntityInstanceId>,
}

#[derive(Debug, Clone)]
pub struct FlatSpatialGrid {
    pub(super) heads: [u32; SPATIAL_BUCKET_COUNT],
    pub(super) tails: [u32; SPATIAL_BUCKET_COUNT],
    pub(super) entries: Vec<(SpatialCellEntry, u32)>,
    pub(super) tagged_buckets: Vec<[u64; SPATIAL_BUCKET_COUNT / 64]>,
}

impl Default for FlatSpatialGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl FlatSpatialGrid {
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_ARENA_CAPACITY)
    }

    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            heads: [u32::MAX; SPATIAL_BUCKET_COUNT],
            tails: [u32::MAX; SPATIAL_BUCKET_COUNT],
            entries: Vec::with_capacity(capacity),
            tagged_buckets: vec![[0; SPATIAL_BUCKET_COUNT / 64]; crate::world::MAX_TAG_BITS],
        }
    }

    pub const fn len(&self) -> usize {
        self.entries.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.heads.fill(u32::MAX);
        self.entries.clear();
        self.tagged_buckets.fill([0; SPATIAL_BUCKET_COUNT / 64]);
    }

    pub(super) fn bucket(&self, index: usize) -> impl Iterator<Item = &SpatialCellEntry> {
        let mut next = self.heads[index];
        std::iter::from_fn(move || {
            let (entry, link) = self.entries.get(next as usize)?;
            next = *link;
            Some(entry)
        })
    }

    pub fn insert(
        &mut self,
        id: EntityInstanceId,
        monitor: MonitorInstanceId,
        x_px: f32,
        y_px: f32,
        tag_mask_or_id: u32,
        dpi_scale: f32,
    ) {
        let mut tags = TagMask::EMPTY;
        tags.insert(tag_mask_or_id as usize);
        self.insert_moving(
            SpatialCellEntry {
                id,
                monitor,
                x_px,
                y_px,
                vx_px_s: 0.0,
                vy_px_s: 0.0,
                tag_mask_or_id,
                tags,
            },
            dpi_scale,
        );
    }

    pub fn insert_tagged_entity(
        &mut self,
        id: EntityInstanceId,
        monitor: MonitorInstanceId,
        pos_px: [f32; 2],
        vel_px_s: [f32; 2],
        tags: TagMask,
        dpi_scale: f32,
    ) {
        self.insert_moving(
            SpatialCellEntry {
                id,
                monitor,
                x_px: pos_px[0],
                y_px: pos_px[1],
                vx_px_s: vel_px_s[0],
                vy_px_s: vel_px_s[1],
                tag_mask_or_id: u32::MAX,
                tags,
            },
            dpi_scale,
        );
    }

    pub fn insert_moving(&mut self, mut entry: SpatialCellEntry, dpi_scale: f32) {
        if !entry.x_px.is_finite() || !entry.y_px.is_finite() {
            return;
        }
        if (entry.tag_mask_or_id as usize) < 256 {
            entry.tags.insert(entry.tag_mask_or_id as usize);
        }
        let s = dpi_scale.max(0.5);
        let cx = (entry.x_px / (SPATIAL_CELL_DIP * s)).floor() as i32;
        let cy = (entry.y_px / (SPATIAL_CELL_DIP * s)).floor() as i32;
        let bidx = hash_cell(entry.monitor, cx, cy);
        for (i, mut bits) in entry.tags.0.into_iter().enumerate() {
            while bits != 0 {
                let tag = i * 64 + bits.trailing_zeros() as usize;
                self.tagged_buckets[tag][bidx / 64] |= 1 << (bidx % 64);
                bits &= bits - 1;
            }
        }
        let index = self.entries.len() as u32;
        if self.heads[bidx] == u32::MAX {
            self.heads[bidx] = index;
        } else {
            self.entries[self.tails[bidx] as usize].1 = index;
        }
        self.tails[bidx] = index;
        self.entries.push((entry, u32::MAX));
    }

    pub fn find_entity_pos(
        &self,
        target: EntityInstanceId,
    ) -> Option<(MonitorInstanceId, LocalPointPx)> {
        self.entries
            .iter()
            .find(|(e, _)| e.id == target)
            .map(|(e, _)| {
                (
                    e.monitor,
                    LocalPointPx {
                        x: e.x_px,
                        y: e.y_px,
                    },
                )
            })
    }

    pub fn query_any_mask(&self, q: SpatialMaskQuery) -> bool {
        if q.mask.is_empty() || !q.radius_dip.is_finite() || q.radius_dip <= 0.0 {
            return false;
        }
        let s = q.dpi_scale.max(0.5);
        let r2 = (q.radius_dip * s) * (q.radius_dip * s);
        let mut found = false;
        self.for_each_mask_candidate(&q, |e| {
            if dist_sq(q.origin_px, e.x_px, e.y_px) <= r2 {
                found = true;
            }
        });
        found
    }

    pub fn query_nearest_mask(&self, q: SpatialMaskQuery) -> Option<SpatialHit> {
        self.query_nearest_mask_where(q, |_| true)
    }

    pub(crate) fn query_nearest_mask_where(
        &self,
        q: SpatialMaskQuery,
        accept: impl Fn(&SpatialCellEntry) -> bool,
    ) -> Option<SpatialHit> {
        if q.mask.is_empty() || !q.radius_dip.is_finite() || q.radius_dip <= 0.0 {
            return None;
        }
        let s = q.dpi_scale.max(0.5);
        let mut best_d2 = (q.radius_dip * s) * (q.radius_dip * s);
        let mut best: Option<SpatialHit> = None;
        self.for_each_mask_candidate(&q, |e| {
            let d2 = dist_sq(q.origin_px, e.x_px, e.y_px);
            if (d2 < best_d2 || (d2 <= best_d2 && best.is_none_or(|b| e.id.slot < b.id.slot)))
                && accept(e)
            {
                best_d2 = d2;
                best = Some(SpatialHit {
                    id: e.id,
                    pos_px: LocalPointPx {
                        x: e.x_px,
                        y: e.y_px,
                    },
                    dist_px: d2.sqrt(),
                });
            }
        });
        best
    }

    pub fn collect_within_mask(&self, q: SpatialMaskQuery, out: &mut Vec<SpatialHit>) {
        out.clear();
        if q.mask.is_empty() || !q.radius_dip.is_finite() || q.radius_dip <= 0.0 {
            return;
        }
        let s = q.dpi_scale.max(0.5);
        let r2 = (q.radius_dip * s) * (q.radius_dip * s);
        self.for_each_mask_candidate(&q, |e| {
            let d2 = dist_sq(q.origin_px, e.x_px, e.y_px);
            if d2 <= r2 && !out.iter().any(|h| h.id == e.id) {
                out.push(SpatialHit {
                    id: e.id,
                    pos_px: LocalPointPx {
                        x: e.x_px,
                        y: e.y_px,
                    },
                    dist_px: d2.sqrt(),
                });
            }
        });
    }

    pub fn any_within(
        &self,
        monitor: MonitorInstanceId,
        origin_px: LocalPointPx,
        radius_dip: f32,
        tag_mask_or_id: u32,
        dpi_scale: f32,
    ) -> bool {
        self.query_any(SpatialQuery {
            monitor,
            origin_px,
            radius_dip,
            tag_mask_or_id,
            dpi_scale,
            exclude: None,
        })
    }

    pub fn nearest_within(
        &self,
        monitor: MonitorInstanceId,
        origin_px: LocalPointPx,
        radius_dip: f32,
        tag_mask_or_id: u32,
        dpi_scale: f32,
    ) -> Option<SpatialHit> {
        self.query_nearest(SpatialQuery {
            monitor,
            origin_px,
            radius_dip,
            tag_mask_or_id,
            dpi_scale,
            exclude: None,
        })
    }

    pub(super) fn any_candidate(
        &self,
        q: &SpatialQuery,
        matches: impl Fn(&SpatialCellEntry) -> bool,
    ) -> bool {
        if let Some(mask) = self.tagged_buckets.get(q.tag_mask_or_id as usize)
            && mask.iter().map(|m| m.count_ones()).sum::<u32>() <= 8
        {
            for (i, &word) in mask.iter().enumerate() {
                let mut bits = word;
                while bits != 0 {
                    let index = i * 64 + bits.trailing_zeros() as usize;
                    if self.bucket(index).any(|e| {
                        e.monitor == q.monitor
                            && e.tags.contains(q.tag_mask_or_id as usize)
                            && q.exclude != Some(e.id)
                            && matches(e)
                    }) {
                        return true;
                    }
                    bits &= bits - 1;
                }
            }
            return false;
        }
        let mut found = false;
        self.for_each_candidate(q, |entry| found = found || matches(entry));
        found
    }

    pub fn query_any(&self, q: SpatialQuery) -> bool {
        self.query_any_where(q, |_| true)
    }

    pub(crate) fn query_any_where(
        &self,
        q: SpatialQuery,
        accept: impl Fn(EntityInstanceId) -> bool,
    ) -> bool {
        if !is_valid_query(&q) {
            return false;
        }
        let s = q.dpi_scale.max(0.5);
        let r_px = q.radius_dip * s;
        let r2 = r_px * r_px;
        self.any_candidate(&q, |e| {
            dist_sq(q.origin_px, e.x_px, e.y_px) <= r2 && accept(e.id)
        })
    }

    pub fn query_approaching(&self, q: SpatialQuery) -> bool {
        if !is_valid_query(&q) {
            return false;
        }
        let s = q.dpi_scale.max(0.5);
        let r_px = q.radius_dip * s;
        let r2 = r_px * r_px;
        self.any_candidate(&q, |e| {
            let dx = q.origin_px.x - e.x_px;
            let dy = q.origin_px.y - e.y_px;
            let d2 = dx * dx + dy * dy;
            let dot = dx * e.vx_px_s + dy * e.vy_px_s;
            d2 <= r2 && dot > 1.0
        })
    }

    pub fn query_nearest(&self, q: SpatialQuery) -> Option<SpatialHit> {
        self.query_nearest_where(q, |_| true)
    }

    pub(crate) fn query_nearest_where(
        &self,
        q: SpatialQuery,
        accept: impl Fn(&SpatialCellEntry) -> bool,
    ) -> Option<SpatialHit> {
        if !is_valid_query(&q) {
            return None;
        }
        let s = q.dpi_scale.max(0.5);
        let r_px = q.radius_dip * s;
        let mut best_d2 = r_px * r_px;
        let mut best: Option<SpatialHit> = None;
        self.for_each_candidate(&q, |e| {
            let d2 = dist_sq(q.origin_px, e.x_px, e.y_px);
            if d2 <= best_d2 && accept(e) {
                best_d2 = d2;
                best = Some(SpatialHit {
                    id: e.id,
                    pos_px: LocalPointPx {
                        x: e.x_px,
                        y: e.y_px,
                    },
                    dist_px: d2.sqrt(),
                });
            }
        });
        best
    }

    pub fn collect_within(&self, q: SpatialQuery, out: &mut Vec<SpatialHit>) {
        out.clear();
        self.visit_within(q, |hit| {
            if !out.iter().any(|h| h.id == hit.id) {
                out.push(hit);
            }
        });
    }
}
