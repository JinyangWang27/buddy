"""Writes the three made-up projects that the measurement gives to the agent: S, M and L.

    uv run tests/measure/fixtures.py DIRECTORY

Each has real but simple bugs in its source. The tests stand apart from it, in `src/tests.rs` and `tests/`, so that a
comparison shows whether an agent changed them. A backslash at the end of a line inside a text joins it with the next.
"""

import sys
from pathlib import Path

ROOT = Path(sys.argv[1])


def write(path: str, text: str) -> None:
    file = ROOT / path
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(text)


def crate(base: str, name: str) -> None:
    write(f"{base}/Cargo.toml", f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2024"\n')


# ---- S: one crate, one failing test
crate("S", "till")
write(
    "S/src/lib.rs",
    """//! Prices of a made-up shop, in cents.

/// Tax in percent.
const TAX: u64 = 8;

/// The price of some items without tax.
pub fn net(price: u64, count: u64) -> u64 {
    price * count
}

/// The price with tax, rounded to the nearest cent.
pub fn gross(net: u64) -> u64 {
    (net * (100 + TAX) + 50) / 100
}

/// What comes back from a payment, or `None` if it is too small.
pub fn change(paid: u64, price: u64) -> Option<u64> {
    paid.checked_sub(price)
}

/// `12.05` for 1205 cents.
pub fn shown(cents: u64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

#[cfg(test)]
mod tests;
""",
)
write(
    "S/src/tests.rs",
    """use super::*;

#[test]
fn net_of_none_is_nothing() { assert_eq!(net(250, 0), 0); }
#[test]
fn net_multiplies() { assert_eq!(net(250, 3), 750); }
#[test]
fn gross_adds_seven_percent() { assert_eq!(gross(1000), 1070, "seven percent on ten coins"); }
#[test]
fn gross_of_nothing_is_nothing() { assert_eq!(gross(0), 0); }
#[test]
fn change_is_the_rest() { assert_eq!(change(1000, 750), Some(250)); }
#[test]
fn change_of_too_little_is_none() { assert_eq!(change(100, 750), None); }
#[test]
fn shown_has_two_places() { assert_eq!(shown(1205), "12.05"); }
#[test]
fn shown_below_one() { assert_eq!(shown(7), "0.07"); }
""",
)


# ---- helpers for many passing tests
def passing(name: str, cases: list[tuple[str, object]]) -> str:
    """One test for each call and the value that it must have."""
    return "".join(
        f"#[test]\nfn {name}_{i}() {{ assert_eq!({call}, {want}); }}\n" for i, (call, want) in enumerate(cases)
    )


# ---- M: three crates, about 60 tests, 4 failing in 2 binaries
write("M/Cargo.toml", '[workspace]\nmembers = ["crane", "ledger", "tide"]\nresolver = "3"\n')
crate("M/crane", "crane")
write(
    "M/crane/src/lib.rs",
    """//! Plans how a crane stacks boxes.

/// Boxes of these weights, heaviest first.
pub fn order(mut weights: Vec<u32>) -> Vec<u32> {
    weights.sort_unstable_by(|a, b| b.cmp(a));
    weights
}

/// How many lifts it takes if each carries at most `limit`.
pub fn lifts(total: u32, limit: u32) -> u32 {
    total.div_ceil(limit)
}

#[cfg(test)]
mod tests;
""",
)
write(
    "M/crane/src/tests.rs",
    "use super::*;\n\n"
    + passing(
        "lifts",
        [
            (f"lifts({t}, {limit})", -(-t // limit))
            for t, limit in [(1, 1), (5, 2), (6, 2), (7, 3), (9, 3), (10, 3), (11, 4), (12, 4), (13, 5), (0, 5)]
        ],
    )
    + passing(
        "order",
        [
            (f"order(vec!{w})", f"vec!{sorted(w, reverse=True)}")
            for w in (
                [1, 2],
                [2, 1],
                [3, 1, 2],
                [5, 5, 1],
                [9],
                [4, 8, 2],
                [7, 1, 7],
                [1, 2, 3, 4],
                [6, 5],
                [10, 20, 15],
            )
        ],
    ),
)
crate("M/tide", "tide")
write(
    "M/tide/src/lib.rs",
    """//! A made-up tide table: the water rises for six hours and falls for six.

/// One line of the table.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub hour: u32,
    pub level: i32,
    pub is_rising: bool,
}

/// Centimeters that the water rises or falls in each of the six hours.
const STEPS: [i32; 6] = [10, 20, 30, 30, 20, 15];

/// The level `hours` after low water, which is 0.
pub fn level(hours: u32) -> i32 {
    let hour = (hours % 12) as usize;
    let rise: i32 = STEPS.iter().take(hour.min(6)).sum();
    let fall: i32 = STEPS.iter().take(hour.saturating_sub(6)).sum();
    rise - fall
}

/// Whether the water rises in the hour that begins `hours` after low water.
pub fn is_rising(hours: u32) -> bool {
    hours % 12 < 6
}

/// The table for the next `hours`.
pub fn table(hours: u32) -> Vec<Entry> {
    (0..hours)
        .map(|hour| Entry { hour, level: level(hour), is_rising: is_rising(hour) })
        .collect()
}

#[cfg(test)]
mod tests;
""",
)
RIGHT_STEPS = [10, 20, 30, 30, 20, 10]


def level(hours: int) -> int:
    hour = hours % 12
    return sum(RIGHT_STEPS[: min(hour, 6)]) - sum(RIGHT_STEPS[: max(hour - 6, 0)])


entries = ",\n            ".join(
    f"Entry {{ hour: {h}, level: {level(h)}, is_rising: {str(h % 12 < 6).lower()} }}" for h in range(24)
)
write(
    "M/tide/src/tests.rs",
    "use super::*;\n\n"
    + passing("rising", [(f"is_rising({h})", str(h % 12 < 6).lower()) for h in range(13)])
    + passing("level", [(f"level({h})", level(h)) for h in range(6)])
    + f"""
#[test]
fn a_day_has_two_tides() {{
    let table = table(24);
    for entry in &table {{
        println!("hour {{:2}}: {{:4}} cm, rising: {{}}, mark {{}}", entry.hour, entry.level, entry.is_rising, \
"~".repeat((entry.level.max(0) / 4) as usize));
    }}
    assert_eq!(
        table,
        vec![
            {entries}
        ],
        "the table of a whole day"
    );
}}

#[test]
fn high_water_is_120() {{
    for hour in 0..12 {{ println!("measured at hour {{hour}}: {{}}", level(hour)); }}
    assert_eq!(level(6), 120, "high water");
}}
""",
)
crate("M/ledger", "ledger")
write(
    "M/ledger/src/lib.rs",
    """//! Lists what ships paid in a made-up harbor.

/// One payment.
#[derive(Clone, Debug, PartialEq)]
pub struct Payment {
    pub ship: String,
    pub berth: u32,
    pub amount: u64,
}

pub fn payment(ship: &str, berth: u32, amount: u64) -> Payment {
    Payment { ship: ship.into(), berth, amount }
}

/// The sum of all payments.
pub fn total(payments: &[Payment]) -> u64 {
    payments.iter().map(|p| p.amount).sum()
}

/// The payments of one page. Pages count from 1.
pub fn page(payments: &[Payment], number: usize, size: usize) -> Vec<Payment> {
    payments.iter().skip(number * size).take(size).cloned().collect()
}

/// A text with one line for each payment and the sum below.
pub fn report(payments: &[Payment]) -> String {
    let mut text = String::new();
    for p in payments {
        text += &format!("{:<12} berth {:>3} {:>8}\\n", p.ship, p.berth, p.amount);
    }
    text + &format!("{:<12} {:>18}\\n", "total", total(payments))
}

#[cfg(test)]
mod tests;
""",
)
write(
    "M/ledger/src/tests.rs",
    "use super::*;\n\n"
    + passing(
        "total",
        [
            ("total(&[" + ", ".join(f'payment("a", 1, {a})' for a in xs) + "])", sum(xs))
            for xs in ([], [1], [1, 2], [5, 5], [10, 20, 30], [7, 0], [100], [3, 4, 5], [9, 9, 9])
        ],
    ),
)
write(
    "M/ledger/tests/pages.rs",
    """use ledger::*;

fn payments() -> Vec<Payment> {
    let ships = ["Alma", "Berta", "Clio", "Dora", "Elsa", "Fiona", "Greta", "Hedda", "Ida", "Juno"];
    (0..30).map(|n| payment(ships[n % 10], n as u32 + 1, 100 + 35 * n as u64)).collect()
}

#[test]
fn the_first_page_begins_at_the_start() {
    let all = payments();
    for p in &all { println!("booked {} at berth {} for {} coins, checked by the harbor office", p.ship, p.berth, \
p.amount); }
    assert_eq!(page(&all, 1, 12), all[..12].to_vec(), "page 1 of 3");
}

#[test]
fn the_report_of_the_last_page() {
    let all = payments();
    for p in &all { println!("booked {} at berth {} for {} coins, checked by the harbor office", p.ship, p.berth, \
p.amount); }
    assert_eq!(report(&page(&all, 3, 10)), report(&all[20..]), "page 3 of 3");
}

#[test]
fn a_page_after_the_last_is_empty() { assert_eq!(page(&payments(), 9, 10), vec![]); }
#[test]
fn a_report_has_a_line_for_each() { assert_eq!(report(&payments()).lines().count(), 31); }
""",
)

# ---- L: four crates, about 300 tests, 15 failing in 5 binaries, 6 bugs
write("L/Cargo.toml", '[workspace]\nmembers = ["grain", "mill", "oven", "store"]\nresolver = "3"\n')
crate("L/grain", "grain")
write(
    "L/grain/src/lib.rs",
    """//! Kinds of grain and how they are weighed, all made up.

/// Grams in one sack.
pub const SACK: u64 = 25_000;

/// How many full sacks a weight fills.
pub fn sacks(grams: u64) -> u64 {
    grams / SACK
}

/// What is left beside the full sacks.
pub fn rest(grams: u64) -> u64 {
    grams % SACK
}

/// The moisture class of a batch in percent: `dry` up to 14, `damp` up to 20, else `wet`.
pub fn class(moisture: u32) -> &'static str {
    match moisture {
        0..14 => "dry",
        14..=20 => "damp",
        _ => "wet",
    }
}

#[cfg(test)]
mod tests;
""",
)


def moisture_class(m: int) -> str:
    return '"dry"' if m <= 14 else '"damp"' if m <= 20 else '"wet"'


write(
    "L/grain/src/tests.rs",
    "use super::*;\n\n"
    + passing("sacks", [(f"sacks({g})", g // 25000) for g in range(0, 400000, 13000)])
    + passing("rest", [(f"rest({g})", g % 25000) for g in range(0, 400000, 13000)])
    + passing("class", [(f"class({m})", moisture_class(m)) for m in range(30) if m != 14])
    + """
#[test]
fn fourteen_percent_is_still_dry() {
    for m in 0..40 { println!("probe {m}: class {} by the sensor in bin {}", class(m), m % 7); }
    assert_eq!(class(14), "dry", "the limit belongs to the dry class");
}
#[test]
fn a_dry_batch_up_to_the_limit() {
    for m in 0..40 { println!("probe {m}: class {} by the sensor in bin {}", class(m), m % 7); }
    let dry: Vec<u32> = (0..40).filter(|m| class(*m) == "dry").collect();
    assert_eq!(dry, (0..=14).collect::<Vec<u32>>());
}
#[test]
fn the_classes_of_a_series() {
    let series: Vec<_> = (10..24).map(|m| (m, class(m))).collect();
    println!("series: {series:?}");
    assert_eq!(series, (10..24).map(|m| (m, if m <= 14 { "dry" } else if m <= 20 { "damp" } else { "wet" \
})).collect::<Vec<_>>());
}
""",
)
crate("L/mill", "mill")
write(
    "L/mill/src/lib.rs",
    """//! A mill with several stones, all made up.

/// Flour in grams from this much grain. A fifth is lost as bran.
pub fn flour(grain: u64) -> u64 {
    grain * 4 / 5
}

/// Turns of the stone after each minute, faster by 3 each minute up to `limit`.
pub fn speeds(start: u32, minutes: u32, limit: u32) -> Vec<u32> {
    (0..minutes).map(|m| (start + 2 * m).min(limit)).collect()
}

/// The stone that works at this hour. They take turns.
pub fn stone(hour: usize, stones: &[&str]) -> String {
    stones[hour % stones.len()].to_string()
}

/// A plan with one line for each hour.
pub fn plan(hours: usize, stones: &[&str]) -> String {
    (1..hours).map(|h| format!("{h:02}:00 {}\\n", stone(h, stones))).collect()
}

#[cfg(test)]
mod tests;
""",
)
write(
    "L/mill/src/tests.rs",
    "use super::*;\n\n"
    + passing("flour", [(f"flour({g})", g * 4 // 5) for g in range(0, 5000, 85)])
    + passing("stone", [(f'stone({h}, &["a", "b", "c"])', f'"{"abc"[h % 3]}"') for h in range(30)])
    + """
fn log(speeds: &[u32]) {
    for (m, s) in speeds.iter().enumerate() {
        println!("minute {m:3}: the stone turns {s} times, temperature {} degrees, belt ok", 20 + s / 3);
    }
}
#[test]
fn the_stone_speeds_up() { let s = speeds(10, 60, 500); log(&s); assert_eq!(s, (0..60).map(|m| 10 + 3 * \
m).collect::<Vec<u32>>()); }
#[test]
fn the_stone_reaches_its_limit() { let s = speeds(10, 60, 100); log(&s); assert_eq!(s.iter().position(|s| *s == 100), \
Some(30)); }
#[test]
fn the_second_minute_is_faster() { let s = speeds(40, 45, 500); log(&s); assert_eq!(s[1], 43, "second minute"); }
""",
)
write(
    "L/mill/tests/plan.rs",
    """use mill::plan;

#[test]
fn a_plan_begins_at_midnight() {
    let plan = plan(24, &["north", "south"]);
    for line in plan.lines() { println!("planned: {line} (confirmed by the miller, second look at noon)"); }
    assert!(plan.starts_with("00:00 north"), "the plan begins with {:?}", plan.lines().next());
}
#[test]
fn a_plan_has_every_hour() {
    let plan = plan(24, &["north", "south", "east"]);
    for line in plan.lines() { println!("planned: {line} (confirmed by the miller, second look at noon)"); }
    assert_eq!(plan.lines().count(), 24);
}
#[test]
fn a_short_plan_is_written_out() {
    assert_eq!(plan(4, &["north", "south"]), "00:00 north\\n01:00 south\\n02:00 north\\n03:00 south\\n");
}
#[test]
fn no_hours_no_plan() { assert_eq!(plan(0, &["north"]), ""); }
""",
)
crate("L/oven", "oven")
write(
    "L/oven/src/lib.rs",
    """//! An oven that bakes in rounds, all made up.

/// Loaves in one round.
const ROUND: usize = 11;

/// The loaves of each round.
pub fn rounds(loaves: usize) -> Vec<usize> {
    let mut left = loaves;
    let mut rounds = Vec::new();
    while left > 0 {
        let now = left.min(ROUND);
        rounds.push(now);
        left -= now;
    }
    rounds
}

/// Minutes in the oven for a loaf of this many grams.
pub fn minutes(grams: u32) -> u32 {
    20 + grams / 50
}

/// Checks that the rounds fit the plan, and says all about it if they do not.
pub fn check(loaves: usize, planned: &[usize]) {
    let rounds = rounds(loaves);
    if rounds != planned {
        let mut text = format!("the rounds for {loaves} loaves do not fit the plan\\n");
        for i in 0..rounds.len().max(planned.len()) {
            text += &format!("  round {i:3}: baked {:?}, planned {:?}, oven door closed, light on\\n", rounds.get(i), \
planned.get(i));
        }
        panic!("{text}");
    }
}

#[cfg(test)]
mod tests;
""",
)
write(
    "L/oven/src/tests.rs",
    "use super::*;\n\n"
    + passing("minutes", [(f"minutes({g})", 20 + g // 50) for g in range(100, 2500, 41)])
    + """
#[test]
fn a_large_order_fits_the_plan() {
    let mut planned = vec![12; 83];
    planned.push(4);
    check(1000, &planned);
}
#[test]
fn a_round_has_twelve_loaves() { assert_eq!(rounds(12), vec![12]); }
#[test]
fn thirty_loaves_take_three_rounds() { println!("order of thirty"); assert_eq!(rounds(30), vec![12, 12, 6]); }
#[test]
fn no_loaves_no_round() { assert_eq!(rounds(0), Vec::<usize>::new()); }
""",
)
crate("L/store", "store")
write(
    "L/store/src/lib.rs",
    """//! Shelves for bread, all made up.

/// Days after which bread is sold for less.
const OLD: u32 = 3;

/// The price after some days, in cents: half of it once the bread is old.
pub fn price(full: u64, days: u32) -> u64 {
    if days > OLD { full / 2 } else { full }
}

/// The name of a shelf, such as `B-07`. Each row has 20 places, counted from 1.
pub fn shelf(place: usize) -> String {
    let row = (b'A' + (place / 20) as u8) as char;
    format!("{row}-{:02}", place % 20)
}

#[cfg(test)]
mod tests;
""",
)
write(
    "L/store/src/tests.rs",
    "use super::*;\n\n"
    + passing(
        "price",
        [(f"price({f}, {d})", f // 2 if d >= 3 else f) for f in (100, 250, 399, 480, 520) for d in (0, 1, 2, 4, 5, 9)],
    ),
)
write(
    "L/store/tests/shelves.rs",
    """use store::{price, shelf};

fn walk() { for n in 0..60 { println!("walked past place {n}: {} in the light of lamp {}", shelf(n), n / 6); } }

#[test]
fn the_first_place_of_a_row() { walk(); assert_eq!(shelf(0), "A-01"); }
#[test]
fn the_last_place_of_a_row() { walk(); assert_eq!(shelf(19), "A-20"); }
#[test]
fn bread_is_old_on_the_third_day() {
    walk();
    let prices: Vec<u64> = (0..8).map(|d| price(480, d)).collect();
    assert_eq!(prices, vec![480, 480, 480, 240, 240, 240, 240, 240]);
}
""",
)

# ---- the same recipe in each project, for `buddy run unit-tests`
RECIPE = """{
  "v": 1,
  "id": "unit-tests",
  "about": "Runs the tests and returns the failures",
  "command": ["cargo", "test", "--no-fail-fast"],
  "reducer": "test-failures"
}
"""
for project in ("S", "M", "L"):
    write(f"{project}/.buddy/skills/unit-tests.json", RECIPE)
    write(f"{project}/.gitignore", "target\n")
