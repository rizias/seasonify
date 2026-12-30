use super::*;
use seasonify_core::world::{EntityFlags, EntityInstance};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

struct Squadron {
    wing: EntityDefId,
    pilot: EntityDefId,
    carried: TagId,
    count: usize,
    previous: BTreeMap<EntityInstanceId, Option<EntityInstanceId>>,
    survivors: BTreeSet<EntityInstanceId>,
    pending: VecDeque<u64>,
    short_since: Option<u64>,
    deaths: usize,
    extracted: bool,
}

impl Squadron {
    fn new(world: &SimulationWorld, team: &str) -> Self {
        let registry = world.content_registry();
        let wing = registry
            .def_id_for(&format!("arena.{team}-glider"))
            .unwrap_or_else(|| panic!("team glider"));
        let pilot = registry
            .def_id_for(&format!("arena.{team}-mechanoid"))
            .unwrap_or_else(|| panic!("team pilot"));
        Self {
            wing,
            pilot,
            carried: registry
                .tags()
                .lookup("carried")
                .unwrap_or_else(|| panic!("runtime tag")),
            count: usize::from(
                registry
                    .entity_by_id(wing)
                    .unwrap_or_else(|| panic!("wing"))
                    .spawn
                    .count,
            ),
            previous: BTreeMap::new(),
            survivors: BTreeSet::new(),
            pending: VecDeque::new(),
            short_since: None,
            deaths: 0,
            extracted: false,
        }
    }

    fn record_departures(&mut self, p: &FrameProbe) {
        let arena = p.world.world_arena().entities();
        for (id, exit) in std::mem::take(&mut self.previous) {
            if arena.get(id).is_some() {
                continue;
            }
            if let Some(guest) = exit {
                assert!(
                    arena.get(guest).is_none(),
                    "passenger stranded after extraction"
                );
                self.extracted = true;
            } else {
                self.pending.push_back(p.tick);
                self.deaths += 1;
            }
        }
    }

    fn observe(&mut self, p: &FrameProbe) {
        self.record_departures(p);
        let arena = p.world.world_arena().entities();
        let mut live = 0;
        for (id, e) in arena.iter() {
            if e.def == self.pilot && self.survivors.insert(id) {
                let death = self
                    .pending
                    .pop_front()
                    .unwrap_or_else(|| panic!("ejection without a death"));
                assert!(p.tick - death <= 10);
            }
            if e.def == self.wing {
                self.previous.insert(id, self.outgoing(arena, e));
                if e.life.hp > 0.0 && !e.is_respawning() && !e.flags.contains(EntityFlags::EXITING)
                {
                    live += 1;
                }
            }
        }
        assert!(
            self.pending.front().is_none_or(|t| p.tick - t < 10),
            "missing pilot"
        );
        if live == self.count {
            self.short_since = None;
        } else {
            let start = *self.short_since.get_or_insert(p.tick);
            assert!(
                p.tick - start < 1200,
                "team failed to replenish, {live}/{}",
                self.count
            );
        }
    }

    fn outgoing(
        &self,
        arena: &GenArena<EntityInstance>,
        host: &EntityInstance,
    ) -> Option<EntityInstanceId> {
        let id = host.carry?;
        let passenger = arena.get(id).unwrap_or_else(|| panic!("live passenger"));
        assert_eq!(passenger.def, self.pilot);
        assert!(passenger.tags.contains_tag(self.carried));
        (host.flags.contains(EntityFlags::EXITING)
            && !(0.0..=800.0).contains(&host.kin.pos[0])
            && !(0.0..=800.0).contains(&passenger.kin.pos[0]))
        .then_some(id)
    }
}

#[test]
fn scenario_s4_glider_arena() {
    for seed in SEEDS {
        let mut p = FrameProbe::example(seed, "glider-arena");
        p.prefs.max_entities = 64;
        p.world.set_max_entities(64);
        let mut teams = ["red", "blue"].map(|team| Squadron::new(&p.world, team));
        let mut spark = false;
        let mut explosion = false;
        for _ in 0..3600 {
            p.advance(1);
            for particle in &p.frames[0].particles {
                spark |= particle.appearance.id == "arena.spark";
                explosion |= particle.appearance.id == "arena.explosion";
            }
            assert_eq!(p.world.world_arena().entity_capacity(), 64);
            assert!(p.world.world_arena().entities().len() <= 64);
            for team in &mut teams {
                team.observe(&p);
            }
        }
        assert!(
            spark && explosion,
            "seed {seed}: missing impact or death particles"
        );
        assert!(teams.iter().all(|t| t.deaths > 0), "seed {seed}: no death");
        assert!(
            teams.iter().any(|t| t.extracted),
            "seed {seed}: no extraction"
        );
        for _ in 0..1200 {
            if teams
                .iter()
                .all(|t| t.short_since.is_none() && t.pending.is_empty())
            {
                break;
            }
            p.advance(1);
            for team in &mut teams {
                team.observe(&p);
            }
        }
        assert!(
            teams
                .iter()
                .all(|t| t.short_since.is_none() && t.pending.is_empty())
        );
    }
}
