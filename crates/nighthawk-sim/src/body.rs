//! The player's body: the breath meter (decision D33) and the warmth
//! meter (decision D34).
//!
//! Each meter is a whole number from 0 to "full", and moves once per
//! simulated second. Breath follows the oxygen in the air the player is
//! standing in; warmth follows the air's temperature. Either reaching 0
//! means the player blacks out.
//!
//! These are pure functions of a meter and the air, so they're easy to test
//! on their own; [`crate::World`] calls them each second and keeps the
//! meters.

// --- Breath -----------------------------------------------------------------

/// A full breath meter, shown as 100%.
pub const BREATH_FULL: u32 = 1000;
/// Oxygen partial pressure (Pa) below which breath runs down. Normal air
/// has about 21,300 Pa; 14,000 Pa is like being 3 km up a mountain, where
/// people get breathless but don't pass out.
pub const SAFE_O2_PA: u32 = 14_000;

/// Breathing out (D79): a person turns about 1 kg of O₂ into CO₂ a day,
/// which in a 1 m³ tile is about two-thirds of a pascal a second. The sim
/// works in whole pascals, so you turn 1 Pa of the O₂ on your tile into
/// CO₂ in each of [`BREATHS_OUT_IN`] seconds out of [`BREATH_CYCLE_S`].
pub const BREATHS_OUT_IN: u64 = 2;
/// See [`BREATHS_OUT_IN`].
pub const BREATH_CYCLE_S: u64 = 3;
/// The heat your body gives off, in watts: about what a person at rest
/// does (D83). It goes into the air of your tile every second, so a
/// small sealed room you are in slowly warms. Flat for now; it could
/// rise with work and fall in sleep later.
pub const BODY_HEAT_W: u64 = 100;
/// How fast breath runs down: each second it falls by the oxygen shortfall
/// (Pa) divided by this. In vacuum that's 28 a second, so a full meter
/// lasts about 36 seconds; in thin air it lasts minutes.
const BREATH_LOSS_DIVISOR: u32 = 500;
/// How much breath comes back each second in good air: full in 20 seconds.
pub(crate) const BREATH_RECOVERY: u32 = 50;
/// The warning levels as the meter falls, highest first.
const BREATH_WARNINGS: [(u32, BreathLevel); 3] = [
    (750, BreathLevel::Short),
    (500, BreathLevel::Struggling),
    (250, BreathLevel::Fading),
];

/// Breath levels the player is warned about as their breath runs down,
/// plus recovering from being short of breath.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreathLevel {
    /// Fell to 75%.
    Short,
    /// Fell to 50%.
    Struggling,
    /// Fell to 25%.
    Fading,
    /// Climbed back above 75%.
    Recovered,
}

/// The breath meter after one second breathing air with `o2_pa` pascals of
/// oxygen: up in good air, down by the shortfall in thin air.
pub(crate) fn breath_after(breath: u32, o2_pa: u32) -> u32 {
    if o2_pa >= SAFE_O2_PA {
        (breath + BREATH_RECOVERY).min(BREATH_FULL)
    } else {
        breath.saturating_sub(((SAFE_O2_PA - o2_pa) / BREATH_LOSS_DIVISOR).max(1))
    }
}

/// The warnings for breath going from `before` to `after` in one second.
pub(crate) fn breath_levels(before: u32, after: u32) -> Vec<BreathLevel> {
    levels_crossed(before, after, &BREATH_WARNINGS, BreathLevel::Recovered)
}

// --- Warmth -----------------------------------------------------------------

/// A full warmth meter, shown as 100%. It counts in millionths because it
/// moves slowly: in freezing air it can take hours to run down, which is
/// less than one thousandth a second.
pub const WARMTH_FULL: u32 = 1_000_000;
/// The air temperature (mK) below which warmth runs down: 10 °C. Colder
/// than that, in ordinary clothes, the body loses heat faster than it
/// makes it.
pub const COMFORT_MK: u32 = 283_150;
/// What vacuum feels like, in mK: as cold as 0 °C air. Vacuum doesn't
/// conduct heat, but the body still radiates it away and sweat boils off.
pub const VACUUM_FEELS_LIKE_MK: u32 = 273_150;
/// How fast warmth runs down: each second it falls by how far below
/// [`COMFORT_MK`] the air is (in mK) divided by this. At −20 °C that's 277
/// a second, so a full meter lasts about an hour; at 0 °C about three
/// hours; at −80 °C about twenty minutes.
const WARMTH_LOSS_DIVISOR: u32 = 108;
/// How much warmth comes back each second in comfortable air: full from
/// empty in a little over eight minutes.
pub(crate) const WARMTH_RECOVERY: u32 = 2_000;
/// The warning levels as the meter falls, highest first.
const WARMTH_WARNINGS: [(u32, WarmthLevel); 3] = [
    (750_000, WarmthLevel::Chilled),
    (500_000, WarmthLevel::Numb),
    (250_000, WarmthLevel::Freezing),
];

/// Warmth levels the player is warned about as they get colder, plus
/// warming back up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarmthLevel {
    /// Fell to 75%.
    Chilled,
    /// Fell to 50%.
    Numb,
    /// Fell to 25%.
    Freezing,
    /// Climbed back above 75%.
    Recovered,
}

/// The warmth meter after one second in air at `air_mk` millikelvin, or
/// in vacuum (`None`).
pub(crate) fn warmth_after(warmth: u32, air_mk: Option<u32>) -> u32 {
    let feels_like = air_mk.unwrap_or(VACUUM_FEELS_LIKE_MK);
    if feels_like >= COMFORT_MK {
        (warmth + WARMTH_RECOVERY).min(WARMTH_FULL)
    } else {
        warmth.saturating_sub(((COMFORT_MK - feels_like) / WARMTH_LOSS_DIVISOR).max(1))
    }
}

/// The warnings for warmth going from `before` to `after` in one second.
pub(crate) fn warmth_levels(before: u32, after: u32) -> Vec<WarmthLevel> {
    levels_crossed(before, after, &WARMTH_WARNINGS, WarmthLevel::Recovered)
}

// --- Sleep (D80) ------------------------------------------------------------

/// Sleep pressure is how much sleep you need, counted in points: it rises
/// by this many each second you're awake. So an hour awake is 7200 points.
pub const AWAKE_RISE: u64 = 2;
/// How fast it falls each second you sleep beside a bed: eight hours in a
/// bunk sleeps off sixteen awake.
pub const BED_RECOVERY: u64 = 4;
/// How fast it falls each second you sleep on the floor: worse than a bed,
/// so the same day takes nearly eleven hours to sleep off.
pub const FLOOR_RECOVERY: u64 = 3;
/// One hour awake, in sleep-pressure points.
pub const HOUR_AWAKE: u64 = 3600 * AWAKE_RISE;
/// You can't sleep until you've been up this long: two hours.
pub const SLEEPY: u64 = 2 * HOUR_AWAKE;
/// The most sleep pressure there can be: 72 hours awake. It stops rising
/// there.
pub const MOST_PRESSURE: u64 = 72 * HOUR_AWAKE;
/// The longest a sleep lasts before you wake by yourself: 16 hours.
pub const LONGEST_SLEEP_S: u64 = 16 * 3600;

/// How tired the player is, from rested to spent. Each level past rested
/// makes everything you do take longer: the slowdown rule (D74, D80).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tiredness {
    /// Up less than 16 hours: no slower.
    Rested,
    /// 16 hours: everything takes a tenth longer.
    Tired,
    /// 24 hours: a quarter longer.
    VeryTired,
    /// 36 hours: half as long again.
    Exhausted,
    /// 48 hours or more: twice as long.
    Spent,
}

/// Each level past rested: the sleep pressure it starts at (in hours
/// awake), and how much longer actions take, as a percentage.
const TIREDNESS: [(u64, Tiredness, u64); 4] = [
    (16, Tiredness::Tired, 10),
    (24, Tiredness::VeryTired, 25),
    (36, Tiredness::Exhausted, 50),
    (48, Tiredness::Spent, 100),
];

/// How tired `pressure` sleep pressure makes you.
pub fn tiredness(pressure: u64) -> Tiredness {
    let reached = TIREDNESS
        .iter()
        .rev()
        .find(|&&(hours, _, _)| pressure >= hours * HOUR_AWAKE);
    reached.map_or(Tiredness::Rested, |&(_, level, _)| level)
}

/// The next level of tiredness past `pressure`, and the sleep pressure
/// it starts at, or `None` once you're spent.
pub fn next_tiredness(pressure: u64) -> Option<(Tiredness, u64)> {
    let ahead = TIREDNESS
        .iter()
        .find(|&&(hours, _, _)| pressure < hours * HOUR_AWAKE);
    ahead.map(|&(hours, level, _)| (level, hours * HOUR_AWAKE))
}

/// How much longer actions take at `pressure` sleep pressure, as a
/// percentage: 0 when rested, up to 100 when spent.
pub fn slowdown_percent(pressure: u64) -> u64 {
    let level = tiredness(pressure);
    let found = TIREDNESS.iter().find(|&&(_, l, _)| l == level);
    found.map_or(0, |&(_, _, percent)| percent)
}

// --- Unease (D88) ------------------------------------------------------------

/// The most unease there can be, in points. Each second you're awake it
/// rises by one point for every dark open tile you can see near you, so
/// with sixty in view (a dark hall, no lamp) it fills in an hour.
pub const MOST_UNEASE: u64 = 216_000;
/// How near a dark tile must be to count, in tiles (as the crow flies).
pub const UNEASE_RADIUS: i32 = 6;
/// How fast unease falls each second where nothing you can see is dark,
/// or beside your stasis chamber: half of it in half an hour.
pub const CALMING: u64 = 60;
/// Waking beside your stasis chamber, you're never more uneasy than this:
/// halfway (D88). Calmer than that, you stay as calm as you were.
pub const WAKING_UNEASE: u64 = MOST_UNEASE / 2;

/// How uneasy the player is, from calm to panicked. Each level past calm
/// makes everything you do take longer, as tiredness does, and the two add
/// up (D88). Frightened or worse, you can't sleep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unease {
    /// Under a quarter: no slower.
    Calm,
    /// A quarter: everything takes a tenth longer.
    Uneasy,
    /// Half: a quarter longer.
    Nervous,
    /// Three quarters: half as long again, and too frightened to sleep.
    Frightened,
    /// Nearly full: twice as long.
    Panicked,
}

/// Each level past calm: the share of [`MOST_UNEASE`] it starts at, as a
/// percentage, and how much longer actions take, as a percentage.
const UNEASE: [(u64, Unease, u64); 4] = [
    (25, Unease::Uneasy, 10),
    (50, Unease::Nervous, 25),
    (75, Unease::Frightened, 50),
    (95, Unease::Panicked, 100),
];

/// How uneasy `points` of unease make you.
pub fn unease_level(points: u64) -> Unease {
    let reached = UNEASE
        .iter()
        .rev()
        .find(|&&(percent, _, _)| points * 100 >= percent * MOST_UNEASE);
    reached.map_or(Unease::Calm, |&(_, level, _)| level)
}

/// How much longer actions take at `points` of unease, as a percentage.
pub fn unease_slowdown(points: u64) -> u64 {
    let level = unease_level(points);
    let found = UNEASE.iter().find(|&&(_, l, _)| l == level);
    found.map_or(0, |&(_, _, percent)| percent)
}

/// Unease after one second with `dark` dark open tiles in view: up by one
/// for each, or, with none (or `safe` beside your stasis chamber), down by
/// [`CALMING`].
pub(crate) fn unease_after(points: u64, dark: u32, safe: bool) -> u64 {
    if dark == 0 || safe {
        points.saturating_sub(CALMING)
    } else {
        (points + u64::from(dark)).min(MOST_UNEASE)
    }
}

/// How long an action that takes `seconds` takes at `percent` slower,
/// rounded up: at 10% slower, a 3-second step takes 4.
pub fn slowed(seconds: u64, percent: u64) -> u64 {
    (seconds * (100 + percent)).div_ceil(100)
}

// --- Shared -----------------------------------------------------------------

/// What made the player black out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Breath ran out: not enough oxygen.
    Air,
    /// Warmth ran out: too cold.
    Cold,
}

/// The levels a meter passed going from `before` to `after`: each warning
/// level it fell to, then `recovered` if it climbed back above the first
/// (highest) level.
///
/// It's generic (`<L: Copy>`) so breath and warmth share it, each with its
/// own kind of level. `Copy` lets it hand out copies of the levels in the
/// table.
fn levels_crossed<L: Copy>(before: u32, after: u32, warnings: &[(u32, L)], recovered: L) -> Vec<L> {
    let mut levels: Vec<L> = warnings
        .iter()
        .filter(|&&(at, _)| before > at && after <= at)
        .map(|&(_, level)| level)
        .collect();
    if let Some(&(first, _)) = warnings.first()
        && before <= first
        && after > first
    {
        levels.push(recovered);
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unease_levels_start_at_a_quarter_a_half_three_quarters_and_nearly_full() {
        let at = |percent: u64| unease_level(MOST_UNEASE * percent / 100);
        assert_eq!(at(0), Unease::Calm);
        assert_eq!(at(24), Unease::Calm);
        assert_eq!(at(25), Unease::Uneasy);
        assert_eq!(at(50), Unease::Nervous);
        assert_eq!(at(75), Unease::Frightened);
        assert_eq!(at(95), Unease::Panicked);
        let slower = [0, 25, 50, 75, 95].map(|p| unease_slowdown(MOST_UNEASE * p / 100));
        assert_eq!(slower, [0, 10, 25, 50, 100]);
    }

    #[test]
    fn unease_rises_with_the_dark_and_falls_where_it_is_safe() {
        assert_eq!(unease_after(100, 7, false), 107);
        assert_eq!(
            unease_after(MOST_UNEASE, 7, false),
            MOST_UNEASE,
            "no higher"
        );
        assert_eq!(unease_after(100, 0, false), 100 - CALMING);
        assert_eq!(
            unease_after(100, 7, true),
            100 - CALMING,
            "safe beside the chamber"
        );
        assert_eq!(unease_after(10, 0, false), 0, "no lower");
    }
    use crate::heat::celsius_to_mk;

    #[test]
    fn tiredness_comes_in_steps_each_slower_than_the_last() {
        let hours = |h: u64| h * HOUR_AWAKE;
        let cases = [
            (0, Tiredness::Rested, 0),
            (hours(16) - 1, Tiredness::Rested, 0),
            (hours(16), Tiredness::Tired, 10),
            (hours(24), Tiredness::VeryTired, 25),
            (hours(36), Tiredness::Exhausted, 50),
            (hours(48), Tiredness::Spent, 100),
            (MOST_PRESSURE, Tiredness::Spent, 100),
        ];
        for (pressure, level, percent) in cases {
            assert_eq!(tiredness(pressure), level, "{pressure}");
            assert_eq!(slowdown_percent(pressure), percent, "{pressure}");
        }
        assert!(Tiredness::Tired < Tiredness::Spent);
    }

    #[test]
    fn a_slowed_action_takes_longer_rounded_up() {
        assert_eq!(slowed(3, 0), 3);
        assert_eq!(slowed(3, 10), 4);
        assert_eq!(slowed(60, 25), 75);
        assert_eq!(slowed(40, 100), 80);
    }

    #[test]
    fn a_bed_sleeps_off_a_day_in_eight_hours_and_the_floor_in_under_eleven() {
        let day = 16 * HOUR_AWAKE;
        assert_eq!(day / BED_RECOVERY, 8 * 3600);
        assert!(day / FLOOR_RECOVERY < 11 * 3600);
    }

    /// Seconds for a full warmth meter to run out in air at `air` mK (or
    /// in vacuum, for `None`).
    fn seconds_to_freeze(air: Option<u32>) -> u32 {
        let mut warmth = WARMTH_FULL;
        let mut seconds = 0;
        while warmth > 0 {
            warmth = warmth_after(warmth, air);
            seconds += 1;
        }
        seconds
    }

    #[test]
    fn breath_runs_down_in_thin_air_and_comes_back_in_good_air() {
        assert_eq!(breath_after(1000, SAFE_O2_PA), 1000);
        assert_eq!(breath_after(900, 21_000), 950);
        assert_eq!(breath_after(1000, 0), 972, "vacuum: 28 a second");
        assert_eq!(breath_after(1000, SAFE_O2_PA - 1), 999, "at least 1");
        assert_eq!(breath_after(10, 0), 0, "never below empty");
    }

    #[test]
    fn breath_levels_mark_each_level_once() {
        use BreathLevel::*;
        assert_eq!(breath_levels(1000, 760), vec![]);
        assert_eq!(breath_levels(760, 750), vec![Short]);
        assert_eq!(breath_levels(800, 400), vec![Short, Struggling]);
        assert_eq!(breath_levels(740, 790), vec![Recovered]);
        assert_eq!(breath_levels(800, 1000), vec![], "already above");
    }

    #[test]
    fn warmth_lasts_about_an_hour_at_minus_20() {
        let seconds = seconds_to_freeze(Some(celsius_to_mk(-20)));
        assert!((3500..=3700).contains(&seconds), "{seconds} s");
    }

    #[test]
    fn colder_air_freezes_you_faster() {
        let freezing = seconds_to_freeze(Some(celsius_to_mk(0)));
        let bitter = seconds_to_freeze(Some(celsius_to_mk(-80)));
        assert!(
            (10_000..=12_000).contains(&freezing),
            "{freezing} s at 0 °C"
        );
        assert!((1_100..=1_300).contains(&bitter), "{bitter} s at -80 °C");
    }

    #[test]
    fn vacuum_chills_you_like_freezing_air() {
        let zero_celsius = Some(crate::heat::ZERO_CELSIUS_MK);
        assert_eq!(seconds_to_freeze(None), seconds_to_freeze(zero_celsius));
    }

    #[test]
    fn warmth_comes_back_in_comfortable_air() {
        assert_eq!(warmth_after(0, Some(COMFORT_MK)), WARMTH_RECOVERY);
        assert_eq!(
            warmth_after(WARMTH_FULL - 1, Some(celsius_to_mk(20))),
            WARMTH_FULL
        );
        assert_eq!(warmth_after(500, Some(COMFORT_MK - 1)), 499, "at least 1");
    }

    #[test]
    fn warmth_levels_mark_each_level_once() {
        use WarmthLevel::*;
        assert_eq!(warmth_levels(800_000, 750_000), vec![Chilled]);
        assert_eq!(
            warmth_levels(800_000, 200_000),
            vec![Chilled, Numb, Freezing]
        );
        assert_eq!(warmth_levels(700_000, 760_000), vec![Recovered]);
        assert_eq!(warmth_levels(900_000, 899_000), vec![]);
    }

    #[test]
    fn a_meter_with_no_warning_levels_never_reports_any() {
        let none: [(u32, Cause); 0] = [];
        assert_eq!(levels_crossed(10, 0, &none, Cause::Air), vec![]);
    }
}
