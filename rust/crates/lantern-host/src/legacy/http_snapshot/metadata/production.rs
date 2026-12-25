//! Frozen processor fields derive from R15 jobs/queues and independent recipe
//! evidence. GET never starts, advances, cleans up or resumes a processor.
use super::*;
use crate::{
    building::{Builder, Claim, Role},
    persistence::TownState,
    progression::Workplace,
};
use lantern_core::{ids::ActorId, model::Town};
use std::collections::{BTreeMap, BTreeSet};

fn progress(
    node: &Node,
    town: &Town,
    id: &lantern_core::ids::BuildingId,
    workplace: &Workplace,
    output: &str,
    elapsed: f64,
) -> Result<(), BoundaryError> {
    fields(node, &["task", "elapsed"])?;
    let building = town
        .building(id)
        .map_err(|_| invalid("processor building coverage"))?;
    let task = node.required("task", PATH)?.array(PATH)?;
    if task.len() != 5
        || task[0].string(PATH)?
            != workplace
                .job()
                .map_err(|_| invalid("processor job coverage"))?
        || task[1].string(PATH)? != workplace.kind
        || task[2].number(PATH)? != f64::from(building.location.x)
        || task[3].number(PATH)? != f64::from(building.location.y)
        || task[4].string(PATH)? != output
        || node.required("elapsed", PATH)?.nonnegative_number(PATH)? != elapsed
    {
        return Err(invalid("native/public processor progress coverage"));
    }
    Ok(())
}
pub(super) fn check(
    town: &Node,
    native: &Town,
    rules: &crate::building::Rules,
    state: &TownState,
    builders: &BTreeMap<ActorId, Builder>,
) -> Result<(), BoundaryError> {
    if state.processors.has_workshop_history() {
        return Err(invalid("workshop queue identity coverage"));
    }
    let configs = state.processor_configurations.workplaces();
    let buildings = town.required("buildings", PATH)?.array(PATH)?;
    let workers = town.required("villagers", PATH)?.array(PATH)?;
    // Historical 1h fixtures establish only generic animation, never production.
    // Such evidence remains admitted only with no R15 owner or production fields.
    let public_work = workers
        .iter()
        .any(|w| w.optional("production_work", PATH).ok().flatten().is_some());
    let public_config = buildings.iter().any(|b| {
        ["recipe", "grain_work_queue"]
            .iter()
            .any(|k| b.optional(k, PATH).ok().flatten().is_some())
    });
    if configs.is_empty() && state.processors.is_empty() && !public_work && !public_config {
        return Ok(());
    }
    let residents = state
        .population
        .as_ref()
        .ok_or_else(|| invalid("processor roster coverage"))?
        .residents();
    let mut actors = native
        .actors()
        .iter()
        .map(|a| a.state().clone())
        .collect::<Vec<_>>();
    let mut upgrading = BTreeSet::new();
    for actor in &mut actors {
        let Some(id) = state
            .processors
            .workplace_for(native, &actor.id)
            .map_err(|_| invalid("processor job owner coverage"))?
        else {
            continue;
        };
        let builder = builders.get(&actor.id);
        let suspended = builder.and_then(|b| b.suspended.as_ref());
        let Some(suspended) = suspended else {
            if native
                .building(&id)
                .map_err(|_| invalid("processor building coverage"))?
                .construction
                != ConstructionState::Complete
            {
                return Err(invalid("missing suspended processor coverage"));
            }
            continue;
        };
        let builder = builder.unwrap();
        if builder.role != Role::Busy
            || builder.helper.as_ref() != Some(&id)
            || builder.claim.as_ref() != Some(&Claim::Building(id.clone()))
            || !matches!(&actor.task, Task::Construction { site, .. } if site == &id)
            || rules.sites.get(&id).is_none_or(|s| s.upgrade.is_none())
            || native
                .building(&id)
                .map_err(|_| invalid("processor building coverage"))?
                .construction
                == ConstructionState::Complete
        {
            return Err(invalid("suspended processor helper coverage"));
        }
        upgrading.insert(id);
        // A detached validation view of R12's saved intent. Neither current
        // pose nor source construction/ledger state is changed or installed.
        actor.task = suspended.task.clone();
        actor.travel = suspended.travel.clone();
    }
    let retained = Town::restore(native.owner().clone(), native.buildings().to_vec(), actors)
        .map_err(|_| invalid("retained processor task coverage"))?;
    state
        .processors
        .validate_observation_upgrades(&retained, &state.ledger, residents, configs, &upgrading)
        .map_err(|_| invalid("processor observation coverage"))?;
    for (record, building) in buildings.iter().zip(native.buildings()) {
        let recipe = record.optional("recipe", PATH)?;
        let queue = record.optional("grain_work_queue", PATH)?;
        let config = configs.get(&building.id);
        if let Some(config) = config {
            // Opaque legacy workshop IDs are intentionally a separate milestone.
            if config.kind == "workshop" {
                return Err(invalid("workshop queue identity coverage"));
            }
            let mut public = Workplace::new(&config.kind);
            public.recipe = recipe
                .filter(|n| !n.is_null())
                .map(|n| n.string(PATH))
                .transpose()?;
            let selected = public
                .selected_recipe()
                .map_err(|_| invalid("public processor recipe coverage"))?;
            if public
                .recipe
                .as_ref()
                .is_some_and(|r| r != selected.output.as_str())
                || selected.output
                    != config
                        .selected_recipe()
                        .map_err(|_| invalid("native processor recipe coverage"))?
                        .output
            {
                return Err(invalid("native/public processor recipe coverage"));
            }
            let expected = state.processors.grain_work(&building.id);
            let queue = queue.map(|n| n.array(PATH)).transpose()?.unwrap_or(&[]);
            if expected.len() != queue.len() {
                return Err(invalid("grain queue membership coverage"));
            }
            for (record, (output, elapsed)) in queue.iter().zip(expected) {
                progress(record, native, &building.id, config, output, elapsed.get())?;
            }
        } else if recipe.is_some() || queue.is_some() {
            return Err(invalid("missing processor configuration coverage"));
        }
    }
    for (record, actor) in workers.iter().zip(native.actors()) {
        let id = &actor.state().id;
        match (
            record.optional("production_work", PATH)?,
            state.processors.production_work(id),
        ) {
            (None, None) => (),
            (Some(record), Some((output, elapsed))) => {
                let place = state
                    .processors
                    .workplace_for(native, id)
                    .map_err(|_| invalid("processor workplace coverage"))?
                    .ok_or_else(|| invalid("missing processor workplace coverage"))?;
                let config = configs
                    .get(&place)
                    .ok_or_else(|| invalid("missing production configuration coverage"))?;
                progress(record, native, &place, config, output, elapsed.get())?;
            }
            _ => return Err(invalid("processor progress membership coverage")),
        }
    }
    Ok(())
}
