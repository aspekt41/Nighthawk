//! Watts against draw with the shipped content (M3.3, decision D78): a
//! hand crank and a battery bank keep an emergency light going with no
//! generator, and the generator's network adds up what it wants.

mod common;

use nighthawk_sim::{CableState, Command, Event, Pos, World};

/// A lit workshop: an emergency light `l` in the top wall, wired to a
/// battery bank `B` and a hand crank `K` on the floor, and no generator.
///
/// ```text
/// #E##l#
/// #BK@.#
/// ######
/// ```
fn workshop() -> World {
    let rows = ["#E##l#", "#BK@.#", "######"];
    let json = format!(
        r##"{{ "id": "w", "name": "W", "player_wears": [ {{ "item": "jumpsuit" }} ],
             "legend": {{ "#": "bulkhead", ".": "deck_plating", "@": "deck_plating",
                          "E": "emergency_light",
                          "l": "circuit_light",
                          "B": {{ "structure": "deck_plating", "furniture": "battery_bank" }},
                          "K": {{ "structure": "deck_plating", "furniture": "hand_crank" }} }},
             "wiring_legend": {{ "=": "cable" }},
             "decks": [ {{ "rows": {rows:?}, "wiring": ["    =", " ====", ""] }} ] }}"##
    );
    World::new(common::parse(&json), 1)
}

const LIGHT: Pos = Pos::new(4, 0, 0);
const CRANK: Pos = Pos::new(2, 1, 0);

#[test]
fn cranking_lights_the_lamp_and_charges_the_battery_bank_with_the_rest() {
    let mut world = workshop();
    assert!(world.is_unpowered(LIGHT), "nothing supplies the network");
    let crank = world.content().action_index("crank").unwrap();
    let events = world.apply(Command::Interact {
        at: CRANK,
        action: crank,
    });
    assert!(events.contains(&Event::Cranked {
        at: CRANK,
        seconds: 300
    }));
    // Five minutes at 75 W, less the light's 15 W: 18 kJ stored.
    assert_eq!(world.furniture()[0].stored_j, 18_000);
    assert!(events.contains(&Event::Powered { lights: 1 }));
    // The bank keeps the light on afterwards, for twenty minutes.
    let grid = world.power_grid();
    assert_eq!(
        world.cable_state(&grid, LIGHT),
        Some(CableState::OnBatteries)
    );
    let budget = world.network_budget(&grid, LIGHT).unwrap();
    assert_eq!((budget.battery_w, budget.capacity_j), (-15, 240_000));
}

#[test]
fn at_the_start_the_generators_network_wants_twenty_watts_and_has_none() {
    let world = common::start_world(1);
    let grid = world.power_grid();
    let budget = world.network_budget(&grid, Pos::new(30, 9, 0)).unwrap();
    assert_eq!(budget.supply_w, 0, "blown at the start");
    assert_eq!(budget.demand_w, 20, "its light and the readout");
}

/// A small sealed room at 10 °C with a running emergency generator `G` and
/// an emergency light `l` in its walls, and on its floor what `machines`
/// draws (`H` a space heater, `S` an oxygen scrubber), all wired up.
///
/// ```text
/// #G##l#
/// #HS@.#
/// ######
/// ```
fn heated_room(machines: &str) -> World {
    let rows = ["#G##l#", format!("#{machines}@.#").leak(), "######"];
    let json = format!(
        r##"{{ "id": "h", "name": "H", "player_wears": [ {{ "item": "jumpsuit" }} ],
             "legend": {{ "#": "bulkhead", ".": "deck_plating", "@": "deck_plating",
                          "G": "emergency_generator", "l": "circuit_light",
                          "H": {{ "structure": "deck_plating", "furniture": "space_heater" }},
                          "S": {{ "structure": "deck_plating", "furniture": "oxygen_scrubber" }} }},
             "wiring_legend": {{ "=": "cable" }},
             "decks": [ {{ "rows": {rows:?}, "temperature": 10,
                          "wiring": [" =  =", " ===="] }} ] }}"##
    );
    World::new(common::parse(&json), 1)
}

#[test]
fn a_space_heater_warms_a_room_and_cuts_out_at_twenty_degrees() {
    let mut world = heated_room("H.");
    let heater = Pos::new(1, 1, 0);
    let start = world.map().temperature(heater).unwrap();
    for _ in 0..12 {
        world.apply(Command::Wait);
    }
    let warmer = world.map().temperature(heater).unwrap();
    assert!(warmer > start + 5_000, "a minute: {start} to {warmer} mK");
    assert!(world.map().heat_added() > 0);
    // Left on, it cuts out at its thermostat. In a room this small your
    // own body heat (100 W, D83) then warms it further by itself.
    for _ in 0..240 {
        world.apply(Command::Wait);
    }
    let held = world.map().temperature(heater).unwrap();
    let twenty = nighthawk_sim::celsius_to_mk(20);
    assert!(held > twenty, "{held} mK");
    let grid = world.power_grid();
    let budget = world.network_budget(&grid, Pos::new(1, 0, 0)).unwrap();
    assert_eq!(budget.used_w, 15, "only the light: the heater idles");
}

#[test]
fn the_generator_cannot_run_a_heater_and_a_scrubber_so_the_heater_browns_out() {
    let world = heated_room("HS");
    let grid = world.power_grid();
    assert!(world.piece_powered(&grid, 1), "the scrubber matters more");
    assert!(!world.piece_powered(&grid, 0), "the heater doesn't fit");
    let budget = world.network_budget(&grid, Pos::new(1, 0, 0)).unwrap();
    assert_eq!(
        (budget.supply_w, budget.demand_w, budget.used_w),
        (400, 465, 165)
    );
}
