//! The deck's air, heat or wiring, tile by tile: what the terminal's
//! overlays shade the map with, as measurements (decision D100). The
//! colours for them are each front-end's own business.

use nighthawk_sim::{CableState, Mix, Pos, World, mk_to_tenths_celsius};
use serde::{Deserialize, Serialize};

/// Which overlay to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Overlay {
    Air,
    Heat,
    Power,
}

/// An overlay of the deck you're on. In JSON, `of` names it:
/// `{ "of": "air", "tiles": [ … ] }`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "of", content = "tiles", rename_all = "snake_case")]
pub enum Shading {
    /// Each tile in sight that holds air.
    Air(Vec<Airy>),
    /// Each tile in sight, walls too, since they hold heat (D96).
    Heat(Vec<Warm>),
    /// Each tile you've seen that has cable, or a machine without power.
    Power(Vec<Wired>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Airy {
    pub x: i32,
    pub y: i32,
    /// Its pressure, as a percentage of ordinary air's.
    pub percent: u64,
    /// Whether it's leaking away to space.
    pub venting: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Warm {
    pub x: i32,
    pub y: i32,
    /// `None` in a vacuum, which has no temperature.
    pub celsius: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Wired {
    pub x: i32,
    pub y: i32,
    /// `None` where there's no cable, only a machine without power.
    pub cable: Option<Wire>,
    /// A light or machine here has no power.
    pub unpowered: bool,
}

/// How a cable is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Wire {
    Live,
    OnBatteries,
    Dead,
    /// Burnt out, or a switch that's off: it conducts nothing.
    Broken,
}

/// `From` gives `Wire::from(state)`: the sim's state, in the API's words.
impl From<CableState> for Wire {
    fn from(state: CableState) -> Wire {
        match state {
            CableState::Live => Wire::Live,
            CableState::OnBatteries => Wire::OnBatteries,
            CableState::Dead => Wire::Dead,
            CableState::Broken => Wire::Broken,
        }
    }
}

/// `overlay` for the deck you're on, as your character knows it.
pub fn shading(world: &World, overlay: Overlay) -> Shading {
    let (map, z) = (world.map(), world.player().z);
    let deck = (0..map.height()).flat_map(|y| (0..map.width()).map(move |x| Pos::new(x, y, z)));
    match overlay {
        Overlay::Air => Shading::Air(air(world, deck)),
        Overlay::Heat => Shading::Heat(deck.filter_map(|at| warm(world, at)).collect()),
        Overlay::Power => Shading::Power(power(world, deck)),
    }
}

fn air(world: &World, deck: impl Iterator<Item = Pos>) -> Vec<Airy> {
    let map = world.map();
    let survey = map.survey();
    deck.filter(|&at| world.is_visible(at))
        .filter_map(|at| {
            let mix = map.air(at).filter(|_| holds_air(world, at))?;
            Some(Airy {
                x: at.x,
                y: at.y,
                percent: mix.total() * 100 / Mix::STANDARD.total(),
                venting: survey.is_venting(at),
            })
        })
        .collect()
}

fn holds_air(world: &World, at: Pos) -> bool {
    world.map().get(at).is_some_and(|tile| tile.holds_air())
}

fn warm(world: &World, at: Pos) -> Option<Warm> {
    if !world.is_visible(at) {
        return None;
    }
    let mk = match holds_air(world, at) {
        true => world.map().temperature(at),
        false => world.map().solid_temperature(at),
    };
    Some(Warm {
        x: at.x,
        y: at.y,
        celsius: mk.map(|mk| f64::from(mk_to_tenths_celsius(mk)) / 10.0),
    })
}

fn power(world: &World, deck: impl Iterator<Item = Pos>) -> Vec<Wired> {
    let grid = world.power_grid();
    deck.filter(|&at| world.remembered(at).is_some())
        .filter_map(|at| {
            let cable = world.cable_state(&grid, at).map(Wire::from);
            let unpowered = world.is_unpowered_in(&grid, at)
                || world.furniture_powered(&grid, at) == Some(false);
            (cable.is_some() || unpowered).then_some(Wired {
                x: at.x,
                y: at.y,
                cable,
                unpowered,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{data_dir, load_content};
    use nighthawk_sim::parse_map;

    /// A cold, thin-aired room lit by a bulb whose cable runs west from a
    /// battery bank, with a cut-off cable end to the east. The room west
    /// of the wall is out of sight.
    fn room() -> World {
        let rows = ["#########", "#..#E...#", "#..#B@..#", "#########"];
        let wiring = ["         ", "    =  = ", "    =  = ", "         "];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                 "legend": {{ "#": "bulkhead", ".": "deck_plating", "@": "deck_plating",
                    "E": "emergency_light",
                    "B": {{ "structure": "deck_plating", "furniture": "battery_bank" }} }},
                 "wiring_legend": {{ "=": "cable" }},
                 "decks": [ {{ "rows": {rows:?}, "wiring": {wiring:?},
                               "pressure": 50, "temperature": -10 }} ] }}"##
        );
        let content = load_content(&data_dir().unwrap()).unwrap();
        World::new(parse_map(&json, &content).unwrap(), 1)
    }

    #[test]
    fn air_is_a_percentage_of_ordinary_air_where_you_can_see() {
        let Shading::Air(tiles) = shading(&room(), Overlay::Air) else {
            panic!("asked for air");
        };
        assert!(tiles.iter().all(|t| t.x > 3), "not the room out of sight");
        let here = tiles.iter().find(|t| (t.x, t.y) == (5, 2)).unwrap();
        assert_eq!((here.percent, here.venting), (49, false));
    }

    #[test]
    fn heat_is_given_for_floors_and_walls() {
        let world = room();
        let Shading::Heat(tiles) = shading(&world, Overlay::Heat) else {
            panic!("asked for heat");
        };
        let at = |x, y| tiles.iter().find(|t| (t.x, t.y) == (x, y)).unwrap();
        assert_eq!(at(5, 2).celsius, Some(-10.0));
        assert!(at(5, 0).celsius.is_some(), "a wall");
        assert!(
            tiles
                .iter()
                .all(|t| world.is_visible(Pos::new(t.x, t.y, 0)))
        );
    }

    #[test]
    fn power_says_how_each_cable_is_doing() {
        let Shading::Power(tiles) = shading(&room(), Overlay::Power) else {
            panic!("asked for power");
        };
        let at = |x, y| tiles.iter().find(|t| (t.x, t.y) == (x, y)).unwrap();
        assert_eq!(at(7, 1).cable, Some(Wire::Dead));
        assert_eq!(tiles.len(), 4, "only tiles with cable or a dead machine");
    }

    #[test]
    fn each_state_of_a_cable_has_its_word() {
        let states = [
            CableState::Live,
            CableState::OnBatteries,
            CableState::Dead,
            CableState::Broken,
        ];
        let words = serde_json::to_string(&states.map(Wire::from)).unwrap();
        assert_eq!(words, r#"["live","on_batteries","dead","broken"]"#);
    }
}
