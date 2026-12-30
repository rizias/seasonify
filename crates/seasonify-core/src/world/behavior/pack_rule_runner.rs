use super::*;

impl PackRuleRunner {
    pub fn new(rule_count: usize) -> Self {
        Self {
            cooldowns: vec![0.0; rule_count],
            active_event: None,
            legacy_active_rule: None,
            legacy_active_remaining: 0.0,
        }
    }

    pub fn has_active_event(&self) -> bool {
        self.active_event.is_some()
    }

    pub fn tick_cooldowns(&mut self, dt_sec: f32, rule_count: usize) {
        if self.cooldowns.len() < rule_count {
            self.cooldowns.resize(rule_count, 0.0);
        }
        let dt = dt_sec.clamp(0.0, 0.1);
        for cd in &mut self.cooldowns {
            if *cd > 0.0 {
                *cd = (*cd - dt).max(0.0);
            }
        }
        if self.legacy_active_remaining > 0.0 {
            self.legacy_active_remaining = (self.legacy_active_remaining - dt).max(0.0);
            if self.legacy_active_remaining <= 0.0 {
                self.legacy_active_rule = None;
            }
        }
    }

    pub fn step_micro_events(
        &mut self,
        dt_sec: f32,
        rules: &[BehaviorRuleDef],
        trigger_ctx: &MicroEventTriggerCtx<'_>,
        step_ctx: &MicroEventStepCtx<'_>,
    ) -> PackRuleTickOutput {
        if self.cooldowns.len() < rules.len() {
            self.cooldowns.resize(rules.len(), 0.0);
        }
        let mut out = PackRuleTickOutput::default();
        self.try_select_or_preempt(rules, trigger_ctx, &mut out);

        let Some(mut active) = self.active_event.take() else {
            return out;
        };

        if let Some(outcome) = active.step_action(dt_sec, step_ctx) {
            self.cooldowns[active.rule_index] = active.rule.cooldown_sec.max(0.1);
            let effects = match outcome {
                MicroEventOutcome::Succeeded => active.rule.on_complete.clone(),
                MicroEventOutcome::Failed => active.rule.on_fail.clone(),
            };
            out.intent = Some(active.intent);
            out.finished = Some(FiredPackRule {
                rule_index: active.rule_index,
                action: active.rule.action,
                outcome,
                effects,
            });
        } else {
            active.tick_effect_timer += dt_sec.clamp(0.0, 0.1);
            if active.tick_effect_timer >= 0.25 {
                active.tick_effect_timer = 0.0;
                out.tick_effects.extend(active.rule.on_tick.iter().cloned());
            }
            out.intent = Some(active.intent.clone());
            self.active_event = Some(active);
        }
        out
    }

    pub(super) fn try_select_or_preempt(
        &mut self,
        rules: &[BehaviorRuleDef],
        trigger_ctx: &MicroEventTriggerCtx<'_>,
        out: &mut PackRuleTickOutput,
    ) {
        let active_ctx = match &self.active_event {
            Some(ev) => RuleEvalContext {
                active_priority: ev.rule.priority,
                active_interruptible: ev.rule.interruptible,
                is_evading: ev.evading,
            },
            None => RuleEvalContext {
                active_priority: 0,
                active_interruptible: true,
                is_evading: false,
            },
        };

        let mut best: Option<(usize, u8)> = None;
        for (idx, rule) in rules.iter().enumerate() {
            if self.cooldowns[idx] > 0.0 {
                continue;
            }
            let can_take = if self.active_event.is_none() {
                true
            } else {
                BehaviorEvaluator::can_preempt(active_ctx, rule.priority)
            };
            if !can_take {
                continue;
            }
            let candidate = PackRuleMicroEvent::new(idx, rule.clone());
            if candidate.can_trigger(trigger_ctx) && best.is_none_or(|(_, p)| rule.priority > p) {
                best = Some((idx, rule.priority));
            }
        }

        if let Some((win_idx, _)) = best {
            if let Some(aborted) = self.active_event.take() {
                self.cooldowns[aborted.rule_index] = aborted.rule.cooldown_sec.max(0.1);
                out.tick_effects.extend(aborted.rule.on_fail);
            }
            self.active_event = Some(PackRuleMicroEvent::new(win_idx, rules[win_idx].clone()));
        }
    }

    pub fn evaluate_and_resolve<FTrigger, FResolve>(
        &mut self,
        rules: &[BehaviorRuleDef],
        mut trigger_matches: FTrigger,
        mut resolve_action: FResolve,
    ) -> Option<FiredPackRule>
    where
        FTrigger: FnMut(&BehaviorRuleDef) -> bool,
        FResolve: FnMut(&BehaviorAction) -> MicroEventOutcome,
    {
        if self.cooldowns.len() < rules.len() {
            self.cooldowns.resize(rules.len(), 0.0);
        }
        let active_ctx = match self.legacy_active_rule.and_then(|idx| rules.get(idx)) {
            Some(r) => RuleEvalContext {
                active_priority: r.priority,
                active_interruptible: r.interruptible,
                is_evading: false,
            },
            None => RuleEvalContext {
                active_priority: 0,
                active_interruptible: true,
                is_evading: false,
            },
        };

        let mut best: Option<(usize, u8)> = None;
        for (idx, rule) in rules.iter().enumerate() {
            if self.cooldowns[idx] <= 0.0
                && BehaviorEvaluator::can_preempt(active_ctx, rule.priority)
                && trigger_matches(rule)
                && best.is_none_or(|(_, p)| rule.priority > p)
            {
                best = Some((idx, rule.priority));
            }
        }

        let (idx, _) = best?;
        let rule = &rules[idx];
        let outcome = resolve_action(&rule.action);
        self.cooldowns[idx] = rule.cooldown_sec.max(0.1);
        self.legacy_active_rule = Some(idx);
        self.legacy_active_remaining = 0.6;
        let effects = match outcome {
            MicroEventOutcome::Succeeded => rule.on_complete.clone(),
            MicroEventOutcome::Failed => rule.on_fail.clone(),
        };
        Some(FiredPackRule {
            rule_index: idx,
            action: rule.action.clone(),
            outcome,
            effects,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SocketActionPhase {
    Approaching {
        host: EntityInstanceId,
        socket_idx: u8,
        travel_elapsed: f32,
        max_travel_sec: f32,
        undock_mode: UndockMode,
    },
    Performing {
        host: EntityInstanceId,
        socket_idx: u8,
        dwell_remaining: f32,
        undock_mode: UndockMode,
    },
    Undocking {
        mode: UndockMode,
        elapsed: f32,
    },
}

#[derive(Debug, Default, Clone)]
pub struct SocketActionRunner {
    pub phase: Option<SocketActionPhase>,
}

impl SocketActionRunner {
    pub fn start(
        &mut self,
        host: EntityInstanceId,
        socket_idx: u8,
        max_travel_sec: f32,
        undock_mode: UndockMode,
    ) {
        let safe_max = if max_travel_sec.is_finite() {
            max_travel_sec.max(0.25)
        } else {
            4.0
        };
        self.phase = Some(SocketActionPhase::Approaching {
            host,
            socket_idx,
            travel_elapsed: 0.0,
            max_travel_sec: safe_max,
            undock_mode,
        });
    }

    pub fn on_arrived(&mut self, dwell_sec: f32, undock_mode: UndockMode) -> bool {
        if let Some(SocketActionPhase::Approaching {
            host, socket_idx, ..
        }) = self.phase
        {
            let safe_dwell = if dwell_sec.is_finite() {
                dwell_sec.max(0.2)
            } else {
                2.0
            };
            self.phase = Some(SocketActionPhase::Performing {
                host,
                socket_idx,
                dwell_remaining: safe_dwell,
                undock_mode,
            });
            return true;
        }
        false
    }

    pub fn tick(&mut self, dt_sec: f32) -> (bool, bool) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return (false, false);
        }
        let Some(phase) = self.phase else {
            return (false, false);
        };
        match phase {
            SocketActionPhase::Approaching {
                host,
                socket_idx,
                travel_elapsed,
                max_travel_sec,
                undock_mode,
            } => {
                let next = travel_elapsed + dt_sec;
                if next >= max_travel_sec {
                    self.phase = Some(SocketActionPhase::Undocking {
                        mode: undock_mode,
                        elapsed: 0.0,
                    });
                    (true, false)
                } else {
                    self.phase = Some(SocketActionPhase::Approaching {
                        host,
                        socket_idx,
                        travel_elapsed: next,
                        max_travel_sec,
                        undock_mode,
                    });
                    (false, false)
                }
            }
            SocketActionPhase::Performing {
                host,
                socket_idx,
                dwell_remaining,
                undock_mode,
            } => {
                let rem = dwell_remaining - dt_sec;
                if rem <= 0.0 {
                    self.phase = Some(SocketActionPhase::Undocking {
                        mode: undock_mode,
                        elapsed: 0.0,
                    });
                    (true, false)
                } else {
                    self.phase = Some(SocketActionPhase::Performing {
                        host,
                        socket_idx,
                        dwell_remaining: rem,
                        undock_mode,
                    });
                    (false, false)
                }
            }
            SocketActionPhase::Undocking { mode, elapsed } => {
                let next = elapsed + dt_sec;
                if next >= 0.35 {
                    self.phase = None;
                    (false, true)
                } else {
                    self.phase = Some(SocketActionPhase::Undocking {
                        mode,
                        elapsed: next,
                    });
                    (false, false)
                }
            }
        }
    }

    pub fn force_interrupt(&mut self) {
        self.phase = None;
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EvadeInput {
    pub threat_pos: WorldPointPx,
    pub threat_tag: TagId,
}

#[derive(Debug, Clone, Copy)]
pub struct RuleEvalContext {
    pub active_priority: u8,
    pub active_interruptible: bool,
    pub is_evading: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BehaviorDecision {
    KeepCurrent,
    SystemInterrupt,
    StartEvade { flee_dir_x: f32, flee_dir_y: f32 },
    EndEvade,
    StartRule { rule_index: usize, priority: u8 },
}

pub struct BehaviorEvaluator;
