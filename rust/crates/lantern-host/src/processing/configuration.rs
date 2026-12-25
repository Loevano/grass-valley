//! Independently captured processor configuration. This is private observation
//! evidence, not a legacy recipe adapter or a live configuration owner.
use super::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Configurations(BTreeMap<BuildingId, Workplace>);
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    version: u32,
    world: String,
    town: String,
    entries: Vec<Entry>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    building: u64,
    kind: String,
    #[serde(deserialize_with = "required_recipe")]
    recipe: Option<String>,
    equipment: Vec<String>,
}
impl Configurations {
    pub fn capture(
        town: &Town,
        ledger: &Ledger,
        entries: BTreeMap<BuildingId, Workplace>,
    ) -> Result<Self, Error> {
        if ledger.owner() != town.owner() {
            return Err(Error::Invalid);
        }
        for (id, w) in &entries {
            town.building(id)?;
            let policy = &ledger.store(id)?.policy;
            let recipe = recipe_supported(w)?;
            if w.request.is_some()
                || policy.kind != w.kind
                || policy.equipment != w.equipment
                || w.recipe
                    .as_ref()
                    .is_some_and(|r| r != recipe.output.as_str())
            {
                return Err(Error::Invalid);
            }
        }
        Ok(Self(entries))
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn workplaces(&self) -> &BTreeMap<BuildingId, Workplace> {
        &self.0
    }
    pub fn encode(&self, town: &Town, ledger: &Ledger) -> Result<String, Error> {
        Self::capture(town, ledger, self.0.clone())?;
        serde_json::to_string(&Saved {
            version: 1,
            world: town.owner().world.as_str().into(),
            town: town.owner().town.as_str().into(),
            entries: self
                .0
                .iter()
                .map(|(id, w)| Entry {
                    building: id.identity().serial(),
                    kind: w.kind.clone(),
                    recipe: w.recipe.clone(),
                    equipment: w.equipment.iter().cloned().collect(),
                })
                .collect(),
        })
        .map_err(|_| Error::Invalid)
    }
    pub fn decode(json: &str, town: &Town, ledger: &Ledger) -> Result<Self, Error> {
        let saved: Saved = serde_json::from_str(json).map_err(|_| Error::Invalid)?;
        if saved.version != 1
            || saved.world != town.owner().world.as_str()
            || saved.town != town.owner().town.as_str()
        {
            return Err(Error::Invalid);
        }
        let mut entries = BTreeMap::new();
        for e in saved.entries {
            let equipment: BTreeSet<_> = e.equipment.iter().cloned().collect();
            if equipment.len() != e.equipment.len() {
                return Err(Error::Invalid);
            }
            let id = serial_building(town, e.building)?;
            if entries
                .insert(
                    id,
                    Workplace {
                        kind: e.kind,
                        recipe: e.recipe,
                        equipment,
                        request: None,
                    },
                )
                .is_some()
            {
                return Err(Error::Invalid);
            }
        }
        Self::capture(town, ledger, entries)
    }
}

fn required_recipe<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Option::<String>::deserialize(d)
}
