use super::*;

impl FlatSpatialGrid {
    pub(crate) fn visit_within(&self, q: SpatialQuery, mut visit: impl FnMut(SpatialHit)) {
        if !is_valid_query(&q) {
            return;
        }
        let s = q.dpi_scale.max(0.5);
        let r_px = q.radius_dip * s;
        let r2 = r_px * r_px;
        self.for_each_candidate(&q, |e| {
            let d2 = dist_sq(q.origin_px, e.x_px, e.y_px);
            if d2 <= r2 {
                visit(SpatialHit {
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

    pub(super) fn for_each_candidate<F>(&self, q: &SpatialQuery, mut visit: F)
    where
        F: FnMut(&SpatialCellEntry),
    {
        let occupied = self.tagged_buckets.get(q.tag_mask_or_id as usize);
        if occupied.is_some_and(|mask| mask.iter().all(|&bits| bits == 0)) {
            return;
        }
        let s = q.dpi_scale.max(0.5);
        let cell_px = SPATIAL_CELL_DIP * s;
        let r_px = q.radius_dip * s;
        let min_cx = ((q.origin_px.x - r_px) / cell_px).floor() as i32;
        let max_cx = ((q.origin_px.x + r_px) / cell_px).floor() as i32;
        let min_cy = ((q.origin_px.y - r_px) / cell_px).floor() as i32;
        let max_cy = ((q.origin_px.y + r_px) / cell_px).floor() as i32;
        let span_x = (i64::from(max_cx) - i64::from(min_cx) + 1).max(1);
        let span_y = (i64::from(max_cy) - i64::from(min_cy) + 1).max(1);

        if span_x.saturating_mul(span_y) >= SPATIAL_BUCKET_COUNT as i64 {
            if let Some(mask) = occupied {
                for (i, &word) in mask.iter().enumerate() {
                    let mut bits = word;
                    while bits != 0 {
                        let idx = i * 64 + bits.trailing_zeros() as usize;
                        visit_matching_in_bucket(self.bucket(idx), q, &mut visit);
                        bits &= bits - 1;
                    }
                }
            } else {
                for index in 0..SPATIAL_BUCKET_COUNT {
                    visit_matching_in_bucket(self.bucket(index), q, &mut visit);
                }
            }
            return;
        }

        let mut seen = [0_u64; SPATIAL_BUCKET_COUNT / 64];
        for cy in min_cy..=max_cy {
            for cx in min_cx..=max_cx {
                let bidx = hash_cell(q.monitor, cx, cy);
                let bit = 1 << (bidx % 64);
                if seen[bidx / 64] & bit != 0 {
                    continue;
                }
                seen[bidx / 64] |= bit;
                if occupied.is_none_or(|m| m[bidx / 64] & (1 << (bidx % 64)) != 0) {
                    visit_matching_in_bucket(self.bucket(bidx), q, &mut visit);
                }
            }
        }
    }

    pub(crate) fn tags_of(&self, id: EntityInstanceId) -> Option<TagMask> {
        self.entries
            .iter()
            .find(|(e, _)| e.id == id)
            .map(|(e, _)| e.tags)
    }

    pub(crate) fn for_each_mask_candidate<F>(&self, q: &SpatialMaskQuery, mut visit: F)
    where
        F: FnMut(&SpatialCellEntry),
    {
        if !q.origin_px.x.is_finite() || !q.origin_px.y.is_finite() {
            return;
        }
        let s = q.dpi_scale.max(0.5);
        let cell_px = SPATIAL_CELL_DIP * s;
        let r_px = q.radius_dip * s;
        let min_cx = ((q.origin_px.x - r_px) / cell_px).floor() as i32;
        let max_cx = ((q.origin_px.x + r_px) / cell_px).floor() as i32;
        let min_cy = ((q.origin_px.y - r_px) / cell_px).floor() as i32;
        let max_cy = ((q.origin_px.y + r_px) / cell_px).floor() as i32;
        let span_x = (i64::from(max_cx) - i64::from(min_cx) + 1).max(1);
        let span_y = (i64::from(max_cy) - i64::from(min_cy) + 1).max(1);

        if span_x.saturating_mul(span_y) >= SPATIAL_BUCKET_COUNT as i64 {
            for index in 0..SPATIAL_BUCKET_COUNT {
                visit_mask_in_bucket(self.bucket(index), q, &mut visit);
            }
            return;
        }
        let mut seen = [0_u64; SPATIAL_BUCKET_COUNT / 64];
        for cy in min_cy..=max_cy {
            for cx in min_cx..=max_cx {
                let bidx = hash_cell(q.monitor, cx, cy);
                let bit = 1 << (bidx % 64);
                if seen[bidx / 64] & bit != 0 {
                    continue;
                }
                seen[bidx / 64] |= bit;
                visit_mask_in_bucket(self.bucket(bidx), q, &mut visit);
            }
        }
    }
}

fn visit_matching_in_bucket<'a, F>(
    bucket: impl Iterator<Item = &'a SpatialCellEntry>,
    q: &SpatialQuery,
    visit: &mut F,
) where
    F: FnMut(&SpatialCellEntry),
{
    let tag_bit = q.tag_mask_or_id as usize;
    for entry in bucket {
        let tag_hit = entry.tag_mask_or_id == q.tag_mask_or_id
            || (tag_bit < 256 && entry.tags.contains(tag_bit));
        if entry.monitor == q.monitor && tag_hit && q.exclude != Some(entry.id) {
            visit(entry);
        }
    }
}

fn visit_mask_in_bucket<'a, F>(
    bucket: impl Iterator<Item = &'a SpatialCellEntry>,
    q: &SpatialMaskQuery,
    visit: &mut F,
) where
    F: FnMut(&SpatialCellEntry),
{
    for entry in bucket {
        if entry.monitor == q.monitor
            && (q.mask.is_empty() || entry.tags.intersects(&q.mask))
            && q.exclude != Some(entry.id)
        {
            visit(entry);
        }
    }
}

pub(super) fn is_valid_query(q: &SpatialQuery) -> bool {
    q.radius_dip.is_finite()
        && q.radius_dip > 0.0
        && q.origin_px.x.is_finite()
        && q.origin_px.y.is_finite()
}

pub(super) fn dist_sq(origin: LocalPointPx, x: f32, y: f32) -> f32 {
    let dx = origin.x - x;
    let dy = origin.y - y;
    dx * dx + dy * dy
}

pub(super) const fn hash_cell(monitor: MonitorInstanceId, cx: i32, cy: i32) -> usize {
    let h = (monitor.0 as u64)
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add((cx as u32 as u64).wrapping_mul(0x85EB_CA6B))
        .wrapping_add((cy as u32 as u64).wrapping_mul(0xC2B2_AE35));
    ((h ^ (h >> 16)) as usize) & SPATIAL_BUCKET_MASK
}
