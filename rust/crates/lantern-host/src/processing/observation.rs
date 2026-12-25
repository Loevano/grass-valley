//! Strict frozen observation boundary. Restart deliberately retains stale jobs
//! for later cancellation; observing them must never perform that cleanup.
use super::*;

impl Processors {
    /// Validate production against independently admitted roster/configuration.
    /// Configurations must describe every processor Work task and every retained
    /// job/queue. This does not establish legacy wire-field presence or authorize
    /// HTTP admission. The read adapter separately checks R12 suspended intent;
    /// direct callers must supply current, completed workplaces.
    pub fn validate_observation(
        &self,
        town: &Town,
        ledger: &Ledger,
        residents: &[crate::population::Resident],
        workplaces: &BTreeMap<BuildingId, Workplace>,
    ) -> Result<(), Error> {
        self.validate_observation_upgrades(town, ledger, residents, workplaces, &BTreeSet::new())
    }

    // Only the frozen adapter may supply upgrades after checking R12's retained
    // helper/claim/task. The ordinary validator continues to require completion.
    pub(crate) fn validate_observation_upgrades(
        &self,
        town: &Town,
        ledger: &Ledger,
        residents: &[crate::population::Resident],
        workplaces: &BTreeMap<BuildingId, Workplace>,
        upgrading: &BTreeSet<BuildingId>,
    ) -> Result<(), Error> {
        self.check_owner(town)?;
        if ledger.owner() != town.owner() {
            return Err(Error::Invalid);
        }
        let mut roster = BTreeMap::new();
        for resident in residents {
            town.actor(&resident.actor)?;
            if roster.insert(&resident.actor, resident).is_some() {
                return Err(Error::Invalid);
            }
        }
        for (id, base) in workplaces {
            let building = town.building(id)?;
            let store = ledger.store(id)?;
            if !kind_supported(&base.kind)
                || store.policy.kind != base.kind
                || store.policy.equipment != base.equipment
                || (store.policy.construction || building.construction != ConstructionState::Complete)
                    && !upgrading.contains(id)
                // The queue is the only owner of a workshop request.
                || base.request.is_some()
            {
                return Err(Error::Invalid);
            }
            let recipe = recipe_supported(base)?;
            if base
                .recipe
                .as_ref()
                .is_some_and(|r| r != recipe.output.as_str())
            {
                return Err(Error::Invalid);
            }
        }
        for id in self.grain.keys().chain(self.workshops.queues.keys()) {
            if !workplaces.contains_key(id) {
                return Err(Error::Invalid);
            }
        }
        for actor in town.actors() {
            if let Task::Work { workplace, .. } = &actor.state().task
                && ledger
                    .store(workplace)
                    .is_ok_and(|s| kind_supported(&s.policy.kind))
                && !self.jobs.contains_key(&actor.state().id)
            {
                return Err(Error::Invalid);
            }
        }
        for (actor, job) in &self.jobs {
            let id = job.id(town)?;
            let base = workplaces.get(&id).ok_or(Error::Invalid)?;
            let workplace = self.workplace(&id, base)?;
            let resident = roster.get(actor).ok_or(Error::Invalid)?;
            let state = town.actor(actor)?.state();
            let available = job.available(town, ledger)
                || (upgrading.contains(&id)
                    && town.building(&id)?.location == Tile { x: job.x, y: job.y }
                    && ledger.store(&id)?.policy.kind == job.kind);
            if !available
                || !job.matches(town, actor)
                || resident.assignment.as_ref() != Some(&id)
                || resident.worker.job() != workplace.job()?
                || job.kind != workplace.kind
                || ledger.held().contains_key(actor)
                || !state.cargo.goods().is_empty()
                || !valid_partial(&job.kind, &job.output, job.elapsed)
                || (!job.active && job.elapsed != 0.)
            {
                return Err(Error::Invalid);
            }
            // A completed final workshop order may retain its old output while
            // unloading. With no head, only an inactive zero clock is observable.
            if workplace.kind == "workshop" && workplace.request.is_none() {
                if job.active || job.elapsed != 0. {
                    return Err(Error::Invalid);
                }
            } else if job.output != recipe_supported(&workplace)?.output.as_str() {
                return Err(Error::Invalid);
            }
            let Task::Work { phase, elapsed, .. } = state.task else {
                return Err(Error::Invalid);
            };
            let valid_clock = match phase {
                WorkPhase::Outbound | WorkPhase::Working => elapsed.get() == 0.,
                WorkPhase::Depositing => elapsed.get() <= 0.65,
                _ => false,
            };
            if !valid_clock {
                return Err(Error::Invalid);
            }
            for store in ledger.stores() {
                if store
                    .pending
                    .contains_key(&PendingOwner::Worker(actor.clone()))
                    && store.id != id
                {
                    return Err(Error::Invalid);
                }
            }
        }
        Ok(())
    }
}

impl Processors {
    pub(crate) fn has_workshop_history(&self) -> bool {
        !self.workshops.is_empty()
    }
    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty() && self.grain.is_empty() && self.workshops.is_empty()
    }
    /// Productive batch progress is separate from the R11 animation phase clock.
    pub fn production_work(&self, actor: &ActorId) -> Option<(&str, Seconds)> {
        self.jobs
            .get(actor)
            .filter(|j| j.active)
            .map(|j| (j.output.as_str(), sec(j.elapsed)))
    }
    pub fn workplace_for(&self, town: &Town, actor: &ActorId) -> Result<Option<BuildingId>, Error> {
        self.jobs.get(actor).map(|j| j.id(town)).transpose()
    }
    pub fn grain_work(&self, id: &BuildingId) -> Vec<(&str, Seconds)> {
        self.grain
            .get(id)
            .into_iter()
            .flatten()
            .map(|p| (p.output.as_str(), sec(p.elapsed)))
            .collect()
    }
}
