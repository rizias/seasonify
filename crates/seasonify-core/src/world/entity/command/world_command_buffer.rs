use super::*;

impl WorldCommandBuffer {
    pub fn with_arena_capacity(arena_capacity: usize) -> Self {
        let max_commands = arena_capacity.saturating_mul(COMMANDS_PER_ENTITY_SLOT);
        Self {
            budgets: vec![MonitorBudget::default()],
            active: Vec::with_capacity(max_commands),
            deferred: Vec::with_capacity(max_commands.saturating_mul(2)),
            cleanup: Vec::with_capacity(arena_capacity.saturating_mul(3)),
            hits: Vec::with_capacity(arena_capacity),
            max_commands,
            next_seq: 0,
            emitting_rule: None,
            dropped_this_tick: 0,
        }
    }

    pub(crate) fn reserve_monitors(&mut self, count: usize) {
        if count <= self.budgets.capacity() {
            return;
        }
        self.budgets.reserve_exact(count - self.budgets.len());
        let total = self.max_commands.saturating_mul(count);
        self.active
            .reserve_exact(total.saturating_sub(self.active.len()));
        self.deferred
            .reserve_exact(total.saturating_mul(2).saturating_sub(self.deferred.len()));
        self.cleanup.reserve_exact(
            (total / COMMANDS_PER_ENTITY_SLOT * 3).saturating_sub(self.cleanup.len()),
        );
    }

    pub(super) fn budget_for(&mut self, monitor: Option<MonitorInstanceId>) -> usize {
        if let Some(idx) = self.budgets.iter().position(|b| b.monitor == monitor) {
            return idx;
        }
        if let Some(idx) = self
            .budgets
            .iter()
            .position(|b| b.active == 0 && b.deferred == 0 && b.cleanup == 0)
        {
            self.budgets[idx].monitor = monitor;
            return idx;
        }
        let idx = self.budgets.len();
        self.reserve_monitors(idx + 1);
        self.budgets.push(MonitorBudget {
            monitor,
            ..Default::default()
        });
        idx
    }

    pub fn resize_for_arena_capacity(&mut self, arena_capacity: usize) {
        self.resize_remapped(arena_capacity, Some);
    }

    pub(crate) fn resize_remapped(
        &mut self,
        arena_capacity: usize,
        remap: impl Fn(EntityInstanceId) -> Option<EntityInstanceId>,
    ) {
        let mut resized = Self::with_arena_capacity(arena_capacity);
        resized.reserve_monitors(self.budgets.capacity());
        resized.budgets.clear();
        resized
            .budgets
            .extend(self.budgets.iter().map(|b| MonitorBudget {
                monitor: b.monitor,
                ..Default::default()
            }));
        for (active, batch) in [
            (true, &mut self.active),
            (false, &mut self.cleanup),
            (false, &mut self.deferred),
        ] {
            for mut item in batch.drain(..) {
                let Some(cmd) = item.cmd.remapped(&remap) else {
                    continue;
                };
                item.cmd = cmd;
                item.source_slot = cmd.source().map_or(item.source_slot, |id| id.slot);
                let budget = &mut resized.budgets[item.budget];
                if active && budget.active < resized.max_commands {
                    budget.active += 1;
                    resized.active.push(item);
                } else if cmd.is_cleanup() {
                    budget.cleanup += 1;
                    resized.cleanup.push(item);
                } else {
                    budget.deferred += 1;
                    resized.deferred.push(item);
                }
            }
        }
        resized.promote(true);
        resized.dropped_this_tick = self.dropped_this_tick;
        resized.emitting_rule = self.emitting_rule;
        *self = resized;
        self.renumber_active_sequences();
    }

    pub const fn max_commands(&self) -> usize {
        self.max_commands
    }

    pub fn capacity(&self) -> usize {
        self.active.capacity()
    }

    pub fn len(&self) -> usize {
        self.active.len()
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    pub(crate) fn has_active_room(&mut self, monitor: MonitorInstanceId) -> bool {
        let idx = self.budget_for(Some(monitor));
        self.budgets[idx].active < self.max_commands
    }

    pub(crate) fn can_queue_cleanup(&mut self, monitor: MonitorInstanceId) -> bool {
        let idx = self.budget_for(Some(monitor));
        self.budgets[idx].active < self.max_commands || self.has_cleanup_room(idx)
    }

    pub(super) fn has_cleanup_room(&self, idx: usize) -> bool {
        self.budgets[idx].cleanup < (self.max_commands / COMMANDS_PER_ENTITY_SLOT).saturating_mul(3)
    }

    pub const fn deferred_count(&self) -> u32 {
        self.pending_deferred_len() as u32
    }

    pub const fn pending_deferred_len(&self) -> usize {
        self.deferred.len() + self.cleanup.len()
    }

    pub const fn dropped_overflow_count(&self) -> u32 {
        self.dropped_this_tick
    }

    pub fn begin_tick(&mut self) {
        self.promote(true);
        self.promote(false);
        self.dropped_this_tick = 0;
        self.renumber_active_sequences();
    }

    pub fn push(&mut self, source_slot: u32, cmd: WorldCommand) -> bool {
        let monitor = match cmd {
            WorldCommand::SpawnChild { monitor, .. }
            | WorldCommand::LaunchProjectile { monitor, .. }
            | WorldCommand::EmitParticles { monitor, .. }
            | WorldCommand::VisualWave { monitor, .. }
            | WorldCommand::CutDecor { monitor, .. } => Some(monitor),
            WorldCommand::ModifyCover { surface, .. } => surface.monitor(),
            _ => None,
        };
        let budget = self.budget_for(monitor);
        self.enqueue(budget, source_slot, cmd)
    }

    pub fn push_for(&mut self, monitor: MonitorInstanceId, cmd: WorldCommand) -> bool {
        let budget = self.budget_for(Some(monitor));
        self.enqueue(budget, cmd.source().map_or(u32::MAX, |id| id.slot), cmd)
    }

    pub(super) fn enqueue(&mut self, budget: usize, source_slot: u32, cmd: WorldCommand) -> bool {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        let entry = QueuedWorldCommand {
            budget,
            rule: self.emitting_rule,
            source_slot,
            seq,
            cmd,
        };

        if self.budgets[budget].active < self.max_commands {
            self.budgets[budget].active += 1;
            self.active.push(entry);
            return true;
        }

        self.defer(entry);
        false
    }

    pub(crate) fn defer(&mut self, entry: QueuedWorldCommand) {
        if entry.cmd.is_cleanup() && self.has_cleanup_room(entry.budget) {
            self.budgets[entry.budget].cleanup += 1;
            self.cleanup.push(entry);
        } else if self.budgets[entry.budget].deferred < self.max_commands.saturating_mul(2) {
            self.budgets[entry.budget].deferred += 1;
            self.deferred.push(entry);
        } else {
            self.dropped_this_tick = self.dropped_this_tick.saturating_add(1);
        }
    }

    pub(crate) fn sort_active(&mut self) {
        self.active.sort_unstable_by_key(|c| (c.source_slot, c.seq));
    }

    pub(crate) fn queued(&self, index: usize) -> Option<QueuedWorldCommand> {
        self.active.get(index).copied()
    }

    pub(crate) fn finish_batch(&mut self) {
        self.active.clear();
        self.reset_active_counts();
        self.promote(true);
    }

    pub(super) fn reset_active_counts(&mut self) {
        for budget in &mut self.budgets {
            budget.active = 0;
        }
    }

    pub(super) fn promote(&mut self, cleanup: bool) {
        let pending = if cleanup {
            &mut self.cleanup
        } else {
            &mut self.deferred
        };
        pending.retain(|entry| {
            let budget = &mut self.budgets[entry.budget];
            if budget.active >= self.max_commands {
                return true;
            }
            budget.active += 1;
            if cleanup {
                budget.cleanup -= 1;
            } else {
                budget.deferred -= 1;
            }
            self.active.push(*entry);
            false
        });
    }

    pub fn drain_sorted(&mut self) -> std::vec::Drain<'_, QueuedWorldCommand> {
        self.sort_active();
        self.reset_active_counts();
        self.active.drain(..)
    }

    pub fn clear(&mut self) {
        self.active.clear();
        self.deferred.clear();
        self.cleanup.clear();
        self.budgets.fill(MonitorBudget::default());
        self.next_seq = 0;
        self.emitting_rule = None;
        self.dropped_this_tick = 0;
    }

    pub(super) fn renumber_active_sequences(&mut self) {
        for (idx, item) in self.active.iter_mut().enumerate() {
            item.seq = idx as u32;
        }
        self.next_seq = self.active.len() as u32;
    }
}
