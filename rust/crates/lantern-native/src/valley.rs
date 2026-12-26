use bevy::prelude::Resource;
use lantern_core::{
    founder::{Direction, FounderAccess, FounderScene, FounderState},
    legacy_map::MapSeed,
    spatial::{self, Construction, Footprint, SpatialIndex, Structure},
    starter::{Starter, generate_starter},
    units::{Position, Tile},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Cottage,
    Well,
    Woodcutter,
}
impl Kind {
    pub fn cost(self) -> u16 {
        if self == Self::Cottage { 20 } else { 15 }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Cottage => "Cottage",
            Self::Well => "Well",
            Self::Woodcutter => "Woodcutter",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Build {
    pub x: i32,
    pub y: i32,
    pub kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Player {
    pub x: f64,
    pub y: f64,
    pub facing: i8,
    pub wood: u16,
    pub online: bool,
}

#[derive(Resource)]
pub struct Valley {
    pub map: Starter,
    pub players: [Player; 4],
    pub buildings: Vec<Build>,
    pub spatial: SpatialIndex,
    resources: Vec<spatial::Resource>,
}

impl Valley {
    pub fn new() -> Self {
        let map = generate_starter(MapSeed::Text("Lantern Vale"), 7).expect("fixed starter");
        let players = map.sites.map(|s| Player {
            x: s.x as f64 + 2.,
            y: s.y as f64 + 2.,
            facing: 1,
            wood: 65,
            online: false,
        });
        let resources = map
            .landscape
            .resources
            .iter()
            .map(|r| spatial::Resource {
                footprint: Footprint::saved(
                    Tile {
                        x: r.x as i32,
                        y: r.y as i32,
                    },
                    None,
                )
                .unwrap(),
                kind: r.kind.into(),
            })
            .collect::<Vec<_>>();
        let spatial = Self::index(&map, &resources, &[]);
        Self {
            map,
            players,
            buildings: vec![],
            resources,
            spatial,
        }
    }
    fn index(map: &Starter, resources: &[spatial::Resource], buildings: &[Build]) -> SpatialIndex {
        let mut structures = map
            .sites
            .map(|s| Structure {
                footprint: Footprint::saved(
                    Tile {
                        x: s.x as i32 - 1,
                        y: s.y as i32 - 1,
                    },
                    Some((3, 3)),
                )
                .unwrap(),
                kind: "hall".into(),
                construction: Construction::Complete,
                fence_orientation: 0,
            })
            .to_vec();
        structures.extend(buildings.iter().map(|b| {
            Structure {
                footprint: Footprint::saved(Tile { x: b.x, y: b.y }, None).unwrap(),
                kind: match b.kind {
                    Kind::Cottage => "home",
                    Kind::Well => "well",
                    Kind::Woodcutter => "woodcutter",
                }
                .into(),
                construction: Construction::Complete,
                fence_orientation: 0,
            }
        }));
        SpatialIndex::derive(&structures, resources, &[], &[], 120).unwrap()
    }
    pub fn biome(&self, x: i32, y: i32) -> Option<char> {
        self.map
            .landscape
            .terrain
            .get(y as usize)?
            .as_bytes()
            .get(x as usize)
            .copied()
            .map(char::from)
    }
    pub fn walk(&mut self, id: usize, dx: i8, dy: i8) {
        let Ok(direction) = Direction::new(dx.into(), dy.into()) else {
            return;
        };
        let p = self.players[id];
        let scene = FounderScene {
            spatial: &self.spatial,
            terrain: |t| self.biome(t.x, t.y),
        };
        let state = FounderState {
            position: Position::new(p.x, p.y).unwrap(),
            facing: p.facing,
        };
        if let Ok(result) = scene.walk(
            state,
            direction,
            FounderAccess::new(false, 1., false, false).unwrap(),
        ) {
            let pos = result.state.position;
            self.players[id] = Player {
                x: pos.x.get(),
                y: pos.y.get(),
                facing: result.state.facing,
                ..p
            };
        }
    }
    pub fn check(&self, id: usize, b: Build) -> Result<(), &'static str> {
        let s = self.map.sites[id];
        if b.x
            .abs_diff(s.x as i32)
            .saturating_add(b.y.abs_diff(s.y as i32))
            > 15
        {
            return Err("Outside your town");
        }
        if self.players[id].wood < b.kind.cost() {
            return Err("Not enough wood");
        }
        if matches!(self.biome(b.x, b.y), None | Some('v'))
            || self.spatial.blocked().contains(&Tile { x: b.x, y: b.y })
        {
            return Err("Tile occupied");
        }
        if self
            .players
            .iter()
            .any(|p| (p.x - b.x as f64).abs() < 0.68 && (p.y - b.y as f64).abs() < 0.68)
        {
            return Err("Founder in the way");
        }
        Ok(())
    }
    pub fn place(&mut self, id: usize, b: Build) -> Result<(), &'static str> {
        self.check(id, b)?;
        self.players[id].wood -= b.kind.cost();
        self.buildings.push(b);
        self.reindex();
        Ok(())
    }
    pub fn reindex(&mut self) {
        self.spatial = Self::index(&self.map, &self.resources, &self.buildings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_enforces_territory_collision_and_payment() {
        let mut v = Valley::new();
        let s = v.map.sites[0];
        let b = Build {
            x: s.x as i32 + 3,
            y: s.y as i32 + 2,
            kind: Kind::Cottage,
        };
        assert!(v.place(1, b).is_err());
        assert!(
            v.place(
                0,
                Build {
                    x: i32::MIN,
                    y: i32::MAX,
                    ..b
                }
            )
            .is_err()
        );
        assert!(v.place(0, Build { x: b.x - 1, ..b }).is_err());
        v.place(0, b).unwrap();
        assert!(v.place(0, b).is_err());
        assert_eq!(v.players[0].wood, 45);
        for _ in 0..10 {
            v.walk(0, 1, 0)
        }
        assert!(v.players[0].x < b.x as f64 - 0.67);
        v.players[0].wood = 0;
        assert!(v.place(0, Build { y: b.y + 1, ..b }).is_err());
        assert_eq!(v.buildings.len(), 1);
    }
}
