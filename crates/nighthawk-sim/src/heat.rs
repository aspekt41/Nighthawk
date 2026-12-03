//! Heat: how warm the air in each tile is (decision D34).
//!
//! Every tile with air in it stores its *heat* as a whole number: the
//! tile's air pressure in pascals times its temperature in millikelvin
//! (thousandths of a degree above absolute zero). Air at a given
//! temperature holds heat in proportion to how much of it there is, so
//! this is a measure of energy, and storing it (rather than a temperature)
//! means heat is only ever *moved*, never created or destroyed by
//! rounding: the same trick as the air (D28). A tile's temperature is
//! worked out when needed: heat ÷ pressure.
//!
//! Each second, heat in the air moves in two ways (see
//! [`crate::Map::spread_heat`] and [`carry`]):
//! - **with moving air**: when air rushes from one tile into another, it
//!   takes its warmth with it;
//! - **between neighbours**: warm air and cold air side by side mix and
//!   even out, slowly, over minutes rather than the single second air
//!   pressure takes.
//!
//! Vacuum has no air temperature at all: no air, no heat in it.
//!
//! # The solid part of every tile (D96)
//!
//! Every tile of the ship also has a *solid part*: a wall is a hollow
//! panel, a floor tile its deck plate and the ceiling over it. Each is
//! [`SOLID_PER_MILLE`] thousandths solid, of the tile's material, so it
//! holds heat in proportion to that material's density and specific heat
//! ([`solid_capacity`]). Solid heat is kept in the same units as the air's
//! (a joule is [`HEAT_PER_JOULE`] of them), so heat can pass between the
//! two without converting.
//!
//! Once a game minute ([`CONDUCTION_SECONDS`]), heat moves through the
//! solid parts (see `Map::conduct_heat`, in `map/solid.rs`):
//! - **between a tile's air and its solid part**, so a room's air follows
//!   its walls and floor over minutes ([`AIR_TO_SOLID_PER_MILLE`]);
//! - **between neighbouring solid parts** on a deck, so heat soaks through
//!   walls over hours and along decks over weeks
//!   ([`SOLID_TO_SOLID_PER_MILLE`]);
//! - **out to deep space**, from every solid part with a side facing it
//!   (past the map's edge, or an `outside` tile), a small fixed share of
//!   its heat above deep space per face ([`SPACE_LOSS_PER_BILLION`]).
//!
//! That's the only way heat leaves the ship, apart from air venting
//! through hull damage. Air reaches space only through the walls.

/// 0 °C in millikelvin. Temperatures are stored above absolute zero so
/// they're never negative.
pub const ZERO_CELSIUS_MK: u32 = 273_150;

/// The temperature decks start at unless their map says otherwise: 20 °C.
pub const ROOM_TEMPERATURE_MK: u32 = 293_150;

/// Deep space, which the hull loses heat to: about 3 K (−270 °C).
pub const SPACE_TEMPERATURE_MK: u32 = 3_000;

/// How fast neighbouring tiles even out, in thousandths of their
/// temperature difference per second. At 100 (10%), two tiles side by side
/// settle in tens of seconds and a 10 m room in a few minutes: slow
/// enough to watch cold creep out of an opened room.
pub const MIXING_PER_MILLE: u64 = 100;

/// How often heat moves through the ship's solid parts, in seconds: once
/// a game minute (D96). Every tile's solid part is visited each time, so
/// doing it every second would slow a night's sleep many times over;
/// solid heat moves over hours, so a minute's steps lose nothing a player
/// could see. The rates below are per step.
pub const CONDUCTION_SECONDS: u64 = 60;

/// How much of each tile is solid, in thousandths of its cubic metre: a
/// bulkhead is a hollow panel, a floor tile its deck plate and the
/// ceiling over it. The same for every structure, so cutting a wall into
/// floor leaves its solid part as it was. At 2, a steel tile holds about
/// nine times the heat of the air in a room tile, so a heated room's air
/// warms in minutes but its floor and walls take hours.
pub const SOLID_PER_MILLE: u64 = 2;

/// How much of the gap between a tile's air at normal pressure and its
/// solid part closes each step, in thousandths of the flow that would
/// bring them to one temperature. At 80 a room's air follows its floor and
/// walls over about twelve minutes: a 300 W heater in a cold 6 × 6 room
/// puts its air about 7 °C above its floor within half an hour, while the
/// floor and walls take the best part of a day to catch up. Thinner air
/// holds less heat, so the same walls even it out faster: see
/// `air_to_solid_per_mille`.
pub const AIR_TO_SOLID_PER_MILLE: u64 = 80;

/// Normal ship air's pressure in pascals: the air at which
/// [`AIR_TO_SOLID_PER_MILLE`] and [`air_share`] are as stated.
/// (`Mix::total` can't be called while compiling, so this adds the three
/// gases itself; `as` widens each `u32` safely.)
const NORMAL_PA: u64 = crate::air::Mix::STANDARD.o2 as u64
    + crate::air::Mix::STANDARD.n2 as u64
    + crate::air::Mix::STANDARD.co2 as u64;

/// [`AIR_TO_SOLID_PER_MILLE`] for air at `pressure` pascals. The walls
/// pass heat to and from the air at the same rate whatever its pressure,
/// so the thinner the air, the bigger the share of its gap they close in a
/// step: ten times as much at a tenth of normal pressure, and all of it
/// (1000) in air thinner still.
pub(crate) fn air_to_solid_per_mille(pressure: u64) -> u64 {
    let scaled =
        u128::from(AIR_TO_SOLID_PER_MILLE) * u128::from(NORMAL_PA) / u128::from(pressure.max(1));
    u64::try_from(scaled.min(1000)).unwrap_or(1000)
}

/// How much of `heat` put into a tile goes into its air, at `pressure`
/// pascals: all of it at normal pressure or more, and less the thinner
/// the air (a tenth at a tenth of normal pressure); the tile's walls and
/// floor take the rest (see `Map::add_heat`).
pub(crate) fn air_share(heat: u64, pressure: u64) -> u64 {
    let part = u128::from(pressure.min(NORMAL_PA));
    let share = u128::from(heat) * part / u128::from(NORMAL_PA);
    u64::try_from(share).expect("a share is never more than the heat")
}

/// The same between two neighbouring solid parts on a deck. At 20 the
/// walls are good insulators (a hollow panel): heat takes about an hour
/// to soak through one, and weeks to spread across a deck, so a heated
/// room keeps most of its heat and a cold room stays cold long after it's
/// sealed.
pub const SOLID_TO_SOLID_PER_MILLE: u64 = 20;

/// How fast a solid part loses heat to deep space through each side
/// facing it, in billionths of its heat above deep space per second (a
/// millionth; applied a minute's worth at a time). A dead 64 × 32 deck at
/// 14 °C loses about 250 W this way, cooling by a degree and a half a
/// day, so the ship drifts colder over weeks, and a few hundred watts
/// keep a room warm.
pub const SPACE_LOSS_PER_BILLION: u64 = 1_000;

/// How much a tile's heat (pascals × millikelvin) rises for each joule of
/// energy put into its air: what a machine's waste heat adds (D78). A
/// tile's air is 1 m³; at the reference temperature, 20 °C, `p` pascals
/// of it is `p / (R × 293.15)` moles, which take 20.8 J (air's heat
/// capacity at constant volume) per mole per kelvin. So one joule warms it
/// by `R × 293.15 / (20.8 × p)` kelvin, which is `1000 × 8.314 × 293.15 /
/// 20.8 ≈ 117 176` heat units at any pressure. A 300 W heater warms the
/// air of its tile at normal pressure by about a third of a degree a
/// second, before it spreads.
pub const HEAT_PER_JOULE: u64 = 117_176;

/// The coldest temperature a map may ask for, in °C: just above absolute
/// zero, and no colder than deep space.
pub const MIN_CELSIUS: i32 = -270;

/// The hottest temperature a map may ask for, in °C.
pub const MAX_CELSIUS: i32 = 200;

/// Converts whole degrees Celsius to millikelvin.
///
/// It's a `const fn`, so it can be worked out while compiling: that lets
/// tables of temperatures be written in °C, like the heat overlay's bands.
/// (`const fn`s can't use `From` or `TryFrom` yet, hence the `as` casts,
/// which are safe here because of the range checks.)
///
/// # Panics
/// Below absolute zero, or above about 4 million °C. Map files are checked
/// against [`MIN_CELSIUS`] and [`MAX_CELSIUS`] before this is called.
pub const fn celsius_to_mk(celsius: i32) -> u32 {
    let mk = celsius as i64 * 1000 + ZERO_CELSIUS_MK as i64;
    assert!(mk >= 0, "temperature is above absolute zero");
    assert!(mk <= u32::MAX as i64, "temperature fits in u32");
    mk as u32
}

/// Converts millikelvin to tenths of a degree Celsius, rounded to the
/// nearest tenth, for showing: 293_150 → 200 (20.0 °C).
pub fn mk_to_tenths_celsius(mk: u32) -> i32 {
    let above_zero = i64::from(mk) - i64::from(ZERO_CELSIUS_MK);
    // Round half away from zero, the way people round temperatures.
    let tenths = (above_zero + 50 * above_zero.signum()) / 100;
    i32::try_from(tenths).expect("a tile temperature fits in i32")
}

/// The temperature (mK) of air holding `heat` at `pressure` pascals, or
/// `None` for vacuum.
pub fn temperature(heat: u64, pressure: u64) -> Option<u32> {
    let mk = heat.checked_div(pressure)?;
    Some(u32::try_from(mk).expect("a tile temperature fits in u32"))
}

/// Moves heat along with air, after one second of air evening out in a
/// connected `space` (indexes into `heat`). `before` and `after` are the
/// pressure of each of those tiles before and after, in the same order.
///
/// Tiles that lost air give up the same share of their heat, so the air
/// that leaves takes its temperature with it. Some of that air went to
/// space through hull damage, and takes its share of the heat. The rest
/// is shared out to the tiles that gained air, in proportion to how much
/// each gained. Returns the heat lost to space.
///
/// Like the air itself, every unit of heat is accounted for: what's
/// left over after dividing goes one unit each to the first gaining tiles.
pub(crate) fn carry(heat: &mut [u64], space: &[usize], before: &[u64], after: &[u64]) -> u64 {
    let (pool_heat, pool_air) = take_outflow(heat, space, before, after);
    let vented_air = before.iter().sum::<u64>() - after.iter().sum::<u64>();
    // Everything that left a tile either reached another tile or went to
    // space, so `vented_air` is at most `pool_air`.
    let lost = share(pool_heat, vented_air, pool_air);
    give_inflow(
        heat,
        space,
        before,
        after,
        (pool_heat - lost, pool_air - vented_air),
    );
    lost
}

/// `part` / `whole` of `amount`, rounded down; nothing if `whole` is 0.
/// Worked in 128 bits because heat × pressure overflows 64.
fn share(amount: u64, part: u64, whole: u64) -> u64 {
    if whole == 0 {
        return 0;
    }
    let exact = u128::from(amount) * u128::from(part) / u128::from(whole);
    u64::try_from(exact).expect("a share is never more than the amount")
}

/// Takes the heat that leaves with the air from every tile that lost air.
/// Returns the heat taken and the air (Pa) it left with.
fn take_outflow(heat: &mut [u64], space: &[usize], before: &[u64], after: &[u64]) -> (u64, u64) {
    let mut pool = (0, 0);
    for (k, &i) in space.iter().enumerate() {
        if after[k] < before[k] {
            let left = before[k] - after[k];
            // A tile left with no air keeps no heat at all.
            let given = if after[k] == 0 {
                heat[i]
            } else {
                share(heat[i], left, before[k])
            };
            heat[i] -= given;
            pool = (pool.0 + given, pool.1 + left);
        }
    }
    pool
}

/// Shares `pool` (heat, and the air carrying it) among the tiles that
/// gained air, in proportion to their gain, with the leftover units one
/// each to the first of them.
fn give_inflow(heat: &mut [u64], space: &[usize], before: &[u64], after: &[u64], pool: (u64, u64)) {
    let (pool_heat, pool_air) = pool;
    let gainers: Vec<(usize, u64)> = space
        .iter()
        .enumerate()
        .filter(|&(k, _)| after[k] > before[k])
        .map(|(k, &i)| (i, after[k] - before[k]))
        .collect();
    let mut handed_out = 0;
    for &(i, gained) in &gainers {
        let given = share(pool_heat, gained, pool_air);
        heat[i] += given;
        handed_out += given;
    }
    let leftover = (pool_heat - handed_out) as usize;
    for &(i, _) in gainers.iter().take(leftover) {
        heat[i] += 1;
    }
}

/// Lets neighbouring tiles of one space even out their temperatures a
/// little, for one second, and returns whether any heat moved.
/// `pressure` is each tile's air pressure, and `links` are the pairs of
/// tiles air can move between (see `Map::air_links`), all between
/// `tiles`. `temperatures` is room to work in, as long as `heat`.
///
/// Every flow is worked out from the temperatures at the start of the
/// second, so the order of `links` doesn't matter.
///
/// Each tile's temperature is worked out once, first, rather than once
/// for every link it's on (a division each time: the slowest arithmetic
/// there is). The flows can then be applied as they're found, since none
/// of them looks at the heat again.
///
/// One accepted difference from the code before M4.3 (D90): that code
/// stopped the game with a panic if a linked tile's temperature didn't
/// fit in a `u32` (over about 4.3 million K, which only far too much
/// heat in nearly empty air could reach). These temperatures are `u64`,
/// so heat goes on moving instead. Everywhere a game can really reach,
/// the two give exactly the same answers.
pub(crate) fn exchange(
    heat: &mut [u64],
    pressure: &[u64],
    temperatures: &mut [Option<u64>],
    tiles: &[usize],
    links: &[(usize, usize)],
) -> bool {
    for &i in tiles {
        // `checked_div` gives `None` for vacuum (a pressure of 0).
        temperatures[i] = heat[i].checked_div(pressure[i]);
    }
    let mut moved = false;
    for &(a, b) in links {
        if let Some((from, to, amount)) = flow(temperatures, pressure, a, b) {
            heat[from] -= amount;
            heat[to] += amount;
            moved = true;
        }
    }
    moved
}

/// The heat that flows between tiles `a` and `b` in one second, as
/// `(from, to, amount)`, warmer to colder. `None` if either is vacuum or
/// they're the same temperature.
///
/// The flow is [`MIXING_PER_MILLE`] of the temperature difference, times
/// the pair's combined heat capacity `pa × pb / (pa + pb)`. That weight
/// means a thin wisp of air next to a full room takes on the room's
/// temperature, not the other way round. It is also at most the smaller
/// pressure, so a tile can never give away more than 10% of its heat per
/// neighbour.
fn flow(
    temperatures: &[Option<u64>],
    pressure: &[u64],
    a: usize,
    b: usize,
) -> Option<(usize, usize, u64)> {
    let (ta, tb) = (temperatures[a]?, temperatures[b]?);
    // The same temperature: nothing flows, so skip the arithmetic.
    if ta == tb {
        return None;
    }
    let (from, to) = if ta >= tb { (a, b) } else { (b, a) };
    let amount = flow_amount(ta.abs_diff(tb), pressure[a], pressure[b], MIXING_PER_MILLE);
    (amount > 0).then_some((from, to, amount))
}

/// `per_mille` thousandths of a temperature `difference` times the
/// combined heat capacity of two stores of heat holding `ca` and `cb`
/// units per millikelvin, rounded down: the share of the flow that would
/// bring them to one temperature (D96). For air, a tile's capacity is its
/// pressure.
///
/// Worked in 64 bits when every step fits, which is nearly always and
/// much quicker, and in 128 bits otherwise. Both round the same way at
/// the same steps, so they give exactly the same answer.
fn flow_amount(difference: u64, ca: u64, cb: u64, per_mille: u64) -> u64 {
    // `?` inside the closure gives up (returns `None`) at the first step
    // that would overflow.
    let narrow = || {
        let capacity = ca.checked_mul(cb)? / (ca + cb);
        Some(difference.checked_mul(capacity)?.checked_mul(per_mille)? / 1000)
    };
    narrow().unwrap_or_else(|| {
        let capacity = u128::from(ca) * u128::from(cb) / u128::from(ca + cb);
        let amount = u128::from(difference) * capacity * u128::from(per_mille) / 1000;
        u64::try_from(amount).expect("a flow is less than a tile's heat")
    })
}

/// How much heat a tile's solid part holds per millikelvin, in heat units,
/// if made of a material of `density` (kg/m³) and `specific_heat`
/// (J/(kg·K)): [`SOLID_PER_MILLE`] of a cubic metre of it. Steel's is
/// about 900,000, against 101,325 for a tile of air at normal pressure.
///
/// Materials are checked on loading to be no denser than 30,000 kg/m³
/// with a specific heat of no more than 15,000 J/(kg·K) (see
/// `material.rs`), so this, and a whole ship's heat, fit in 64 bits.
pub fn solid_capacity(density: u32, specific_heat: u32) -> u64 {
    // kg × J/(kg·K) is J/K; a thousandth of that is J/mK.
    let per_kelvin = SOLID_PER_MILLE * u64::from(density) * u64::from(specific_heat) / 1000;
    per_kelvin * HEAT_PER_JOULE / 1000
}

/// The heat that flows in one step between two stores at temperatures
/// `ta` and `tb` (mK) holding `ca` and `cb` units per millikelvin (both
/// more than 0), at `per_mille` of the flow that would even them out
/// (D96): `(whether a gives it, the amount)`, or `None` if nothing flows.
/// The amount is rounded down, so neither overshoots the other's
/// temperature.
pub(crate) fn step_flow(
    (ta, tb): (u64, u64),
    (ca, cb): (u64, u64),
    per_mille: u64,
) -> Option<(bool, u64)> {
    if ta == tb {
        return None;
    }
    let amount = flow_amount(ta.abs_diff(tb), ca, cb, per_mille);
    (amount > 0).then_some((ta > tb, amount))
}

/// The heat a solid part holding `heat` at `capacity` units per
/// millikelvin loses to deep space in one step through `faces` sides
/// facing it: [`SPACE_LOSS_PER_BILLION`] of its heat above deep space per
/// face per second, a step's worth at once. Anything already as cold as
/// deep space loses nothing (and never gains: space doesn't warm the
/// ship).
pub(crate) fn space_loss(heat: u64, capacity: u64, faces: u64) -> u64 {
    let floor = capacity.saturating_mul(u64::from(SPACE_TEMPERATURE_MK));
    let above_space = heat.saturating_sub(floor);
    let per_billion = SPACE_LOSS_PER_BILLION * CONDUCTION_SECONDS * faces;
    share(above_space, per_billion, 1_000_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Heat for `pressure` pascals of air at `celsius`.
    fn heat_at(pressure: u64, celsius: i32) -> u64 {
        pressure * u64::from(celsius_to_mk(celsius))
    }

    /// One second of exchange along `links` between all the tiles, as
    /// if they were one space. Returns whether any heat moved.
    fn exchange_all(heat: &mut [u64], pressure: &[u64], links: &[(usize, usize)]) -> bool {
        let tiles: Vec<usize> = (0..heat.len()).collect();
        let mut temperatures = vec![None; heat.len()];
        exchange(heat, pressure, &mut temperatures, &tiles, links)
    }

    fn celsius_of(heat: u64, pressure: u64) -> i32 {
        mk_to_tenths_celsius(temperature(heat, pressure).unwrap()) / 10
    }

    #[test]
    fn celsius_converts_to_millikelvin_and_back() {
        assert_eq!(celsius_to_mk(0), ZERO_CELSIUS_MK);
        assert_eq!(celsius_to_mk(20), ROOM_TEMPERATURE_MK);
        assert_eq!(celsius_to_mk(-270), 3_150);
        assert_eq!(mk_to_tenths_celsius(ROOM_TEMPERATURE_MK), 200);
        assert_eq!(mk_to_tenths_celsius(celsius_to_mk(-20)), -200);
    }

    #[test]
    fn display_tenths_round_to_the_nearest_either_side_of_zero() {
        assert_eq!(mk_to_tenths_celsius(ZERO_CELSIUS_MK + 49), 0);
        assert_eq!(mk_to_tenths_celsius(ZERO_CELSIUS_MK + 50), 1);
        assert_eq!(mk_to_tenths_celsius(ZERO_CELSIUS_MK - 50), -1);
        assert_eq!(mk_to_tenths_celsius(ZERO_CELSIUS_MK - 49), 0);
        assert_eq!(mk_to_tenths_celsius(0), -2732, "absolute zero");
    }

    #[test]
    #[should_panic(expected = "above absolute zero")]
    fn nothing_is_colder_than_absolute_zero() {
        celsius_to_mk(-274);
    }

    #[test]
    #[should_panic(expected = "fits in u32")]
    fn absurd_heat_is_refused() {
        celsius_to_mk(i32::MAX);
    }

    #[test]
    fn temperature_is_heat_over_pressure_and_vacuum_has_none() {
        assert_eq!(temperature(heat_at(1000, 20), 1000), Some(293_150));
        assert_eq!(temperature(0, 0), None);
    }

    #[test]
    fn a_still_space_keeps_its_heat_where_it_is() {
        // Same pressure before and after: no air moved, so no heat moves.
        let mut heat = vec![heat_at(100, -20), heat_at(100, 20)];
        let start = heat.clone();
        let lost = carry(&mut heat, &[0, 1], &[100, 100], &[100, 100]);
        assert_eq!((heat, lost), (start, 0));
    }

    #[test]
    fn air_rushing_into_vacuum_takes_its_temperature_with_it() {
        // 200 Pa at -20 °C next to vacuum: it evens out to 100 Pa each,
        // both at -20 °C.
        let mut heat = vec![heat_at(200, -20), 0];
        carry(&mut heat, &[0, 1], &[200, 0], &[100, 100]);
        assert_eq!(heat, vec![heat_at(100, -20), heat_at(100, -20)]);
    }

    #[test]
    fn incoming_air_mixes_with_the_air_already_there() {
        // A full warm room (200 Pa, 20 °C) opens onto a thin cold one
        // (100 Pa, -40 °C). The cold room ends with its own air plus the
        // warm room's: 100 Pa at -40 °C plus 50 Pa at 20 °C is -20 °C. The
        // warm room only lost air, so it's still 20 °C.
        let mut heat = vec![heat_at(200, 20), heat_at(100, -40)];
        carry(&mut heat, &[0, 1], &[200, 100], &[150, 150]);
        assert_eq!(celsius_of(heat[0], 150), 20);
        assert_eq!(celsius_of(heat[1], 150), -20);
    }

    #[test]
    fn carrying_heat_never_creates_or_destroys_any() {
        let mut heat = vec![heat_at(301, 25), heat_at(7, -100), 0, heat_at(13, 3)];
        let total: u64 = heat.iter().sum();
        let lost = carry(
            &mut heat,
            &[0, 1, 2, 3],
            &[301, 7, 0, 13],
            &[81, 80, 80, 80],
        );
        assert_eq!(lost, 0);
        assert_eq!(heat.iter().sum::<u64>(), total);
    }

    #[test]
    fn vented_air_takes_its_share_of_the_heat_to_space() {
        // Two tiles of 100 Pa at 20 °C; half the air vents to space.
        let mut heat = vec![heat_at(100, 20), heat_at(100, 20)];
        let total: u64 = heat.iter().sum();
        let lost = carry(&mut heat, &[0, 1], &[100, 100], &[50, 50]);
        assert_eq!(lost, total / 2);
        assert_eq!(heat.iter().sum::<u64>() + lost, total);
        assert_eq!(celsius_of(heat[0], 50), 20, "venting doesn't cool the rest");
    }

    #[test]
    fn a_fully_vented_space_has_no_heat_left() {
        let mut heat = vec![heat_at(100, 20), heat_at(3, 20)];
        let total: u64 = heat.iter().sum();
        let lost = carry(&mut heat, &[0, 1], &[100, 3], &[0, 0]);
        assert_eq!((heat, lost), (vec![0, 0], total));
    }

    #[test]
    fn leftover_heat_goes_one_unit_each_to_the_first_gainers() {
        // 10 units of heat leaving with 3 Pa, into three tiles gaining 1 Pa
        // each: 3 each, and the leftover unit to the first.
        let mut heat = vec![10, 0, 0, 0];
        carry(&mut heat, &[0, 1, 2, 3], &[3, 0, 0, 0], &[0, 1, 1, 1]);
        assert_eq!(heat, vec![0, 4, 3, 3]);
    }

    #[test]
    fn neighbours_even_out_a_little_each_second() {
        let mut heat = vec![heat_at(100, 20), heat_at(100, -20)];
        let total: u64 = heat.iter().sum();
        assert!(exchange_all(&mut heat, &[100, 100], &[(0, 1)]));
        assert_eq!(heat.iter().sum::<u64>(), total, "moved, not lost");
        // 10% of the 40 K gap times half the pressure moves: each side
        // shifts by 2 K.
        assert_eq!(celsius_of(heat[0], 100), 18);
        assert_eq!(celsius_of(heat[1], 100), -18);
    }

    #[test]
    fn mixing_is_the_same_whichever_way_round_a_link_is_listed() {
        let start = vec![heat_at(100, 20), heat_at(100, -20)];
        let (mut forward, mut backward) = (start.clone(), start);
        exchange_all(&mut forward, &[100, 100], &[(0, 1)]);
        exchange_all(&mut backward, &[100, 100], &[(1, 0)]);
        assert_eq!(forward, backward);
    }

    #[test]
    fn a_thin_wisp_takes_on_a_full_rooms_temperature() {
        // 10 Pa of cold air beside 1000 Pa of warm: the wisp warms a lot,
        // the room barely cools.
        let mut heat = vec![heat_at(1000, 20), heat_at(10, -20)];
        for _ in 0..30 {
            exchange_all(&mut heat, &[1000, 10], &[(0, 1)]);
        }
        assert_eq!(celsius_of(heat[0], 1000), 19);
        assert!(celsius_of(heat[1], 10) > 15, "{}", celsius_of(heat[1], 10));
    }

    #[test]
    fn a_flow_is_the_same_worked_in_64_or_128_bits() {
        // Worked out the plain way, in 128 bits throughout.
        let wide = |difference: u64, pa: u64, pb: u64| {
            let capacity = u128::from(pa) * u128::from(pb) / u128::from(pa + pb);
            let amount = u128::from(difference) * capacity * u128::from(MIXING_PER_MILLE);
            u64::try_from(amount / 1000).unwrap()
        };
        let cases = [
            (1, 101_325, 101_325),
            (300_000, 101_325, 3),
            (7, 1, 1),
            // Pressures so high their product overflows 64 bits.
            (5, 9_000_000_000, 9_000_000_000),
            // A difference so big that it times the capacity does.
            (u64::from(u32::MAX), 12_000_000_000, 12_000_000_000),
        ];
        for (difference, pa, pb) in cases {
            assert_eq!(
                flow_amount(difference, pa, pb, MIXING_PER_MILLE),
                wide(difference, pa, pb),
                "{difference} mK between {pa} and {pb} Pa"
            );
        }
    }

    #[test]
    fn vacuum_and_equal_temperatures_exchange_nothing() {
        let mut heat = vec![heat_at(100, 20), 0, heat_at(50, 20)];
        let start = heat.clone();
        let moved = exchange_all(&mut heat, &[100, 0, 50], &[(0, 1), (0, 2)]);
        assert_eq!(heat, start);
        assert!(!moved);
    }

    #[test]
    fn a_tile_with_many_cold_neighbours_never_runs_out_of_heat() {
        // The worst case: a warm tile linked to five much colder ones.
        let mut heat = vec![heat_at(100, 200), 1, 1, 1, 1, 1];
        let links: Vec<(usize, usize)> = (1..6).map(|n| (0, n)).collect();
        for _ in 0..100 {
            exchange_all(&mut heat, &[100, 100, 100, 100, 100, 100], &links);
        }
        assert!(heat.iter().all(|&h| h > 0));
    }

    #[test]
    fn a_steel_tile_holds_about_nine_times_the_heat_of_its_air() {
        let steel = solid_capacity(7850, 490);
        // 2 thousandths of a cubic metre of steel: 15.7 kg, taking 7.7 kJ
        // per kelvin, which is 7.7 J per millikelvin.
        assert_eq!(steel, 7693 * HEAT_PER_JOULE / 1000);
        assert_eq!(steel / 101_325, 8, "times a tile of normal air");
        assert_eq!(solid_capacity(0, 490), 0, "nothing solid holds nothing");
        // The heaviest material allowed, at its hottest, still fits.
        let heaviest = solid_capacity(30_000, 15_000);
        assert!(
            heaviest
                .checked_mul(u64::from(celsius_to_mk(MAX_CELSIUS)) * 100_000)
                .is_some()
        );
    }

    #[test]
    fn a_step_moves_a_share_of_the_gap_from_the_warmer_store() {
        // Two equal stores 1000 mK apart: evening them out would move 500
        // units per unit of capacity... at 100 per mille, a tenth of that.
        let flow = step_flow((2000, 1000), (1000, 1000), 100);
        assert_eq!(flow, Some((true, 50_000)));
        assert_eq!(
            step_flow((1000, 2000), (1000, 1000), 100),
            Some((false, 50_000)),
            "the other way round"
        );
        assert_eq!(step_flow((7, 7), (5, 5), 100), None, "the same temperature");
        assert_eq!(step_flow((8, 7), (1, 1), 100), None, "too little to move");
    }

    #[test]
    fn a_thin_store_takes_on_a_big_ones_temperature_without_overshooting() {
        // Air (capacity 1000) against a solid part a thousand times bigger.
        let (mut air, mut solid) = (heat_at(1000, -20), 1_000_000 * u64::from(celsius_to_mk(20)));
        for _ in 0..100 {
            let ta = air / 1000;
            let ts = solid / 1_000_000;
            if let Some((air_gives, amount)) = step_flow((ta, ts), (1000, 1_000_000), 500) {
                assert!(!air_gives, "the cold air never gives the warm wall heat");
                air += amount;
                solid -= amount;
            }
        }
        assert_eq!(celsius_of(air, 1000), 20, "the air warms to the wall");
        assert_eq!(
            solid / 1_000_000,
            u64::from(celsius_to_mk(20)) - 40,
            "the wall barely cools"
        );
    }

    #[test]
    fn deep_space_takes_a_little_through_each_face_and_never_gives() {
        let capacity = solid_capacity(7850, 490);
        let heat = capacity * u64::from(ROOM_TEMPERATURE_MK);
        let one = space_loss(heat, capacity, 1);
        // A millionth of 290 K a second, for a minute: about 0.017 K.
        let lost_mk = one / capacity;
        assert_eq!(lost_mk, 17);
        assert_eq!(
            space_loss(heat, capacity, 2),
            2 * one + 1,
            "two faces, twice as much"
        );
        assert_eq!(space_loss(heat, capacity, 0), 0, "no faces");
        let at_space = capacity * u64::from(SPACE_TEMPERATURE_MK);
        assert_eq!(space_loss(at_space, capacity, 4), 0, "as cold as space");
        assert_eq!(
            space_loss(at_space / 2, capacity, 4),
            0,
            "colder than space"
        );
    }

    #[test]
    fn shares_of_nothing_are_nothing() {
        assert_eq!(share(100, 5, 0), 0);
        assert_eq!(share(u64::MAX, 3, 3), u64::MAX, "no 64-bit overflow");
    }
}
