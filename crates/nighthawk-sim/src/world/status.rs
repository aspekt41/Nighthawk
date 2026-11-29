//! How your body is doing against what's around you (decision D83), for
//! the terminal's character screen (`@`): what you need of the air and
//! the warmth, what you have, and how fast each meter is moving.
//!
//! Part of `World`, as a child module (see `world/build.rs`). The numbers
//! come from the same rules the world runs each second (`body.rs`), so the
//! screen can't disagree with what happens.

use crate::body::{self, Tiredness, Unease};

use super::World;

/// Your needs beside what you're getting, right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyStatus {
    /// The oxygen you're breathing, in pascals: the air on your tile (or
    /// your stasis chamber's air line), or [`body::SAFE_O2_PA`] while a
    /// sealed suit feeds you.
    pub o2_pa: u32,
    /// The CO₂ in the air on your tile, in pascals.
    pub co2_pa: u32,
    /// Whether a sealed suit is feeding you from its canister.
    pub suit_sealed: bool,
    /// How much the breath meter moves each second in this air: up
    /// (recovering), down, or 0.
    pub breath_per_s: i64,
    /// The temperature your body feels, in mK: the air on your tile (or
    /// your stasis chamber's heater), or what vacuum feels like.
    pub feels_mk: u32,
    /// How much the warmth meter moves each second at that temperature.
    pub warmth_per_s: i64,
    /// The heat your body gives off into the air, in watts.
    pub body_heat_w: u64,
    /// How long you've effectively been up: your sleep pressure in seconds
    /// awake.
    pub awake_s: u64,
    pub tiredness: Tiredness,
    /// How much longer everything takes, as a percentage: tiredness and
    /// unease added together (D88).
    pub slowdown_percent: u64,
    /// How uneasy you are, in points, and as a level.
    pub unease: u64,
    pub unease_level: Unease,
    /// How many dark open tiles near you are in sight: what makes unease
    /// rise.
    pub dark_in_view: u32,
    /// How much unease moves each second here: up by the dark tiles in
    /// view, or down where you feel safe.
    pub unease_per_s: i64,
    /// Whether unease falls here: nothing dark in view, or beside your
    /// stasis chamber.
    pub feels_safe: bool,
    /// The two parts of [`BodyStatus::slowdown_percent`]: from tiredness,
    /// and from unease.
    pub tired_slowdown: u64,
    pub unease_slowdown: u64,
    /// The next level of tiredness, and how many more seconds awake until
    /// it, or `None` once you're spent.
    pub next: Option<(Tiredness, u64)>,
    /// Whether you're tired enough to sleep.
    pub can_sleep: bool,
}

/// How a meter moves in one second from the middle, where it can't hit
/// either end: `after(middle) - middle`.
fn rate(full: u32, after: impl Fn(u32) -> u32) -> i64 {
    let middle = full / 2;
    i64::from(after(middle)) - i64::from(middle)
}

impl World {
    /// How your body is doing against what's around you.
    pub fn body_status(&self) -> BodyStatus {
        let air = self.map.air(self.player);
        let o2_pa = if self.suit_sealed {
            body::SAFE_O2_PA
        } else {
            self.ambient_o2()
        };
        let feels_mk = self.feels_like_mk();
        let pressure = self.sleep_pressure;
        let next = body::next_tiredness(pressure);
        BodyStatus {
            o2_pa,
            co2_pa: air.map_or(0, |mix| mix.co2),
            suit_sealed: self.suit_sealed,
            breath_per_s: rate(body::BREATH_FULL, |b| body::breath_after(b, o2_pa)),
            feels_mk,
            warmth_per_s: rate(body::WARMTH_FULL, |w| body::warmth_after(w, Some(feels_mk))),
            body_heat_w: body::BODY_HEAT_W,
            awake_s: pressure / body::AWAKE_RISE,
            tiredness: body::tiredness(pressure),
            slowdown_percent: self.slowdown_percent(),
            unease: self.unease,
            unease_level: self.unease_level(),
            dark_in_view: self.dark_in_view(),
            feels_safe: self.feels_safe(),
            tired_slowdown: body::slowdown_percent(pressure),
            unease_slowdown: body::unease_slowdown(self.unease),
            unease_per_s: if self.feels_safe() {
                -i64::try_from(body::CALMING).unwrap_or(i64::MAX)
            } else {
                i64::from(self.dark_in_view())
            },
            next: next.map(|(level, at)| (level, (at - pressure).div_ceil(body::AWAKE_RISE))),
            can_sleep: pressure >= body::SLEEPY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_file::parse_map_for_tests as parse_map;

    fn room() -> World {
        let rows = ["#####", "#.@.#", "#####"];
        let json = format!(
            r##"{{ "id": "t", "name": "T", "legend": {{ "#": "wall", ".": "floor" }},
                  "decks": [ {{ "rows": {rows:?}, "temperature": 20 }} ] }}"##
        );
        World::new(parse_map(&json).expect("test map is valid"), 1)
    }

    #[test]
    fn in_good_air_and_warmth_both_meters_recover() {
        let world = room();
        let status = world.body_status();
        assert!(status.o2_pa > body::SAFE_O2_PA && !status.suit_sealed);
        assert_eq!(status.breath_per_s, 50);
        assert_eq!(status.feels_mk, crate::heat::celsius_to_mk(20));
        assert_eq!(status.warmth_per_s, 2_000);
        assert_eq!(status.body_heat_w, 100);
        assert_eq!(status.co2_pa, world.map.air(world.player).unwrap().co2);
    }

    #[test]
    fn in_thin_cold_air_both_meters_fall() {
        let mut world = room();
        let thin = crate::air::Mix {
            o2: 4_000,
            ..crate::air::Mix::STANDARD
        };
        world.map.set_air(world.player, thin);
        world
            .map
            .set_temperature(world.player, crate::heat::celsius_to_mk(-20));
        let status = world.body_status();
        assert_eq!(status.breath_per_s, -20, "10 kPa short, over 500");
        assert!(status.warmth_per_s < -270, "{}", status.warmth_per_s);
    }

    #[test]
    fn a_sealed_suit_feeds_you_whatever_the_air() {
        let mut world = room();
        world.suit_sealed = true;
        let status = world.body_status();
        assert_eq!(status.o2_pa, body::SAFE_O2_PA);
        assert_eq!(status.breath_per_s, 50);
    }

    #[test]
    fn tiredness_says_how_long_you_have_been_up_and_what_is_next() {
        let mut world = room();
        let rested = world.body_status();
        assert_eq!(rested.awake_s, 0);
        assert_eq!(rested.next, Some((Tiredness::Tired, 16 * 3600)));
        assert!(!rested.can_sleep);
        world.sleep_pressure = 20 * body::HOUR_AWAKE;
        let tired = world.body_status();
        assert_eq!(tired.awake_s, 20 * 3600);
        assert_eq!(tired.tiredness, Tiredness::Tired);
        assert_eq!(tired.slowdown_percent, 10);
        assert_eq!(tired.next, Some((Tiredness::VeryTired, 4 * 3600)));
        assert!(tired.can_sleep);
        world.sleep_pressure = body::MOST_PRESSURE;
        assert_eq!(world.body_status().next, None);
    }
}
