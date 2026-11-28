//! The crafts batch of M2.11b (decision D70), on the real content: tools
//! (a knife, a hacksaw, a soldering iron, a welding torch), components
//! (pipe, fasteners, sealant tape, insulated cable, a circuit board, a
//! fuse, a glass lens), a work lamp and a makeshift cell; a SAW quality
//! that cuts doors as a laser does; welding; and new salvage.

mod common;

use nighthawk_sim::{Blocked, Command, Gear, Pos, PowerAct, World, blocked};

/// A workshop on the real content, with `middle` as its middle row
/// (the room) and `top` as the row above: you stand at `@` in a jumpsuit
/// and a sling pack, beside a locker `L` holding `stock` (JSON item
/// entries). `D` is a door, `X` a hull breach, `E` an emergency light,
/// `WW` a workbench and `#` a bulkhead. The room is walled in bulkheads
/// inside the hull `H`,
/// so no heat leaks out of it to space over the hours of crafting (D34):
/// a room against the hull this small would freeze.
fn workshop(top: &str, middle: &str, stock: &str) -> World {
    let rows = ["HHHHHHHH", "H######H", top, middle, "H######H", "HHHHHHHH"];
    let json = format!(
        r##"{{ "id": "workshop", "name": "Workshop",
             "player_wears": [ {{ "item": "jumpsuit" }}, {{ "item": "sling_pack" }} ],
             "legend": {{ "H": "hull_plating", "#": "bulkhead", ".": "deck_plating",
                 "@": "deck_plating", "D": "door", "X": "hull_breach", "E": "emergency_light",
                 "W": {{ "structure": "deck_plating", "furniture": "workbench" }},
                 "P": {{ "structure": "deck_plating", "furniture": "your_stasis_chamber" }},
                 "L": {{ "structure": "deck_plating", "furniture": "locker",
                         "contents": [ {stock} ] }} }},
             "decks": [ {{ "name": "Workshop", "rows": {rows:?} }} ] }}"##
    );
    World::new(common::parse(&json), 1)
}

fn action(world: &World, id: &str) -> u16 {
    world.content().action_index(id).unwrap()
}

/// Takes everything out of the locker at `at`.
fn take_out(world: &mut World, at: Pos) {
    world.apply(Command::Interact {
        at,
        action: action(world, "take_out"),
    });
}

/// Makes the craft with id `id`, checking nothing blocks it.
fn craft(world: &mut World, id: &str) {
    let i = world.content().crafts().iter().position(|c| c.id == id);
    let number = u16::try_from(i.unwrap_or_else(|| panic!("no craft {id:?}"))).unwrap();
    assert_eq!(world.craft_blocked(number), None, "{id}");
    world.apply(Command::Craft(number));
}

/// Where the carried item with id `id` is.
fn carried(world: &World, id: &str) -> nighthawk_sim::ItemPath {
    let kind = world.item_type_index(id).unwrap();
    let found = world
        .carried()
        .into_iter()
        .find(|(_, item)| item.kind == kind);
    found.unwrap_or_else(|| panic!("not carrying a {id}")).0
}

const LOCKER: Pos = Pos::new(2, 3, 0);

#[test]
fn every_new_craft_can_be_made_in_turn_from_salvage_and_hand_tools() {
    let stock = r#"{ "item": "scrap", "material": "aluminium_alloy", "count": 30 },
        { "item": "scrap", "material": "polyester", "count": 8 },
        { "item": "scrap", "material": "copper", "count": 4 },
        { "item": "scrap", "material": "glass", "count": 6 },
        { "item": "salvaged_circuitry", "count": 2 }, { "item": "battery_paste" },
        { "item": "screwdriver" }, { "item": "makeshift_hammer" },
        { "item": "power_cell", "charge_percent": 100 }"#;
    let mut world = workshop("H######H", "H#L@..#H", stock);
    take_out(&mut world, LOCKER);
    let first = ["shiv", "rags", "rags", "rags", "rags", "cordage"];
    let parts = [
        "sealant_tape",
        "sealant_tape",
        "wire",
        "wire",
        "wire",
        "wire",
        "wire",
    ];
    let more = [
        "insulated_cable",
        "insulated_cable",
        "insulated_cable",
        "soldering_iron",
    ];
    for id in first.iter().chain(&parts).chain(&more) {
        craft(&mut world, id);
    }
    // The soldering iron comes without a cell: load the one you carry.
    let iron = carried(&world, "soldering_iron");
    world.apply(Command::Power {
        item: Gear::Carried(iron),
        act: PowerAct::Reload,
    });
    let electronics = ["circuit_board", "fuse", "glass_lens", "glass_lens"];
    let metalwork = ["metal_plate", "metal_plate", "metal_pipe", "fasteners"];
    let tools = [
        "hacksaw",
        "knife",
        "work_lamp",
        "makeshift_cell",
        "welding_torch",
    ];
    for id in electronics.iter().chain(&metalwork).chain(&tools) {
        craft(&mut world, id);
    }
    assert_eq!(world.tool_level("SAW"), 2);
    assert_eq!(world.tool_level("CUT"), 2, "the knife");
    assert_eq!(world.tool_level("WELD"), 1);
    let cell = world.carried().into_iter().map(|(_, item)| item);
    let made_cell = world.item_type_index("makeshift_cell").unwrap();
    let cell = cell.into_iter().find(|i| i.kind == made_cell).unwrap();
    assert_eq!(cell.charge_j, 0, "it comes empty");
}

#[test]
fn a_hand_lamp_and_a_spare_oxygen_canister_are_made_of_the_pipe_and_empty() {
    // M2.12 (decision D73): both from parts made earlier, with a
    // screwdriver.
    let stock = r#"{ "item": "metal_pipe", "material": "aluminium_alloy", "count": 2 },
        { "item": "glass_lens" }, { "item": "insulated_cable" },
        { "item": "fasteners", "count": 2 }, { "item": "sealant_tape" },
        { "item": "screwdriver" }"#;
    let mut world = workshop("H######H", "H#L@..#H", stock);
    take_out(&mut world, LOCKER);
    craft(&mut world, "hand_lamp");
    craft(&mut world, "oxygen_canister");
    let materials = world.content().materials();
    let aluminium = materials.iter().position(|m| m.id == "aluminium_alloy");
    let made = |id: &str| {
        let kind = world.item_type_index(id).unwrap();
        let found = world.carried().into_iter().find(|(_, i)| i.kind == kind);
        found.unwrap_or_else(|| panic!("no {id}")).1
    };
    let lamp = made("hand_lamp");
    assert_eq!(usize::from(lamp.material), aluminium.unwrap(), "the pipe's");
    assert!(lamp.cell.is_none(), "it comes without a cell");
    assert_eq!(made("oxygen_canister").o2_ml, 0, "it comes empty");
}

#[test]
fn a_makeshift_cell_fits_a_hand_lamp_and_survives_reloading_the_game() {
    let stock = r#"{ "item": "hand_lamp" }, { "item": "battery_paste" }, { "item": "wire", "count": 2 }, { "item": "sealant_tape" }"#;
    let mut world = workshop("H#.PP.#H", "H#L@..#H", stock);
    take_out(&mut world, LOCKER);
    craft(&mut world, "makeshift_cell");
    let chamber = Pos::new(3, 2, 0);
    world.apply(Command::Store {
        item: carried(&world, "makeshift_cell"),
        into: nighthawk_sim::Place::Furniture(chamber),
    });
    for _ in 0..120 {
        world.apply(Command::Wait);
    }
    take_out(&mut world, chamber);
    for act in [PowerAct::Reload, PowerAct::Switch] {
        let item = Gear::Carried(carried(&world, "hand_lamp"));
        world.apply(Command::Power { item, act });
    }
    let world = nighthawk_sim::load_from_str(&nighthawk_sim::save_to_string(&world)).unwrap();
    let lamp = world.carried().into_iter().find(|(_, i)| i.on).unwrap().1;
    assert_eq!(world.charge(lamp), Some((59_980, 60_000)));
}

#[test]
fn a_hacksaw_cuts_an_aluminium_door_with_no_power() {
    // SAW 2 does what LASER 1 does to a door, with no cell to run down (D70).
    let door = Pos::new(4, 3, 0);
    let rag = r#"{ "item": "rag" }"#;
    let empty_handed = workshop("H######H", "H#L@D.#H", rag);
    let cut = action(&empty_handed, "cut");
    let laser = empty_handed.content().quality_index("LASER").unwrap();
    assert_eq!(
        blocked(&empty_handed, door, cut),
        Some(Blocked::Needs {
            quality: laser,
            level: 1
        }),
        "with neither, it asks for the first it lists"
    );
    let mut world = workshop("H######H", "H#L@D.#H", r#"{ "item": "hacksaw" }"#);
    assert_eq!(
        blocked(&world, door, cut),
        None,
        "the hacksaw in the locker"
    );
    world.apply(Command::Interact {
        at: door,
        action: cut,
    });
    assert_eq!(world.structure_at(door).unwrap().id, "damaged_door");
}

#[test]
fn a_welding_torch_seals_a_breach_with_a_plate_in_ninety_seconds_on_its_cell() {
    let stock = r#"{ "item": "welding_torch", "charge_percent": 100 },
        { "item": "metal_plate" }"#;
    // The breach is above and to your right, walled off from your room,
    // so the air stays while you work.
    let mut world = workshop("H###X##H", "H#L@#.#H", stock);
    let breach = Pos::new(4, 2, 0);
    take_out(&mut world, LOCKER);
    let before = world.seconds();
    world.apply(Command::Interact {
        at: breach,
        action: action(&world, "weld"),
    });
    assert_eq!(world.seconds() - before, 90);
    assert_eq!(world.structure_at(breach).unwrap().id, "hull_plating");
    let torch = world.item_type_index("welding_torch").unwrap();
    let (_, torch) = world
        .carried()
        .into_iter()
        .find(|(_, item)| item.kind == torch)
        .unwrap();
    let left = torch.cell.as_ref().unwrap().charge_j;
    assert_eq!(left, 300_000 - 800 * 90, "800 W for the 90 s it worked");
}

#[test]
fn an_emergency_light_comes_apart_into_battery_paste_glass_and_copper() {
    let mut world = workshop("H##E###H", "H#L@..#H", r#"{ "item": "screwdriver" }"#);
    take_out(&mut world, LOCKER);
    let light = Pos::new(3, 2, 0);
    world.apply(Command::Interact {
        at: light,
        action: action(&world, "dismantle"),
    });
    assert_eq!(world.structure_at(light).unwrap().id, "bulkhead");
    let world = nighthawk_sim::load_from_str(&nighthawk_sim::save_to_string(&world)).unwrap();
    let given: Vec<&str> = world
        .items_at(world.player())
        .map(|item| world.item_types()[usize::from(item.kind)].id.as_str())
        .collect();
    assert_eq!(given, ["battery_paste", "scrap", "scrap"]);
}

#[test]
fn at_the_workbench_a_circuit_board_takes_half_the_time_and_half_the_power() {
    // Decision D71: the workbench makes crafts within reach twice as fast,
    // and the soldering iron works only for the shorter time.
    let stock = r#"{ "item": "soldering_iron", "charge_percent": 100 },
        { "item": "salvaged_circuitry", "count": 2 },
        { "item": "wire", "material": "copper" }"#;
    let mut world = workshop("H#.WW.#H", "H#L@..#H", stock);
    assert_eq!(world.workbench().map(|b| b.id.as_str()), Some("workbench"));
    take_out(&mut world, LOCKER);
    let before = world.seconds();
    craft(&mut world, "circuit_board");
    assert_eq!(world.seconds() - before, 300, "10 min at half");
    let iron = world.item_type_index("soldering_iron").unwrap();
    let (_, iron) = world
        .carried()
        .into_iter()
        .find(|(_, item)| item.kind == iron)
        .unwrap();
    let left = iron.cell.as_ref().unwrap().charge_j;
    assert_eq!(left, 300_000 - 20 * 300, "20 W for 5 minutes");
}

#[test]
fn a_stasis_chamber_taken_apart_gives_salvaged_circuitry() {
    let mut world = common::start_world(1);
    let gear_locker = Pos::new(7, 4, 0);
    world.apply(Command::Move(nighthawk_sim::Dir::NorthWest));
    world.apply(Command::Move(nighthawk_sim::Dir::NorthWest));
    take_out(&mut world, gear_locker); // the screwdriver
    // North to the row of chambers along the top wall.
    for _ in 0..3 {
        world.apply(Command::Move(nighthawk_sim::Dir::North));
    }
    let chamber = Pos::new(13, 1, 0);
    for _ in 0..4 {
        world.apply(Command::Move(nighthawk_sim::Dir::East));
    }
    assert_eq!(world.player(), Pos::new(12, 2, 0));
    world.apply(Command::Interact {
        at: chamber,
        action: action(&world, "dismantle"),
    });
    let circuitry = world.item_type_index("salvaged_circuitry").unwrap();
    assert!(world.items_at(chamber).any(|item| item.kind == circuitry));
}
