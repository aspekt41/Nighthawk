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
