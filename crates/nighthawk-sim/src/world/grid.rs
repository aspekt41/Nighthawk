//! The ship's power grid: which machines have power (decision D76).
//!
//! Part of `World`, as a child module (see `world/build.rs`). The cable
//! on the map joins into networks (`wiring::find_networks`). A network is
//! *live* while a machine on it supplies power: a structure with
//! `supplies_w` standing on one of its tiles, like a running generator. A
//! machine that draws power (`draws_w`) has it while the cable under it is
//! on a live network. Until M3.3 sets watts against draw, any supply at
//! all is enough.

use crate::pos::Pos;
use crate::wiring::{self, NO_NETWORK};

use super::{Event, World};

/// The state of the ship's wiring at one moment: which network each tile's
/// cable is on, and which networks are live. Worked out from the map when
/// it's needed, and never saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerGrid {
    /// For each tile, in map order, its network's number, or
    /// [`NO_NETWORK`].
    network: Vec<u32>,
    /// For each network, by number, whether something on it supplies power.
    live: Vec<bool>,
}

/// What the cable in a tile is doing, for the power overlay and look mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CableState {
    /// It conducts, on a network something supplies.
    Live,
    /// It conducts, but nothing on its network supplies power.
    Dead,
    /// It conducts nothing: burnt out, or a switch that's off.
    Broken,
}

impl World {
    /// Works out the power grid as it is now.
    pub fn power_grid(&self) -> PowerGrid {
        let network = wiring::find_networks(&self.map, self.content.cables());
        let count = network.iter().filter(|&&n| n != NO_NETWORK).max();
        let mut live = vec![false; count.map_or(0, |&n| n as usize + 1)];
        for p in self.map.positions() {
            let supplies = self.structure_at(p).is_some_and(|s| s.supplies_w > 0);
            let on = self.map.index_of(p).map_or(NO_NETWORK, |i| network[i]);
            if supplies && on != NO_NETWORK {
                live[on as usize] = true;
            }
        }
        PowerGrid { network, live }
    }

    /// Whether the cable at `p` is on a live network, in `grid`.
    fn is_live_in(&self, grid: &PowerGrid, p: Pos) -> bool {
        let on = self.map.index_of(p).map_or(NO_NETWORK, |i| grid.network[i]);
        on != NO_NETWORK && grid.live[on as usize]
    }

    /// Whether the structure at `p` needs power and hasn't any: a dark
    /// lamp, or a readout showing a fault (D76).
    pub fn is_unpowered(&self, p: Pos) -> bool {
        self.is_unpowered_in(&self.power_grid(), p)
    }

    /// The same, with the grid already worked out.
    pub(super) fn is_unpowered_in(&self, grid: &PowerGrid, p: Pos) -> bool {
        let draws = self.structure_at(p).is_some_and(|s| s.draws_w > 0);
        draws && !self.is_live_in(grid, p)
    }

    /// What the cable at `p` is doing, if there's cable there.
    pub fn cable_state(&self, grid: &PowerGrid, p: Pos) -> Option<CableState> {
        let kind = self.map.cable_at(p)?;
        let conducts = self.content.cables().get(usize::from(kind))?.conducts;
        Some(match (conducts, self.is_live_in(grid, p)) {
            (false, _) => CableState::Broken,
            (true, true) => CableState::Live,
            (true, false) => CableState::Dead,
        })
    }

    /// Every structure that draws power and has it now, in map order.
    pub(super) fn powered_machines(&self) -> Vec<Pos> {
        let grid = self.power_grid();
        let draws = |p: &Pos| self.structure_at(*p).is_some_and(|s| s.draws_w > 0);
        self.map
            .positions()
            .filter(draws)
            .filter(|&p| self.is_live_in(&grid, p))
            .collect()
    }

    /// A `Powered` event if machines that had no power `before` have it
    /// now, and a `PoweredDown` event if machines that had it have lost
    /// it, each counting the lights among them.
    pub(super) fn power_changes(&self, before: &[Pos]) -> Vec<Event> {
        let now = self.powered_machines();
        let lights_in = |list: Vec<&Pos>| {
            let lit = list
                .iter()
                .filter(|&&&p| self.map.get(p).is_some_and(|t| t.light > 0));
            (!list.is_empty()).then(|| u16::try_from(lit.count()).unwrap_or(u16::MAX))
        };
        let on = lights_in(now.iter().filter(|p| !before.contains(p)).collect());
        let off = lights_in(before.iter().filter(|p| !now.contains(p)).collect());
        let on = on.map(|lights| Event::Powered { lights });
        let off = off.map(|lights| Event::PoweredDown { lights });
        on.into_iter().chain(off).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_file::parse_map_for_tests as parse_map;
    use crate::world::Command;

    /// A lit room with a generator `G` and a bulb `o` in its top wall,
    /// and cable laid as `wiring` says (`=` cable, `%` burnt, `/` a switch
    /// on, `|` a switch off, a space none):
    ///
    /// ```text
    /// #*#G#o#
    /// #..@..#
    /// #######
    /// ```
    fn wired(wiring: [&str; 3]) -> World {
        let rows = ["#*#G#o#", "#..@..#", "#######"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp", "G": "generator",
                               "o": "bulb" }},
                  "wiring_legend": {{ "=": "cable", "%": "burnt", "/": "switch_on",
                                      "|": "switch_off" }},
                  "decks": [ {{ "rows": {rows:?}, "wiring": {wiring:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), 3)
    }

    const GENERATOR: Pos = Pos::new(3, 0, 0);
    const BULB: Pos = Pos::new(5, 0, 0);

    #[test]
    fn a_bulb_on_the_generators_network_has_power_and_one_cut_off_has_none() {
        let world = wired(["   ===", "       ", "       "]);
        assert!(!world.is_unpowered(BULB));
        assert!(!world.is_unpowered(GENERATOR), "it draws nothing");
        let grid = world.power_grid();
        assert_eq!(world.cable_state(&grid, BULB), Some(CableState::Live));
        assert_eq!(world.cable_state(&grid, Pos::new(1, 1, 0)), None);
        // Burnt cable between them breaks the run.
        let broken = wired(["   =%=", "       ", "       "]);
        assert!(broken.is_unpowered(BULB));
        let grid = broken.power_grid();
        assert_eq!(broken.cable_state(&grid, BULB), Some(CableState::Dead));
        let burnt = Pos::new(4, 0, 0);
        assert_eq!(broken.cable_state(&grid, burnt), Some(CableState::Broken));
    }

    #[test]
    fn cable_can_run_round_through_the_floor_and_a_switch_off_splits_it() {
        let round = wired(["   = =", "   ===", "       "]);
        assert!(!round.is_unpowered(BULB));
        let switched_off = wired(["   = =", "   =|=", "       "]);
        assert!(switched_off.is_unpowered(BULB));
        let switched_on = wired(["   = =", "   =/=", "       "]);
        assert!(!switched_on.is_unpowered(BULB));
    }

    #[test]
    fn without_cable_nothing_has_power_and_a_dead_generator_supplies_none() {
        let bare = wired(["       ", "       ", "       "]);
        assert!(bare.is_unpowered(BULB));
        assert!(bare.power_grid().live.is_empty(), "no networks at all");
        let rows = ["#*#g#o#", "#..@..#", "#######"];
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp", "g": "dead_generator",
                               "o": "bulb" }},
                  "wiring_legend": {{ "=": "cable" }},
                  "decks": [ {{ "rows": {rows:?}, "wiring": ["   ===", "", ""] }} ] }}"##
        );
        let dead = World::new(parse_map(&json).unwrap(), 3);
        assert!(dead.is_unpowered(BULB));
        assert_eq!(
            dead.cable_state(&dead.power_grid(), BULB),
            Some(CableState::Dead)
        );
    }

    #[test]
    fn flipping_a_switch_says_the_power_went_and_came_back() {
        let mut world = wired(["   = =", "   =/=", "       "]);
        let switch = Pos::new(4, 1, 0);
        let open = crate::action::tests::OPEN;
        let events = world.apply(Command::Interact {
            at: switch,
            action: open,
        });
        assert!(
            events.contains(&Event::PoweredDown { lights: 1 }),
            "{events:?}"
        );
        assert!(world.is_unpowered(BULB));
        let close = crate::action::tests::CLOSE;
        let events = world.apply(Command::Interact {
            at: switch,
            action: close,
        });
        assert!(events.contains(&Event::Powered { lights: 1 }), "{events:?}");
        assert!(world.power_changes(&world.powered_machines()).is_empty());
    }
}
