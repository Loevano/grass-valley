//! Synthetic independent native API execution; never used by the host/importer.
use super::*;
use lantern_core::{
    model::{Destination, NavigationRevision, RouteOutcome},
    units::Seconds,
};
use lantern_host::{
    processing::{Configurations, IronDeposits, IronVein, Outcome},
    progression::Workplace,
};

pub(super) fn capture(
    towns: &[Town],
    states: &mut [TownState],
    world: &serde_json::Value,
    rules: &BTreeMap<TownId, Rules>,
    builders: &BTreeMap<lantern_core::ids::ActorId, Builder>,
    flags: &NativeProcessing,
) {
    for (town, state) in towns.iter().zip(states) {
        let source = &world["towns"][town.owner().town.as_str()];
        let mut configs = BTreeMap::new();
        for (b, record) in town
            .buildings()
            .iter()
            .zip(source["buildings"].as_array().unwrap())
        {
            if !matches!(
                record["kind"].as_str().unwrap(),
                "sawpit"
                    | "mill"
                    | "bakery"
                    | "smokehouse"
                    | "butcher"
                    | "fish_pond"
                    | "tannery"
                    | "mine"
                    | "smelter"
                    | "saddler"
                    | "steelworks"
                    | "tradehouse"
            ) {
                continue;
            }
            let mut config = Workplace::new(record["kind"].as_str().unwrap());
            config.recipe = record["recipe"].as_str().map(str::to_owned);
            config.equipment = rules[&town.owner().town].sites[&b.id].equipment.clone();
            configs.insert(b.id.clone(), config);
        }
        if !flags.missing_config {
            state.processor_configurations =
                Configurations::capture(town, &state.ledger, configs.clone()).unwrap();
        }
        for (index, resident) in state
            .population
            .as_ref()
            .unwrap()
            .residents()
            .iter()
            .enumerate()
        {
            let record = &source["villagers"][index];
            let Some(id) = resident
                .assignment
                .as_ref()
                .filter(|id| configs.contains_key(*id))
            else {
                continue;
            };
            let task = builders
                .get(&resident.actor)
                .and_then(|b| b.suspended.as_ref())
                .map_or(&town.actor(&resident.actor).unwrap().state().task, |s| {
                    &s.task
                });
            if !matches!(task, Task::Work { .. }) || flags.missing_job {
                continue;
            }
            let mut buildings = town.buildings().to_vec();
            buildings
                .iter_mut()
                .find(|b| &b.id == id)
                .unwrap()
                .construction = ConstructionState::Complete;
            let mut actors = town
                .actors()
                .iter()
                .map(|a| a.state().clone())
                .collect::<Vec<_>>();
            actors[index].task = Task::Idle;
            actors[index].travel = lantern_core::model::TravelIntent::None;
            let mut detached = Town::restore(town.owner().clone(), buildings, actors).unwrap();
            let mut stores = state.ledger.stores().to_vec();
            stores
                .iter_mut()
                .find(|s| &s.id == id)
                .unwrap()
                .policy
                .construction = false;
            let mut goods = Ledger::new(town.owner().clone(), q(0.), stores, vec![]).unwrap();
            state
                .processors
                .start(
                    &mut detached,
                    &mut goods,
                    &resident.actor,
                    id,
                    &resident.worker,
                    &configs[id],
                    NavigationRevision(1),
                )
                .unwrap();
            if let Some(progress) = record.get("production_work") {
                // Produce native fractional work through R15 rather than copying
                // the public progress dictionary into a purported native owner.
                let request = detached
                    .request_route(
                        &resident.actor,
                        Destination::Building(id.clone()),
                        NavigationRevision(1),
                    )
                    .unwrap();
                detached
                    .accept_route(
                        &resident.actor,
                        &request,
                        NavigationRevision(1),
                        RouteOutcome::Arrived,
                    )
                    .unwrap();
                let mut ore = IronDeposits::new(vec![IronVein {
                    tile: town.building(id).unwrap().location,
                    supply: q(60.),
                }])
                .unwrap();
                let mut person = resident.worker.clone();
                let outcome = state
                    .processors
                    .advance(
                        &mut detached,
                        &mut goods,
                        &mut ore,
                        &resident.actor,
                        &mut person,
                        &configs[id],
                        Seconds::new(progress["elapsed"].as_f64().unwrap()).unwrap(),
                        NavigationRevision(1),
                        |_, _, s| Some(s),
                    )
                    .unwrap();
                assert!(
                    matches!(outcome, Outcome::Working { .. }),
                    "synthetic progress must remain a partial batch: {outcome:?}"
                );
            }
        }
        for (building, record) in town
            .buildings()
            .iter()
            .zip(source["buildings"].as_array().unwrap())
        {
            if let Some(queue) = record["grain_work_queue"].as_array() {
                for p in queue {
                    state
                        .processors
                        .queue_grain_work(
                            town,
                            &state.ledger,
                            &building.id,
                            Seconds::new(p["elapsed"].as_f64().unwrap()).unwrap(),
                        )
                        .unwrap();
                }
            }
        }
        if flags.stale_job
            && town.actors().iter().any(|a| {
                state
                    .processors
                    .workplace_for(town, &a.state().id)
                    .unwrap()
                    .is_some()
            })
        {
            let mut saved: serde_json::Value =
                serde_json::from_str(&state.processors.encode(town).unwrap()).unwrap();
            saved["jobs"][0][1]["x"] =
                serde_json::json!(saved["jobs"][0][1]["x"].as_i64().unwrap() + 1);
            state.processors = lantern_host::processing::Processors::decode(
                &saved.to_string(),
                town,
                &state.ledger,
            )
            .unwrap();
        }
    }
}
