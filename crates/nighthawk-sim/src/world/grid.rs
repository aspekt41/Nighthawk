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
//! Machines can be structures (a lamp) or furniture (a heater). Every
//! watt a machine draws ends up as heat in the air beside it (D79): a
//! heater is just a machine that's all heat. A scrubber also turns CO₂
//! back into O₂ in the air of its tile, and a machine with a thermostat
//! draws nothing while its tile is warm enough.
//!
//! Everything is in whole watts and joules, and a second of a watt is a
//! joule, so a second's flows are exact.

use std::cmp::Reverse;
use std::sync::Arc;

use crate::heat::mk_to_tenths_celsius;
use crate::pos::{Dir, Pos};
use crate::wiring::{self, Machine, NO_NETWORK, Wiring};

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
    /// The wiring it was worked out on: for each tile, in map order, its
    /// network's number, or [`NO_NETWORK`], and the rest.
    ///
    /// An `Arc` ("atomically reference-counted") is a shared, read-only
    /// value: cloning it copies only a pointer and adds one to a count,
    /// and the value is freed when the last clone goes. So each second's
    /// grid shares the map's kept wiring instead of copying the list of
    /// every tile's network.
    pub(super) wiring: Arc<Wiring>,
    /// For each network, by number, its budget.
    pub(super) budgets: Vec<Budget>,
    /// For each machine slot, whether the machine there has power: first
    /// one per tile, in map order (a structure that draws power), then one
    /// per piece of furniture, by number. A machine idling on its
    /// thermostat has power while its network has any.
    powered: Vec<bool>,
    /// The machines drawing power this second: their slots and watts.
    pub(super) drawing: Vec<(usize, u32)>,
    /// Joules each battery (by piece number) gains, or gives if negative.
    pub(super) flows: Vec<(usize, i64)>,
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

/// A machine that draws power: its slot (see [`PowerGrid`]'s `powered`),
/// its watts and its priority.
#[derive(Clone, Copy)]
struct Load {
    slot: usize,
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
    /// Machines on it idling on their thermostats, by slot.
    idle: Vec<usize>,
}

impl World {
    /// Works out the power grid as it is now, for the coming second, from
    /// the wiring the map keeps (or, if it's out of date, from the wiring
    /// worked out again just for this).
    pub fn power_grid(&self) -> PowerGrid {
        self.with_wiring(|wiring| self.grid_on(wiring))
    }

    /// Calls `f` with the wiring: the kept one, or one worked out now.
    fn with_wiring<R>(&self, f: impl FnOnce(&Arc<Wiring>) -> R) -> R {
        match self.map.wiring() {
            Some(wiring) => f(wiring),
            None => f(&Arc::new(self.work_out_wiring())),
        }
    }

    /// Makes sure the map keeps the wiring as it is now, so the grid
    /// needn't work it out again this second (D90).
    pub(super) fn refresh_wiring(&mut self) {
        if self.map.wiring().is_none() {
            let wiring = self.work_out_wiring();
            self.map.keep_wiring(Arc::new(wiring));
        }
    }

    /// Checks that what the map keeps is what would be worked out afresh
    /// now: its layout, settled air and still heat (see `Map`'s "What a
    /// map keeps"), and the wiring (D90). For tests: the equivalence test
    /// calls it after every command, so a change that forgets to tell the
    /// map what it changed fails there, naming what went stale. It's
    /// `pub` only so integration tests can call it, and hidden from the
    /// docs, since a game never needs it.
    #[doc(hidden)]
    pub fn check_kept(&self) -> Result<(), String> {
        self.map.check_kept()?;
        match self.map.wiring() {
            Some(kept) if **kept != self.work_out_wiring() => {
                Err("the kept wiring isn't what the map gives now".into())
            }
            _ => Ok(()),
        }
    }

    /// The power grid for this second, on `wiring`.
    fn grid_on(&self, wiring: &Arc<Wiring>) -> PowerGrid {
        let mut members: Vec<Members> = (0..wiring.networks).map(|_| Members::default()).collect();
        for machine in &wiring.machines {
            let one = &mut members[machine.network as usize];
            one.supply += machine.supplies_w;
            if machine.draws_w > 0 {
                one.loads.push(Load {
                    slot: machine.tile,
                    watts: machine.draws_w,
                    priority: machine.priority,
                });
            }
        }
        self.gather_furniture(&wiring.network, &mut members);
        let slots = self.map.tile_count() + self.furniture.pieces().len();
        let mut grid = PowerGrid {
            wiring: Arc::clone(wiring),
            budgets: Vec::new(),
            powered: vec![false; slots],
            drawing: Vec::new(),
            flows: Vec::new(),
        };
        for one in members {
            let budget = settle(one, &mut grid);
            grid.budgets.push(budget);
        }
        grid
    }

    /// Works the wiring out from the map: the networks the cable makes,
    /// and every working structure on one that supplies or draws power.
    fn work_out_wiring(&self) -> Wiring {
        let network = wiring::find_networks(&self.map, self.content.cables());
        let count = network.iter().filter(|&&n| n != NO_NETWORK).max();
        // Every tile has a structure; `filter_map` with `?` pairs each
        // with its tile number in one go.
        let structures = self.map.positions().enumerate();
        let structures = structures.filter_map(|(tile, p)| Some((tile, self.structure_at(p)?)));
        // Something broken (worn to nothing, D89) neither supplies nor draws.
        let working = structures.filter(|&(tile, _)| self.map.condition(self.map.pos_of(tile)) > 0);
        let mut wiring = Wiring {
            networks: count.map_or(0, |&n| n as usize + 1),
            ..Wiring::default()
        };
        let supplier = |tile: usize| {
            let p = self.map.pos_of(tile);
            self.structure_at(p).is_some_and(|s| s.supplies_w > 0)
        };
        let on_network = network
            .iter()
            .enumerate()
            .filter(|&(_, &n)| n != NO_NETWORK);
        wiring.cables = on_network.map(|(i, &n)| (i, n, supplier(i))).collect();
        for (tile, s) in working {
            wiring.supplies |= s.supplies_w > 0;
            if network[tile] != NO_NETWORK && (s.supplies_w > 0 || s.draws_w > 0) {
                wiring.machines.push(Machine {
                    tile,
                    network: network[tile],
                    supplies_w: s.supplies_w,
                    draws_w: s.draws_w,
                    priority: s.priority,
                });
            }
        }
        wiring.network = network;
        wiring
    }

    /// Adds every battery bank, and the crank being worked, to the network
    /// of the first of its tiles that has one.
    fn gather_furniture(&self, network: &[u32], members: &mut [Members]) {
        let kinds = self.content.furniture();
        let pieces = self.furniture.pieces().iter().enumerate();
        // Broken furniture (D89) does nothing.
        let pieces = pieces.filter(|(_, piece)| piece.condition > 0);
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
            let slot = self.map.tile_count() + number;
            match (
                kind.draws_w,
                self.warm_enough(piece.at, kind.thermostat_celsius),
            ) {
                (0, _) => {}
                (_, true) => one.idle.push(slot),
                (watts, false) => one.loads.push(Load {
                    slot,
                    watts,
                    priority: kind.priority,
                }),
            }
        }
    }

    /// Whether a thermostat set to `celsius` would leave its machine idle:
    /// the air at `at` is that warm already. No thermostat, or no air to
    /// measure, and it isn't.
    fn warm_enough(&self, at: Pos, celsius: Option<i32>) -> bool {
        let tenths = self.map.temperature(at).map(mk_to_tenths_celsius);
        match (celsius, tenths) {
            (Some(set), Some(now)) => i64::from(now) >= i64::from(set) * 10,
            _ => false,
        }
    }

    /// Whether anything on the ship could give power this second: a
    /// structure supplying it, a battery bank holding charge, or a crank
    /// being worked. If not, the grid has nothing to do.
    pub(super) fn grid_has_power(&self) -> bool {
        let pieces = self.furniture.pieces().iter();
        let charged = pieces.filter(|p| p.condition > 0).any(|p| p.stored_j > 0);
        charged || self.cranking.is_some() || self.with_wiring(|w| w.supplies)
    }

    /// Runs the grid for one second: each battery gains or gives what its
    /// network's budget says, every machine drawing power warms the air
    /// beside it by what it draws, and each scrubber with power turns CO₂
    /// back into O₂ (D79).
    /// Returns the grid it ran, if anything could give power, for wear
    /// (D89) to use.
    pub(super) fn run_grid(&mut self) -> Option<PowerGrid> {
        self.refresh_wiring();
        if !self.grid_has_power() {
            return None;
        }
        let grid = self.power_grid();
        for &(number, joules) in &grid.flows {
            if let Some(piece) = self.furniture.number_mut(number) {
                piece.stored_j = piece.stored_j.saturating_add_signed(joules);
            }
        }
        for &(slot, watts) in &grid.drawing {
            self.work_machine(slot, watts);
        }
        Some(grid)
    }

    /// One second of the machine in `slot` drawing `watts`: their heat goes
    /// into the air beside it, and a scrubber scrubs.
    fn work_machine(&mut self, slot: usize, watts: u32) {
        let tiles = self.map.tile_count();
        let (at, scrubs) = match slot.checked_sub(tiles) {
            None => (self.map.pos_of(slot), 0),
            Some(number) => {
                let piece = &self.furniture.pieces()[number];
                let kind = &self.content.furniture()[usize::from(piece.kind)];
                (piece.at, kind.scrubs_pa_per_s)
            }
        };
        // A machine set into a wall warms the air beside it instead: the
        // first side, north, east, south then west, that has air. With no
        // air anywhere near (a room in vacuum), its own tile's solid part
        // takes the heat.
        let sides = [Dir::North, Dir::East, Dir::South, Dir::West].map(|d| at.step(d));
        let mut into = std::iter::once(at).chain(sides);
        let has_air = |p: &Pos| self.map.air(*p).is_some_and(|a| a.total() > 0);
        let warmed = into.find(has_air).unwrap_or(at);
        self.map.add_heat(warmed, u64::from(watts));
        if scrubs > 0 {
            self.map.convert_air(at, scrubs, true);
        }
    }

    /// Works the hand crank at `at` for `seconds`: its watts go into its
    /// network every second of it (D78). Blacking out stops the work.
    pub(super) fn crank(&mut self, at: Pos, seconds: u64) -> Vec<Event> {
        self.cranking = self.furniture.number_at(&self.map, at);
        let mut events = Vec::new();
        self.pass_seconds(seconds, &mut events);
        self.cranking = None;
        if self.is_conscious() {
            let seconds = u32::try_from(seconds).unwrap_or(u32::MAX);
            events.push(Event::Cranked { at, seconds });
        }
        events
    }

    /// The budget of the network the cable at `p` is on, in `grid`.
    pub fn network_budget<'a>(&self, grid: &'a PowerGrid, p: Pos) -> Option<&'a Budget> {
        let on = *grid.wiring.network.get(self.map.index_of(p)?)?;
        grid.budgets.get(on as usize)
    }

    /// Whether piece of furniture number `number` (a machine, like a
    /// heater) has power, in `grid`: drawing it, or idling on its
    /// thermostat while its network has some.
    pub fn piece_powered(&self, grid: &PowerGrid, number: usize) -> bool {
        let slot = self.map.tile_count() + number;
        grid.powered.get(slot).copied().unwrap_or(false)
    }

    /// For a furniture machine (one that draws power) covering `p`:
    /// whether it has power, in `grid`. `None` for anything else.
    pub fn furniture_powered(&self, grid: &PowerGrid, p: Pos) -> Option<bool> {
        // `?` stops at the first `None`: no furniture, or not a machine.
        self.furniture_kind_at(p).filter(|k| k.draws_w > 0)?;
        let number = self.furniture.number_at(&self.map, p)?;
        Some(self.piece_powered(grid, number))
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
        let conducts = self.content.cables().get(usize::from(kind))?.conducts
            && self.map.cable_condition(p) > 0;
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

    /// Every machine that has power now: structures in map order, then
    /// pieces of furniture, by where they stand.
    pub(super) fn powered_machines(&self) -> Vec<Pos> {
        let grid = self.power_grid();
        let tiles = self.map.tile_count();
        let pieces = self.furniture.pieces();
        // Only the slots with power are turned into places: a slot below
        // `tiles` is a tile, the rest are pieces of furniture by number.
        let on = grid.powered.iter().enumerate().filter(|&(_, &on)| on);
        on.map(|(slot, _)| match slot.checked_sub(tiles) {
            None => self.map.pos_of(slot),
            Some(number) => pieces[number].at,
        })
        .collect()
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
/// power (marked in the grid's `powered` and listed in `drawing`), and
/// what goes into or out of its batteries (added to `flows`).
fn settle(one: Members, grid: &mut PowerGrid) -> Budget {
    let can_give: u64 = one.cells.iter().map(|c| c.rate.min(c.stored)).sum();
    let available = u64::from(one.supply) + can_give;
    // The most important first; among equals, in map order. `Reverse`
    // turns the sort round, so the highest priority comes first.
    let mut loads = one.loads;
    loads.sort_by_key(|l| (Reverse(l.priority), l.slot));
    let mut used: u64 = 0;
    for load in &loads {
        if used + u64::from(load.watts) <= available {
            used += u64::from(load.watts);
            grid.powered[load.slot] = true;
            grid.drawing.push((load.slot, load.watts));
        }
    }
    for &slot in &one.idle {
        grid.powered[slot] = available > 0;
    }
    let surplus = i64::from(one.supply) - i64::try_from(used).unwrap_or(i64::MAX);
    let battery_w = share(&one.cells, surplus, &mut grid.flows);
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
    fn the_wiring_is_kept_until_cable_a_structure_or_a_breakdown_changes_it() {
        let mut world = wired(["   ===", "", ""]);
        world.apply(Command::Wait);
        let kept = world.map.wiring().cloned().expect("kept after a command");
        assert_eq!(*kept, world.work_out_wiring());
        assert_eq!(kept.networks, 1);
        let machines: Vec<usize> = kept.machines.iter().map(|m| m.tile).collect();
        assert_eq!(machines, [3, 5], "the generator and the bulb");
        assert!(kept.supplies);
        // Wearing a little leaves it; breaking or mending changes it.
        world.map.set_condition(BULB, false, 500);
        assert!(world.map.wiring().is_some());
        world.map.set_condition(BULB, false, 0);
        assert!(world.map.wiring().is_none(), "the bulb broke");
        assert!(world.is_unpowered(BULB), "worked out again without it");
        world.refresh_wiring();
        world.map.set_condition(BULB, false, 10);
        assert!(world.map.wiring().is_none(), "mended");
        world.refresh_wiring();
        world.map.set_cable(Pos::new(4, 0, 0), None);
        assert!(world.map.wiring().is_none(), "cable taken up");
        world.refresh_wiring();
        let lamp = world.map.get(Pos::new(1, 0, 0)).unwrap();
        world.map.place(GENERATOR, 0, lamp);
        assert!(world.map.wiring().is_none(), "a structure changed");
        assert!(!world.grid_has_power(), "the generator is gone");
    }

    #[test]
    fn kept_wiring_that_does_not_match_the_map_is_caught() {
        let mut world = wired(["   ===", "", ""]);
        world.apply(Command::Wait);
        assert_eq!(world.check_kept(), Ok(()));
        // As if cable had changed without the map being told.
        world.map.keep_wiring(Arc::new(Wiring::default()));
        let err = world.check_kept().unwrap_err();
        assert!(err.contains("the kept wiring"), "{err}");
    }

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
    /// battery `B` (1 kJ, 50 W), a test crank `K` (20 W), a heater `H`
    /// (50 W, priority 4, thermostat 25 °C) and a scrubber `S` (30 W,
    /// priority 7, 4 Pa a second) on the floor.
    fn powered_room(rows: [&str; 3], wiring: [&str; 3]) -> World {
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp", "G": "generator",
                               "o": "bulb",
                               "B": {{ "structure": "floor", "furniture": "battery" }},
                               "K": {{ "structure": "floor", "furniture": "crank" }},
                               "H": {{ "structure": "floor", "furniture": "heater" }},
                               "S": {{ "structure": "floor", "furniture": "scrubber" }} }},
                  "wiring_legend": {{ "=": "cable" }},
                  "decks": [ {{ "rows": {rows:?}, "wiring": {wiring:?} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), 3)
    }

    /// Sets how many watts every bulb draws, and the lamp, with its
    /// priority (the lamp draws nothing in the test content). The kept
    /// wiring was worked out with the old watts, so it's thrown away.
    fn draws(world: &mut World, bulb_w: u32, lamp: (u32, u8)) {
        let structures = world.content.structures.list_mut();
        for s in structures.iter_mut() {
            match s.id.as_str() {
                "bulb" => s.draws_w = bulb_w,
                "lamp" => (s.draws_w, s.priority) = lamp,
                _ => {}
            }
        }
        world.map.forget_kept();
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

    use crate::heat::HEAT_PER_JOULE;

    #[test]
    fn a_heater_with_power_warms_its_tile_by_every_watt_it_draws() {
        let mut world = powered_room(["##G###", "#H@..#", "######"], ["  =", " ==", ""]);
        let heater = Pos::new(1, 1, 0);
        let (before, added) = (world.map.temperature(heater), world.map.heat_added());
        assert_eq!(added, 0);
        let grid = world.power_grid();
        assert!(world.piece_powered(&grid, 0));
        assert_eq!(grid.drawing, [(world.map.tile_count(), 50)]);
        world.run_grid();
        assert_eq!(world.map.heat_added(), 50 * HEAT_PER_JOULE);
        assert!(world.map.temperature(heater) > before);
    }

    #[test]
    fn a_heater_idles_once_its_tile_is_as_warm_as_its_thermostat() {
        let mut world = powered_room(["##G###", "#H@..#", "######"], ["  =", " ==", ""]);
        let heater = Pos::new(1, 1, 0);
        world
            .map
            .set_temperature(heater, crate::heat::celsius_to_mk(25));
        let grid = world.power_grid();
        assert!(grid.drawing.is_empty(), "warm enough: it draws nothing");
        assert!(world.piece_powered(&grid, 0), "but it's on");
        world.run_grid();
        assert_eq!(world.map.heat_added(), 0);
        // With no power on its network, an idle heater has none either.
        let dead = powered_room(["######", "#H@..#", "######"], ["", " ==", ""]);
        let mut dead = dead;
        dead.map
            .set_temperature(heater, crate::heat::celsius_to_mk(25));
        assert!(!dead.piece_powered(&dead.power_grid(), 0));
        assert!(!dead.piece_powered(&dead.power_grid(), 9), "no such piece");
    }

    #[test]
    fn a_scrubber_turns_the_co2_on_its_tile_back_into_o2() {
        let mut world = powered_room(["##G###", "#S@..#", "######"], ["  =", " ==", ""]);
        let scrubber = Pos::new(1, 1, 0);
        let before = world.map.air(scrubber).unwrap();
        world.run_grid();
        let after = world.map.air(scrubber).unwrap();
        assert_eq!(after.co2, before.co2 - 4);
        assert_eq!(after.o2, before.o2 + 4);
        assert_eq!(world.map.converted().1, 4);
        // When the CO₂ runs out, it scrubs what's left and no more.
        let air = crate::air::Mix { co2: 1, ..before };
        world.map.set_air(scrubber, air);
        world.run_grid();
        assert_eq!(world.map.air(scrubber).unwrap().co2, 0);
        assert_eq!(world.map.converted().1, 5);
    }

    #[test]
    fn a_lamp_in_a_wall_warms_the_air_beside_it() {
        let mut world = powered_room(["##G#o#", "#.@..#", "######"], ["  ===", "", ""]);
        let below = Pos::new(4, 1, 0);
        let before = world.map.temperature(below);
        world.run_grid();
        assert_eq!(world.map.heat_added(), 10 * HEAT_PER_JOULE);
        assert!(
            world.map.temperature(below) > before,
            "the first side with air"
        );
    }

    #[test]
    fn when_power_is_short_the_heater_goes_before_the_scrubber() {
        let mut world = powered_room(["##G###", "#HS@.#", "######"], ["  =", " ==", ""]);
        for s in world.content.structures.list_mut() {
            if s.id == "generator" {
                s.supplies_w = 60;
            }
        }
        world.map.forget_kept(); // worked out with the old supply
        // 60 W: the scrubber (30 W, priority 7) fits; the heater (50 W,
        // priority 4) doesn't.
        let grid = world.power_grid();
        assert!(world.piece_powered(&grid, 1));
        assert!(!world.piece_powered(&grid, 0));
        let heater = Pos::new(1, 1, 0);
        let before = [heater, Pos::new(2, 1, 0)];
        assert_eq!(
            world.power_changes(&before),
            [Event::PoweredDown {
                lights: 0,
                short: true
            }]
        );
    }

    #[test]
    fn with_no_power_anywhere_the_grid_does_nothing() {
        let mut world = powered_room(["######", "#H@..#", "######"], ["", " ==", ""]);
        assert!(!world.grid_has_power());
        world.run_grid();
        assert_eq!(world.map.heat_added(), 0);
        world.furniture.pieces_mut()[0].stored_j = 1;
        assert!(world.grid_has_power(), "a charged battery could give some");
    }

    #[test]
    fn breathing_turns_o2_on_your_tile_into_co2() {
        let mut world = powered_room(["######", "#.@..#", "######"], ["", "", ""]);
        let here = world.player;
        let before = world.map.air(here).unwrap();
        world.apply(Command::Wait);
        // 5 s: 2 of every 3 seconds breathe 1 Pa out.
        let after = world.map.air(here).unwrap();
        let breathed = world.map.converted().0;
        assert!(breathed >= 3, "{breathed}");
        assert!(after.co2 + after.o2 == before.co2 + before.o2);
    }
}
