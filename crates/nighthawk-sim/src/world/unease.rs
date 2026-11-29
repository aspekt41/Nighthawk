//! Unease (decision D88): the dark around you wears on your nerves.
//!
//! Part of `World`, as a child module (see `world/build.rs`). Each second
//! you're awake, unease rises by one point for every open tile near you
//! (within [`body::UNEASE_RADIUS`]) that you can see but that is dark; a
//! lamp lights some of them, and a lit room with its door shut leaves
//! none, so there it falls. Beside your stasis chamber it falls too. Past
//! each level everything takes longer, on top of tiredness.

use crate::body::{self, Unease};

use super::{Event, World};

impl World {
    /// How uneasy the player is, in points: 0 when calm, up to
    /// [`crate::MOST_UNEASE`].
    pub fn unease(&self) -> u64 {
        self.unease
    }

    /// How uneasy the player is, as a level.
    pub fn unease_level(&self) -> Unease {
        body::unease_level(self.unease)
    }

    /// How many open tiles near the player they can see but that are
    /// dark, as of the last command: what makes unease rise.
    pub fn dark_in_view(&self) -> u32 {
        self.view.dark_near()
    }

    /// Whether the player is somewhere unease falls: nothing dark in
    /// view, or beside their stasis chamber.
    pub fn feels_safe(&self) -> bool {
        self.dark_in_view() == 0 || self.beside_lifepod()
    }

    /// One second of unease, with an event when it reaches another level,
    /// up or down.
    pub(super) fn feel_uneasy(&mut self, events: &mut Vec<Event>) {
        let before = self.unease_level();
        let safe = self.beside_lifepod();
        self.unease = body::unease_after(self.unease, self.dark_in_view(), safe);
        let now = self.unease_level();
        if now != before {
            events.push(Event::Unease {
                level: now,
                rising: now > before,
            });
        }
    }

    /// Coming to beside your stasis chamber, you're no worse than halfway
    /// uneasy, and no better than you were (D88).
    pub(super) fn calm_on_waking(&mut self) {
        self.unease = self.unease.min(body::WAKING_UNEASE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_file::parse_map_for_tests as parse_map;
    use crate::world::Command;

    /// A room drawn by `rows` (`*` a lamp in the wall, `P` the two tiles
    /// of a pod that revives you), warm and well aired.
    fn drawn(rows: &[&str]) -> World {
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp",
                               "P": {{ "structure": "floor", "furniture": "pod" }} }},
                  "decks": [ {{ "rows": {rows:?}, "temperature": 20 }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), 9)
    }

    /// A dark hall: you see only the tiles beside you, and the rest of
    /// the open floor in view is dark.
    fn dark_hall() -> World {
        drawn(&[
            "#########",
            "#.......#",
            "#...@...#",
            "#.......#",
            "#########",
        ])
    }

    #[test]
    fn in_the_dark_unease_rises_by_each_dark_tile_in_view() {
        let mut world = dark_hall();
        let dark = world.dark_in_view();
        assert!(dark > 10, "{dark}");
        assert!(!world.feels_safe());
        world.apply(Command::Wait);
        assert_eq!(world.unease(), 5 * u64::from(dark));
    }

    #[test]
    fn in_a_lit_room_with_nothing_dark_in_view_it_falls() {
        let mut world = drawn(&["##*##", "#.@.#", "##*##"]);
        assert_eq!(world.dark_in_view(), 0);
        world.unease = 1000;
        world.apply(Command::Wait);
        assert_eq!(world.unease(), 1000 - 5 * body::CALMING);
    }

    #[test]
    fn beside_your_stasis_chamber_it_falls_even_in_the_dark() {
        let mut world = drawn(&[
            "#########",
            "#.......#",
            "#..@PP..#",
            "#.......#",
            "#########",
        ]);
        assert!(world.dark_in_view() > 0 && world.feels_safe());
        world.unease = 1000;
        world.apply(Command::Wait);
        assert_eq!(world.unease(), 1000 - 5 * body::CALMING);
    }

    #[test]
    fn reaching_a_level_says_so_and_calming_down_says_so_too() {
        let mut world = dark_hall();
        world.unease = body::MOST_UNEASE / 4 - 1;
        let events = world.apply(Command::Wait);
        let uneasy = Event::Unease {
            level: Unease::Uneasy,
            rising: true,
        };
        assert!(events.contains(&uneasy), "{events:?}");
        let mut world = drawn(&["##*##", "#.@.#", "##*##"]);
        world.unease = body::MOST_UNEASE / 4;
        let events = world.apply(Command::Wait);
        let calm = Event::Unease {
            level: Unease::Calm,
            rising: false,
        };
        assert!(events.contains(&calm), "{events:?}");
    }

    #[test]
    fn tiredness_and_unease_slow_you_together() {
        let mut world = drawn(&["##*##", "#.@.#", "##*##"]);
        world.sleep_pressure = 16 * body::HOUR_AWAKE; // 10% slower
        world.unease = body::MOST_UNEASE * 3 / 4 + 1000; // 50% slower
        assert_eq!(world.slowdown_percent(), 60);
        world.apply(Command::Move(crate::pos::Dir::East));
        assert_eq!(
            world.seconds(),
            body::slowed(crate::world::STEP_SECONDS, 60)
        );
    }

    #[test]
    fn frightened_you_cannot_sleep() {
        let mut world = dark_hall();
        world.sleep_pressure = 20 * body::HOUR_AWAKE;
        world.unease = body::MOST_UNEASE * 3 / 4;
        assert_eq!(world.apply(Command::Sleep), [Event::TooFrightenedToSleep]);
        assert_eq!(world.seconds(), 0);
    }

    #[test]
    fn waking_at_your_chamber_you_are_at_worst_half_uneasy() {
        for (before, after) in [(body::MOST_UNEASE, body::WAKING_UNEASE), (100, 100)] {
            let mut world = dark_hall();
            world.unease = before;
            world.calm_on_waking();
            assert_eq!(world.unease(), after);
        }
    }

    #[test]
    fn a_save_with_too_much_unease_is_inconsistent() {
        let mut world = dark_hall();
        world.unease = body::MOST_UNEASE + 1;
        let error = world.check_consistent().unwrap_err();
        assert!(error.starts_with("unease"), "{error}");
    }

    #[test]
    fn calming_down_in_your_sleep_does_not_wake_you() {
        let mut world = drawn(&["##*##", "#.@.#", "##*##"]);
        world.sleep_pressure = body::SLEEPY;
        world.unease = body::MOST_UNEASE / 4;
        let events = world.apply(Command::Sleep);
        assert!(
            matches!(events[..], [Event::Slept { woken: false, .. }]),
            "{events:?}"
        );
        assert_eq!(world.unease_level(), Unease::Calm);
    }
}
