//! The ship's power grid: watts supplied against watts drawn (decisions
//! D76, D77, D78).
//!
//! Part of `World`, as a child module (see `world/build.rs`). The cable
//! on the map joins into networks (`wiring::find_networks`). Each second,
//! every network sets what its machines supply against what they draw:
//!
//! - **Supply** is the `supplies_w` of every structure on it (a running
//!   generator), and a hand crank's `crank_w` while someone cranks it.
//! - **Batteries** (furniture with `stores_kj`) on it cover a shortfall,
//!   each at up to its `battery_w`, while they hold charge, and store a
//!   surplus, at up to the same rate, until they're full.
//! - **Demand** is the `draws_w` of every machine on it. If supply and
//!   batteries together can't meet it, machines switch off, the lowest
//!   `priority` first (a brown-out), until what's left fits.
//!
//! Everything is in whole watts and joules, and a second of a watt is a
//! joule, so a second's flows are exact.

use std::cmp::Reverse;

use crate::pos::Pos;
use crate::wiring::{self, NO_NETWORK};

use super::{Event, World};

/// What one network supplies, draws and stores this second.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Budget {
    /// Watts its generators (and a crank being worked) put in.
    pub supply_w: u32,
    /// Watts all its machines would draw.
    pub demand_w: u32,
    /// Watts the machines that have power draw.
    pub used_w: u32,
    /// Watts going into its batteries (positive) or out of them (negative).
    pub battery_w: i64,
    /// The energy its batteries hold, and could hold, in joules.
    pub stored_j: u64,
    pub capacity_j: u64,
}

/// The state of the ship's wiring for one second: which network each
/// tile's cable is on, each network's budget, which machines have power,
/// and what goes into or out of each battery. Worked out from the map and
/// the batteries when it's needed, and never saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerGrid {
    /// For each tile, in map order, its network's number, or
    /// [`NO_NETWORK`].
    network: Vec<u32>,
    /// For each network, by number, its budget.
    budgets: Vec<Budget>,
    /// For each tile, in map order, whether a machine there that draws
    /// power has it.
    powered: Vec<bool>,
    /// Joules each battery (by piece number) gains, or gives if negative.
    flows: Vec<(usize, i64)>,
}

/// What the cable in a tile is doing, for the power overlay and look mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CableState {
    /// It conducts, on a network something supplies.
    Live,
    /// It conducts, on a network its batteries are keeping going.
    OnBatteries,
    /// It conducts, but nothing on its network supplies power.
    Dead,
    /// It conducts nothing: burnt out, or a switch that's off.
    Broken,
}

/// A machine that draws power: its tile, its watts and its priority.
#[derive(Clone, Copy)]
struct Load {
    tile: usize,
    watts: u32,
    priority: u8,
}

/// A battery bank: its piece number, what it holds, holds at most, and
/// can move in a second.
#[derive(Clone, Copy)]
struct Cell {
    piece: usize,
    stored: u64,
    capacity: u64,
    rate: u64,
}

/// What's on one network, gathered before its budget is worked out.
#[derive(Default)]
struct Members {
    supply: u32,
    loads: Vec<Load>,
    cells: Vec<Cell>,
}

impl World {
    /// Works out the power grid as it is now, for the coming second.
    pub fn power_grid(&self) -> PowerGrid {
        let network = wiring::find_networks(&self.map, self.content.cables());
        let count = network.iter().filter(|&&n| n != NO_NETWORK).max();
        let mut members: Vec<Members> = (0..count.map_or(0, |&n| n as usize + 1))
            .map(|_| Members::default())
            .collect();
        self.gather_structures(&network, &mut members);
        self.gather_furniture(&network, &mut members);
        let mut grid = PowerGrid {
            network,
            budgets: Vec::new(),
            powered: vec![false; self.map.tile_count()],
            flows: Vec::new(),
        };
        for one in members {
            let budget = settle(one, &mut grid.powered, &mut grid.flows);
            grid.budgets.push(budget);
        }
        grid
    }

    /// Adds every structure that supplies or draws power to its network.
    fn gather_structures(&self, network: &[u32], members: &mut [Members]) {
        // Every tile has a structure; `filter_map` with `?` pairs each
        // with its tile number and network in one go.
        let structures = self.map.positions().enumerate();
        let structures = structures.filter_map(|(tile, p)| Some((tile, self.structure_at(p)?)));
        for (tile, s) in structures {
            let Some(one) = members.get_mut(network[tile] as usize) else {
                continue;
            };
            one.supply += s.supplies_w;
            if s.draws_w > 0 {
                one.loads.push(Load {
                    tile,
                    watts: s.draws_w,
                    priority: s.priority,
                });
            }
        }
    }

    /// Adds every battery bank, and the crank being worked, to the network
    /// of the first of its tiles that has one.
    fn gather_furniture(&self, network: &[u32], members: &mut [Members]) {
        let kinds = self.content.furniture();
        let pieces = self.furniture.pieces().iter().enumerate();
        let pieces =
            pieces.filter_map(|(n, piece)| Some((n, piece, kinds.get(usize::from(piece.kind))?)));
        for (number, piece, kind) in pieces {
            let on = piece
                .tiles(kind)
                .filter_map(|p| self.map.index_of(p))
                .map(|i| network[i])
                .find(|&n| n != NO_NETWORK);
            let Some(one) = on.and_then(|n| members.get_mut(n as usize)) else {
                continue;
            };
            if self.cranking == Some(number) {
                one.supply += kind.crank_w;
            }
            if kind.capacity_j() > 0 {
                one.cells.push(Cell {
                    piece: number,
                    stored: piece.stored_j,
                    capacity: kind.capacity_j(),
                    rate: u64::from(kind.battery_w),
                });
            }
        }
    }

    /// Runs the grid for one second: each battery gains or gives what its
    /// network's budget says. Nothing else is stored, so a ship with no
    /// battery banks has nothing to do.
    pub(super) fn run_grid(&mut self) {
        let has_batteries = self.furniture.pieces().iter().any(|piece| {
            let kind = self.content.furniture().get(usize::from(piece.kind));
            kind.is_some_and(|k| k.capacity_j() > 0)
        });
        if !has_batteries {
            return;
        }
        let grid = self.power_grid();
        for (number, joules) in grid.flows {
            if let Some(piece) = self.furniture.number_mut(number) {
                piece.stored_j = piece.stored_j.saturating_add_signed(joules);
            }
        }
    }

    /// Works the hand crank at `at` for `seconds`: its watts go into its
    /// network every second of it (D78). Blacking out stops the work.
    pub(super) fn crank(&mut self, at: Pos, seconds: u64) -> Vec<Event> {
        self.cranking = self.furniture.number_at(&self.map, at);
        let mut events = Vec::new();
        self.pass_time(seconds, &mut events);
        self.cranking = None;
        if self.is_conscious() {
            let seconds = u32::try_from(seconds).unwrap_or(u32::MAX);
            events.push(Event::Cranked { at, seconds });
        }
        events
    }

    /// The budget of the network the cable at `p` is on, in `grid`.
    pub fn network_budget<'a>(&self, grid: &'a PowerGrid, p: Pos) -> Option<&'a Budget> {
        let on = *grid.network.get(self.map.index_of(p)?)?;
        grid.budgets.get(on as usize)
    }

    /// Whether the structure at `p` needs power and hasn't any: a dark
    /// lamp, or a readout showing a fault (D76).
    pub fn is_unpowered(&self, p: Pos) -> bool {
        self.is_unpowered_in(&self.power_grid(), p)
    }

    /// The same, with the grid already worked out.
    pub fn is_unpowered_in(&self, grid: &PowerGrid, p: Pos) -> bool {
        let draws = self.structure_at(p).is_some_and(|s| s.draws_w > 0);
        let powered = self.map.index_of(p).is_some_and(|i| grid.powered[i]);
        draws && !powered
    }

    /// What the cable at `p` is doing, if there's cable there.
    pub fn cable_state(&self, grid: &PowerGrid, p: Pos) -> Option<CableState> {
        let kind = self.map.cable_at(p)?;
        let conducts = self.content.cables().get(usize::from(kind))?.conducts;
        let budget = self.network_budget(grid, p).copied().unwrap_or_default();
        Some(
            match (conducts, budget.battery_w < 0, budget.supply_w > 0) {
                (false, ..) => CableState::Broken,
                (true, true, _) => CableState::OnBatteries,
                (true, false, true) => CableState::Live,
                (true, false, false) => CableState::Dead,
            },
        )
    }

    /// Every structure that draws power and has it now, in map order.
    pub(super) fn powered_machines(&self) -> Vec<Pos> {
        let grid = self.power_grid();
        let positions = self.map.positions().zip(grid.powered);
        positions.filter(|&(_, on)| on).map(|(p, _)| p).collect()
    }

    /// A `Powered` event if machines that had no power `before` have it
    /// now, and a `PoweredDown` event if machines that had it have lost
    /// it, each counting the lights among them. Power lost on a network
    /// that still has supply or charge is a brown-out: it's `short`.
    pub(super) fn power_changes(&self, before: &[Pos]) -> Vec<Event> {
        let grid = self.power_grid();
        let now = self.powered_machines();
        let lights_in = |list: &[&Pos]| {
            let lit = list
                .iter()
                .filter(|&&&p| self.map.get(p).is_some_and(|t| t.light > 0));
            u16::try_from(lit.count()).unwrap_or(u16::MAX)
        };
        let on: Vec<&Pos> = now.iter().filter(|p| !before.contains(p)).collect();
        let off: Vec<&Pos> = before.iter().filter(|p| !now.contains(p)).collect();
        let short = off.iter().any(|&&p| {
            let budget = self.network_budget(&grid, p);
            budget.is_some_and(|b| b.supply_w > 0 || b.stored_j > 0)
        });
        let on = (!on.is_empty()).then(|| Event::Powered {
            lights: lights_in(&on),
        });
        let off = (!off.is_empty()).then(|| Event::PoweredDown {
            lights: lights_in(&off),
            short,
        });
        on.into_iter().chain(off).collect()
    }
}

/// Works out one network's budget for a second: which of its loads have
/// power (marked in `powered`), and what goes into or out of its
/// batteries (added to `flows`).
fn settle(one: Members, powered: &mut [bool], flows: &mut Vec<(usize, i64)>) -> Budget {
    let can_give: u64 = one.cells.iter().map(|c| c.rate.min(c.stored)).sum();
    let available = u64::from(one.supply) + can_give;
    // The most important first; among equals, in map order. `Reverse`
    // turns the sort round, so the highest priority comes first.
    let mut loads = one.loads;
    loads.sort_by_key(|l| (Reverse(l.priority), l.tile));
    let mut used: u64 = 0;
    for load in &loads {
        if used + u64::from(load.watts) <= available {
            used += u64::from(load.watts);
            powered[load.tile] = true;
        }
    }
    let surplus = i64::from(one.supply) - i64::try_from(used).unwrap_or(i64::MAX);
    let battery_w = share(&one.cells, surplus, flows);
    Budget {
        supply_w: one.supply,
        demand_w: loads.iter().map(|l| l.watts).sum(),
        used_w: u32::try_from(used).unwrap_or(u32::MAX),
        battery_w,
        stored_j: one.cells.iter().map(|c| c.stored).sum(),
        capacity_j: one.cells.iter().map(|c| c.capacity).sum(),
    }
}

/// Shares a network's `surplus` (or shortfall, if negative) out among its
/// batteries in order, each taking (or giving) what its rate and charge
/// allow, and returns the total that went in (or came out, negative).
fn share(cells: &[Cell], surplus: i64, flows: &mut Vec<(usize, i64)>) -> i64 {
    let mut left = surplus.unsigned_abs();
    let mut moved: i64 = 0;
    for cell in cells {
        let room = if surplus >= 0 {
            cell.capacity - cell.stored
        } else {
            cell.stored
        };
        let joules = left.min(cell.rate).min(room);
        if joules == 0 {
            continue;
        }
        left -= joules;
        let signed = i64::try_from(joules).unwrap_or(i64::MAX) * surplus.signum();
        flows.push((cell.piece, signed));
        moved += signed;
    }
    moved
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
        assert!(bare.power_grid().budgets.is_empty(), "no networks at all");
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
            events.contains(&Event::PoweredDown {
                lights: 1,
                short: false
            }),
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

    /// A lit room drawn by `rows` with cable laid as `wiring` draws (`=`):
    /// a generator `G` (100 W) and bulbs `o` (10 W) in the walls, a test
    /// battery `B` (1 kJ, 50 W) and a test crank `K` (20 W) on the floor.
    fn powered_room(rows: [&str; 3], wiring: [&str; 3]) -> World {
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp", "G": "generator",
                               "o": "bulb",
                               "B": {{ "structure": "floor", "furniture": "battery" }},
                               "K": {{ "structure": "floor", "furniture": "crank" }} }},
                  "wiring_legend": {{ "=": "cable" }},
                  "decks": [ {{ "rows": {rows:?}, "wiring": {wiring:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), 3)
    }

    /// Sets how many watts every bulb draws, and the lamp, with its
    /// priority (the lamp draws nothing in the test content).
    fn draws(world: &mut World, bulb_w: u32, lamp: (u32, u8)) {
        let structures = world.content.structures.list_mut();
        for s in structures.iter_mut() {
            match s.id.as_str() {
                "bulb" => s.draws_w = bulb_w,
                "lamp" => (s.draws_w, s.priority) = lamp,
                _ => {}
            }
        }
    }

    #[test]
    fn a_budget_adds_up_supply_and_draw_and_sheds_the_least_important_first() {
        let mut world = powered_room(["#*G#o#", "#.@..#", "######"], ["=====", "", ""]);
        let (lamp, bulb) = (Pos::new(1, 0, 0), Pos::new(4, 0, 0));
        let grid = world.power_grid();
        let budget = *world.network_budget(&grid, bulb).unwrap();
        assert_eq!(
            (budget.supply_w, budget.demand_w, budget.used_w),
            (100, 10, 10)
        );
        // The lamp draws 50 W and matters more; the bulb 60 W: 110 W is
        // too much for 100, so the bulb browns out.
        draws(&mut world, 60, (50, 9));
        assert!(world.is_unpowered(bulb));
        assert!(!world.is_unpowered(lamp));
        let grid = world.power_grid();
        let budget = *world.network_budget(&grid, bulb).unwrap();
        assert_eq!((budget.demand_w, budget.used_w), (110, 50));
        assert_eq!(
            world.power_changes(&[lamp, bulb]),
            [Event::PoweredDown {
                lights: 1,
                short: true
            }]
        );
        // With equal priority, the first in map order keeps power.
        draws(&mut world, 60, (50, 5));
        assert!(!world.is_unpowered(lamp) && world.is_unpowered(bulb));
        assert_eq!(world.network_budget(&grid, Pos::new(9, 9, 0)), None);
    }

    #[test]
    fn a_battery_keeps_a_bulb_lit_until_it_runs_flat() {
        let mut world = powered_room(["####o#", "#B@..#", "######"], ["    =", "=====", ""]);
        let bulb = Pos::new(4, 0, 0);
        assert!(world.is_unpowered(bulb), "an empty battery gives nothing");
        world.furniture.pieces_mut()[0].stored_j = 1000;
        assert!(!world.is_unpowered(bulb));
        let grid = world.power_grid();
        assert_eq!(
            world.cable_state(&grid, bulb),
            Some(CableState::OnBatteries)
        );
        let budget = *world.network_budget(&grid, bulb).unwrap();
        assert_eq!((budget.battery_w, budget.stored_j), (-10, 1000));
        assert_eq!(budget.capacity_j, 1000);
        // 1 kJ at 10 W lasts 100 s: 20 waits of 5 s.
        let mut events = Vec::new();
        for _ in 0..20 {
            events.extend(world.apply(Command::Wait));
        }
        assert_eq!(world.furniture()[0].stored_j, 0);
        assert!(world.is_unpowered(bulb));
        assert!(events.contains(&Event::PoweredDown {
            lights: 1,
            short: false
        }));
        assert_eq!(
            world.cable_state(&world.power_grid(), bulb),
            Some(CableState::Dead)
        );
    }

    #[test]
    fn a_surplus_charges_a_battery_at_its_rate_until_it_is_full() {
        let mut world = powered_room(["##G#o#", "#B@..#", "######"], ["  ===", " ==", ""]);
        // 100 W in, 10 W drawn: 90 W spare, but the battery takes 50 W.
        world.apply(Command::Wait);
        assert_eq!(world.furniture()[0].stored_j, 250, "5 s at 50 W");
        for _ in 0..4 {
            world.apply(Command::Wait);
        }
        assert_eq!(world.furniture()[0].stored_j, 1000, "full, and no more");
        let grid = world.power_grid();
        let budget = *world.network_budget(&grid, Pos::new(4, 0, 0)).unwrap();
        assert_eq!(budget.battery_w, 0);
    }

    #[test]
    fn cranking_powers_the_network_and_stores_what_it_does_not_use() {
        let mut world = powered_room(["####o#", "#BK@.#", "######"], ["    =", "=====", ""]);
        let (crank, bulb) = (Pos::new(2, 1, 0), Pos::new(4, 0, 0));
        assert!(world.is_unpowered(bulb));
        let events = world.apply(Command::Interact {
            at: crank,
            action: crate::action::tests::CRANK,
        });
        assert_eq!(world.seconds(), 60);
        assert!(
            events.contains(&Event::Cranked {
                at: crank,
                seconds: 60
            }),
            "{events:?}"
        );
        // 20 W cranked, 10 W lit the bulb, 10 W a second went in.
        assert_eq!(world.furniture()[0].stored_j, 600);
        assert!(!world.is_unpowered(bulb), "the battery carries on");
        assert_eq!(world.cranking, None);
        // Only a crank can be cranked: not the bare floor beside you.
        let floor = Pos::new(4, 1, 0);
        let crank_it = crate::action::tests::CRANK;
        let blocked = crate::interact::blocked(&world, floor, crank_it);
        assert_eq!(blocked, Some(crate::interact::Blocked::NotPossible));
    }

    #[test]
    fn blacking_out_at_the_crank_stops_it_and_says_nothing_of_it() {
        let mut world = powered_room(["####o#", "#BK@.#", "######"], ["    =", "=====", ""]);
        world.breath = 1;
        for p in world.map.positions().collect::<Vec<_>>() {
            world.map.set_air(p, crate::air::Mix::default());
        }
        let events = world.apply(Command::Interact {
            at: Pos::new(2, 1, 0),
            action: crate::action::tests::CRANK,
        });
        assert!(!world.is_conscious());
        assert!(events.iter().all(|e| !matches!(e, Event::Cranked { .. })));
        assert_eq!(world.cranking, None);
    }

    #[test]
    fn a_battery_cannot_hold_more_than_it_stores_in_a_save() {
        let mut world = powered_room(["######", "#B@..#", "######"], ["", "", ""]);
        world.furniture.pieces_mut()[0].stored_j = 1001;
        let error = world.check_consistent().unwrap_err();
        assert_eq!(
            error,
            "the battery at Pos { x: 1, y: 1, z: 0 } holds more charge than it can"
        );
    }
}
