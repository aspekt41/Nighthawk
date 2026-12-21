//! Sleep: sleep pressure, the slowdown rule and sleeping (decision D80).
//!
//! Part of `World`, as a child module (see `world/build.rs`). Every second
//! you're awake, sleep pressure rises; past each level of tiredness
//! (`body::Tiredness`) everything you do takes longer, which
//! `World::pass_time` applies to every action's time. Sleeping lets the
//! world run on, second by second, while the pressure falls: faster beside
//! a bed than on the floor. You sleep until you're rested, or until
//! something wakes you: any warning (your breath, the cold, air escaping)
//! in the second just slept.

use crate::body::{self, Tiredness};

use super::{Event, World};

impl World {
    /// How much sleep the player needs, in points (D80): 0 when fully
    /// rested, rising by `body::AWAKE_RISE` each second awake, up to
    /// [`crate::MOST_PRESSURE`].
    pub fn sleep_pressure(&self) -> u64 {
        self.sleep_pressure
    }

    /// How tired the player is.
    pub fn tiredness(&self) -> Tiredness {
        body::tiredness(self.sleep_pressure)
    }

    /// One second of sleep pressure: rising while awake, with a `Tired`
    /// event on reaching a new level of tiredness, or falling while
    /// asleep.
    pub(super) fn tire(&mut self, events: &mut Vec<Event>) {
        let before = self.tiredness();
        self.sleep_pressure = match self.asleep {
            Some(rate) => self.sleep_pressure.saturating_sub(rate),
            None => (self.sleep_pressure + body::AWAKE_RISE).min(body::MOST_PRESSURE),
        };
        let now = self.tiredness();
        if now > before {
            events.push(Event::Tired(now));
        }
    }

    /// The event trying to sleep now would give instead of sleep, or
    /// `None` if you'd fall asleep. Front-ends ask before offering it.
    pub fn sleep_blocked(&self) -> Option<Event> {
        if self.sleep_pressure < body::SLEEPY {
            return Some(Event::CannotSleep);
        }
        let frightened = self.unease_level() >= body::Unease::Frightened;
        frightened.then_some(Event::TooFrightenedToSleep)
    }

    /// Sleeps where you are until you're rested, for at most
    /// [`body::LONGEST_SLEEP_S`], or until something wakes you: anything
    /// but the ship's noises happening in a second slept. You must be at
    /// least [`body::SLEEPY`] tired first.
    pub(super) fn sleep(&mut self) -> Vec<Event> {
        if let Some(why_not) = self.sleep_blocked() {
            return vec![why_not];
        }
        let in_bed = self.beside_furniture(|k| u32::from(k.bed)) > 0;
        let rate = if in_bed {
            body::BED_RECOVERY
        } else {
            body::FLOOR_RECOVERY
        };
        self.asleep = Some(rate);
        let (slept, woke_to) = self.sleep_until_woken();
        self.asleep = None;
        let woken = self.sleep_pressure > 0;
        let seconds = u32::try_from(slept).unwrap_or(u32::MAX);
        std::iter::once(Event::Slept { seconds, woken })
            .chain(woke_to)
            .collect()
    }

    /// Runs the world a second at a time while the player sleeps, and
    /// returns how many seconds they slept and what woke them, if
    /// anything did.
    fn sleep_until_woken(&mut self) -> (u64, Vec<Event>) {
        let mut slept = 0;
        while self.sleep_pressure > 0 && slept < body::LONGEST_SLEEP_S {
            let mut second = Vec::new();
            self.pass_seconds(1, &mut second);
            slept += 1;
            // Asleep, you don't hear the ship creak or notice yourself
            // calming down; anything else wakes you.
            second
                .retain(|e| !matches!(e, Event::Ambient(_) | Event::Unease { rising: false, .. }));
            if !second.is_empty() || !self.is_conscious() {
                return (slept, second);
            }
        }
        (slept, Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_file::parse_map_for_tests as parse_map;
    use crate::world::Command;

    /// A lit room, with a test stool `s` (which is a bed) beside where the
    /// player stands if `bed`. It starts at 100 °C: a room this small
    /// against the hull cools fast, and the cold would wake a sleeper
    /// before the tests are done.
    fn room(bed: bool) -> World {
        hot_room(bed, 100)
    }

    /// The same, starting at `celsius`.
    fn hot_room(bed: bool, celsius: i32) -> World {
        let row = if bed { "#s@..#" } else { "#.@..#" };
        drawn(&["##*###", row, "######"], celsius)
    }

    /// A room drawn by `rows`, starting at `celsius`.
    fn drawn(rows: &[&str], celsius: i32) -> World {
        let json = format!(
            r##"{{ "id": "t", "name": "T",
                  "legend": {{ "#": "wall", ".": "floor", "*": "lamp",
                               "s": {{ "structure": "floor", "furniture": "stool" }} }},
                  "decks": [ {{ "rows": {rows:?}, "temperature": {celsius} }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), 5)
    }

    const HOUR: u64 = body::HOUR_AWAKE;

    #[test]
    fn being_awake_builds_sleep_pressure_and_says_when_you_grow_tired() {
        let mut world = room(false);
        world.apply(Command::Wait);
        assert_eq!(world.sleep_pressure(), 5 * body::AWAKE_RISE);
        world.sleep_pressure = 16 * HOUR - 2;
        let events = world.apply(Command::Wait);
        assert!(
            events.contains(&Event::Tired(Tiredness::Tired)),
            "{events:?}"
        );
        assert_eq!(world.tiredness(), Tiredness::Tired);
        world.sleep_pressure = body::MOST_PRESSURE;
        world.apply(Command::Wait);
        assert_eq!(world.sleep_pressure(), body::MOST_PRESSURE, "no higher");
    }

    #[test]
    fn tired_you_are_slower_but_waiting_takes_its_own_time() {
        let mut world = room(false);
        world.sleep_pressure = 48 * HOUR;
        world.apply(Command::Move(crate::pos::Dir::East));
        assert_eq!(
            world.seconds(),
            2 * crate::world::STEP_SECONDS,
            "twice as long"
        );
        world.apply(Command::Wait);
        assert_eq!(world.seconds(), 2 * crate::world::STEP_SECONDS + 5);
    }

    #[test]
    fn you_cannot_sleep_until_you_have_been_up_a_while() {
        let mut world = room(false);
        assert_eq!(world.apply(Command::Sleep), [Event::CannotSleep]);
        assert_eq!(world.seconds(), 0, "no time passes");
    }

    #[test]
    fn sleeping_until_rested_takes_longer_on_the_floor_than_in_a_bed() {
        for (bed, rate) in [(true, body::BED_RECOVERY), (false, body::FLOOR_RECOVERY)] {
            let mut world = room(bed);
            world.sleep_pressure = 4 * HOUR;
            let events = world.apply(Command::Sleep);
            let seconds = (4 * HOUR).div_ceil(rate);
            assert_eq!(
                events,
                [Event::Slept {
                    seconds: u32::try_from(seconds).unwrap(),
                    woken: false
                }],
                "bed: {bed}"
            );
            assert_eq!(world.sleep_pressure(), 0);
            assert_eq!(world.seconds(), seconds);
            assert_eq!(world.asleep, None);
        }
    }

    #[test]
    fn a_warning_wakes_you_before_you_are_rested() {
        let mut world = room(false);
        world.sleep_pressure = 8 * HOUR;
        // Thin air: breath runs down, and its first warning wakes you.
        let thin = crate::air::Mix {
            o2: 10_000,
            ..crate::air::Mix::STANDARD
        };
        for p in world.map.positions().collect::<Vec<_>>() {
            if world.map.get(p).is_some_and(crate::map::Tile::holds_air) {
                world.map.set_air(p, thin);
            }
        }
        let events = world.apply(Command::Sleep);
        assert!(
            matches!(events[0], Event::Slept { woken: true, .. }),
            "{events:?}"
        );
        assert!(events.contains(&Event::Breath(body::BreathLevel::Short)));
        assert!(world.sleep_pressure() > 0);
    }

    #[test]
    fn you_wake_by_yourself_after_sixteen_hours() {
        // Sixteen hours needs a room with air enough to breathe all that
        // time, at the hottest start a map allows, to stay warm through it,
        // and lit end to end, so nothing dark makes you uneasy (D88).
        let rows = [
            "##*######*##",
            "#..........#",
            "#.@........#",
            "#####**#####",
        ];
        let mut world = drawn(&rows, crate::heat::MAX_CELSIUS);
        world.sleep_pressure = body::MOST_PRESSURE;
        let events = world.apply(Command::Sleep);
        let longest = u32::try_from(body::LONGEST_SLEEP_S).unwrap();
        assert_eq!(
            events,
            [Event::Slept {
                seconds: longest,
                woken: true
            }]
        );
    }

    #[test]
    fn a_save_with_too_much_sleep_pressure_is_inconsistent() {
        let mut world = room(false);
        world.sleep_pressure = body::MOST_PRESSURE + 1;
        let error = world.check_consistent().unwrap_err();
        assert!(error.starts_with("sleep pressure"), "{error}");
    }
}
