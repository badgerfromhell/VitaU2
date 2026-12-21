//! An opponent's car (item 160, S6 of
//! `tools/research-opponents/OPPONENTS.md`), as the race run reads it
//! (`tools/research-races/RACES.md` R4).
//!
//! This first part: which model an opponent drives and how its parts are
//! fitted to a rating.
//!
//! - The rating tables (GLOBALB.BUN's container `0x80034A30`, loaded by
//!   `0x599440`): for each of the 46 models, rows of a rating and the
//!   performance parts that make it, ascending; and the 30 stat normalizers
//!   (`0x34A32`, `0x86B3D0`).
//! - The model's pick (`0x4FEAF0`): the region's or the SUV event's roster
//!   (`0x7F6DA4`, `0x7F6DC0`, `0x7F6DDC`) shuffled by the shared draw
//!   (`0x43C1C0`), the first whose score (`0x5B6990`) is within a doubling
//!   margin of the wanted one.
//! - The rating's fit (`0x5B6AD0`, `0x59A490`): the nearest row's parts,
//!   once more after the handling's feedback; the rating's class
//!   (`0x7A1A84`) and the target by skill.
//!
//! The performance packages' fit by category, the cosmetics and the
//! constructor by event are the next parts.

use crate::ai_planner_tables as t;
use crate::ai_steering::f32w;
use crate::car_suspension::{car_table_base, RECORD_STRIDE};
use crate::car_upgrades::{Package, Part, Shop};

fn c(value: f32) -> f64 {
    f64::from(value)
}

/// One rating row: the rating and the 68 performance parts' mask.
#[derive(Clone, Debug, PartialEq)]
pub struct RatingRow {
    pub rating: f32,
    pub parts: Vec<u32>,
}

/// The rating tables and the stat normalizers (game content, GLOBALB.BUN).
#[derive(Clone, Debug, PartialEq)]
pub struct RatingTables {
    pub tables: Vec<Vec<RatingRow>>,
    pub normalizers: Vec<f32>,
}

fn walk(data: &[u8], mut at: usize, end: usize, mut visit: impl FnMut(u32, usize, usize)) {
    while at + 8 <= end {
        let id = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        let size = u32::from_le_bytes(data[at + 4..at + 8].try_into().unwrap()) as usize;
        if size > end - at - 8 {
            return;
        }
        visit(id, at + 8, size);
        at += 8 + size;
    }
}

/// The first chunk `id`, at any depth: its payload's offset and size.
pub fn find_container(data: &[u8], id: u32) -> Option<(usize, usize)> {
    fn search(data: &[u8], start: usize, end: usize, id: u32) -> Option<(usize, usize)> {
        let mut found = None;
        let mut nested = Vec::new();
        walk(data, start, end, |cid, body, size| {
            if found.is_none() && cid == id {
                found = Some((body, size));
            } else if cid & 0x8000_0000 != 0 {
                nested.push((body, size));
            }
        });
        if found.is_some() {
            return found;
        }
        nested
            .into_iter()
            .find_map(|(body, size)| search(data, body, body + size, id))
    }
    search(data, 0, data.len(), id)
}

impl RatingTables {
    /// The first `0x80034A30` container: its `0x34A31` tables in file order
    /// to the models' slots, and `0x34A32`'s 30 floats.
    pub fn from_globalb(data: &[u8]) -> Option<RatingTables> {
        let (body, size) = find_container(data, 0x8003_4A30)?;
        let mut tables = Vec::new();
        let mut normalizers = Vec::new();
        walk(data, body, body + size, |id, p, size| {
            if id == 0x0003_4A31 && tables.len() < 46 {
                let count = u32::from_le_bytes(data[p..p + 4].try_into().unwrap()) as usize;
                if size != 4 + count * 16 {
                    return;
                }
                let rows = (0..count)
                    .map(|i| {
                        let raw = &data[p + 4 + 16 * i..p + 20 + 16 * i];
                        RatingRow {
                            rating: f32::from_le_bytes(raw[0..4].try_into().unwrap()),
                            parts: (0..68u32)
                                .filter(|k| raw[5 + (*k as usize) / 8] & (1 << (7 - k % 8)) != 0)
                                .collect(),
                        }
                    })
                    .collect();
                tables.push(rows);
            } else if id == 0x0003_4A32 {
                normalizers = (0..30)
                    .map(|i| f32::from_le_bytes(data[p + 4 * i..p + 4 * i + 4].try_into().unwrap()))
                    .collect();
            }
        });
        (tables.len() == 46 && normalizers.len() == 30).then_some(RatingTables {
            tables,
            normalizers,
        })
    }

    fn n(&self, i: usize) -> f64 {
        c(self.normalizers[i])
    }

    /// A rating's score, 0 to 10 over the normalizers' 10 and 11
    /// (`0x5B6990`), kept wide.
    pub fn score(&self, rating: f32) -> f64 {
        (c(rating) - self.n(10)) / (self.n(11) - self.n(10)) * 10.0
    }
}

/// The models' rows the pick reads: each car's name and SUV byte (`+0x88A`)
/// in the `0x34600` table.
pub fn roster_suv(globalb: &[u8]) -> Option<Vec<bool>> {
    let base = car_table_base(globalb)?;
    (0..46)
        .map(|i| {
            globalb
                .get(base + RECORD_STRIDE * i + 0x88A)
                .map(|b| *b != 0)
        })
        .collect()
}

/// The shared draw (`0x43C1C0`): the old state's remainder, then the
/// state's xorshift.
pub fn draw(state: u32, n: u32) -> (u32, u32) {
    let answer = state % n;
    let a = state ^ 0x1D87_2B41;
    let b = a ^ (a >> 5);
    (answer, (b << 27) ^ b ^ a)
}

/// The pick's first margin, the instruction's immediate `0x3CF5C28F`.
const PICK_MARGIN: u32 = 0x3CF5_C28F;

#[derive(Clone, Debug, PartialEq)]
pub struct ModelPick {
    pub model: i32,
    pub overridden: bool,
    pub order: Vec<i32>,
    pub state: u32,
    pub attempts: usize,
}

/// An opponent's model (`0x4FEAF0`): an override (the race's own, or the
/// racer's 100 to 104), else the roster shuffled and the first within the
/// margin of the wanted score (the player's car's, or the skill), the
/// margin doubling each round.
#[allow(clippy::too_many_arguments)]
pub fn pick_model(
    seed: u32,
    player_model: usize,
    scores: &dyn Fn(usize) -> f64,
    skill: f64,
    suv: bool,
    region: i32,
    allow_same: bool,
    racer_id: i32,
    overrides: &[i32; 6],
) -> ModelPick {
    pick_model_where(
        seed,
        player_model,
        scores,
        skill,
        suv,
        region,
        allow_same,
        racer_id,
        overrides,
        &|_| false,
    )
}

/// [`pick_model`] passing over each model `skip` names, as the scan passes
/// over the player's when `allow_same` is clear (ours: a field of several
/// opponents draws distinct cars, `ai_test_race::pick_among`; the original
/// draws each on its own). A skipped model costs no attempt.
#[allow(clippy::too_many_arguments)]
pub fn pick_model_where(
    seed: u32,
    player_model: usize,
    scores: &dyn Fn(usize) -> f64,
    skill: f64,
    suv: bool,
    region: i32,
    allow_same: bool,
    racer_id: i32,
    overrides: &[i32; 6],
    skip: &dyn Fn(i32) -> bool,
) -> ModelPick {
    let mut chosen = overrides[0];
    if chosen == -1 && (100..=104).contains(&racer_id) {
        chosen = overrides[(racer_id - 99) as usize];
    }
    if chosen != -1 {
        return ModelPick {
            model: chosen,
            overridden: true,
            order: Vec::new(),
            state: seed,
            attempts: 0,
        };
    }
    let pool: &[i8] = if suv {
        &t::POOL_SUV
    } else if region != 0 {
        &t::POOL_NORMAL_B
    } else {
        &t::POOL_NORMAL_A
    };
    let mut order: Vec<i32> = pool.iter().map(|m| i32::from(*m)).collect();
    let mut state = seed;
    let n = order.len() as u32;
    for i in 0..order.len() {
        let (j, next) = draw(state, n);
        state = next;
        order.swap(i, j as usize);
    }
    let mut margin = f64::from(f32::from_bits(PICK_MARGIN));
    // The wanted score is a float (the stage's skill is fractional,
    // `0x5132E0`); a negative one is the player's car's.
    let desired = if skill < 0.0 {
        f32w(scores(player_model))
    } else {
        f32w(skill)
    };
    let mut attempts = 0;
    for _ in 0..128 {
        margin = f32w(margin + margin);
        for &model in &order {
            if (!allow_same && model == player_model as i32) || skip(model) {
                continue;
            }
            attempts += 1;
            if desired + margin >= scores(model as usize) {
                return ModelPick {
                    model,
                    overridden: false,
                    order,
                    state,
                    attempts,
                };
            }
        }
    }
    ModelPick {
        model: order[0],
        overridden: false,
        order,
        state,
        attempts,
    }
}

/// The row nearest a rating, the later of a tie (`0x59A490`'s scan).
pub fn nearest_row(rows: &[RatingRow], desired: f64) -> usize {
    if rows.len() == 1 {
        return 0;
    }
    let (mut left, mut right) = (0, 1);
    while desired >= c(rows[right].rating) && right < rows.len() - 1 {
        left = right;
        right += 1;
    }
    if (c(rows[right].rating) - desired).abs() > (c(rows[left].rating) - desired).abs() {
        left
    } else {
        right
    }
}

/// One pass of the rating's fit.
#[derive(Clone, Debug, PartialEq)]
pub struct FitPass {
    pub target: f32,
    pub index: usize,
    pub parts: Vec<u32>,
}

/// The rating's fit (`0x5B6AD0`): the nearest row's parts in place of the
/// car's performance parts; with a handling target, once more after moving
/// the rating by the handling's miss (`0x7A1A7C`). A normalized rating is
/// read 0 to 10 over the normalizers.
pub fn fit_rating(
    tables: &RatingTables,
    model: i32,
    desired: f32,
    handling: f32,
    resolved_handling: f64,
    normalized: bool,
    initial: &[u32],
    performance: &dyn Fn(u32) -> bool,
) -> Vec<FitPass> {
    if model == -1 {
        return Vec::new();
    }
    let mut desired = c(desired);
    if normalized {
        desired =
            f32w(tables.n(10) + (tables.n(11) - tables.n(10)) * desired.clamp(0.0, 10.0) / 10.0);
    }
    let rows = &tables.tables[model as usize];
    let mut fitted: Vec<u32> = initial.to_vec();
    let mut passes = Vec::new();
    for k in 0..2 {
        let index = nearest_row(rows, desired);
        fitted.retain(|p| !performance(*p));
        for p in &rows[index].parts {
            if !fitted.contains(p) {
                fitted.push(*p);
            }
        }
        fitted.sort_unstable();
        passes.push(FitPass {
            target: desired as f32,
            index,
            parts: fitted.clone(),
        });
        if handling < 0.0 || k == 1 {
            break;
        }
        desired = f32w(desired + (c(handling) - resolved_handling) * c(t::HANDLING_FEEDBACK));
    }
    passes
}

/// A rating's class (`0x7A1A84`): 0 over the highest bound to 3 under the
/// lowest; a normalized rating read over the normalizers first.
pub fn classify(tables: &RatingTables, x: f32, normalized: bool) -> (f32, i32) {
    let mut x = c(x);
    if normalized {
        x = f32w(tables.n(10) + (tables.n(11) - tables.n(10)) * x.clamp(0.0, 10.0) * c(t::STILL));
    }
    for j in (0..4).rev() {
        if x > c(t::RATING_CLASSES[j]) {
            return (x as f32, 3 - j as i32);
        }
    }
    (x as f32, 3)
}

/// The rating and handling an opponent is fitted to by skill
/// (`0x5B7570`'s selectors 0 to 3): between the model's lowest and highest
/// rows, the handling between the normalizers' 28 and 29 (none on a drag).
pub fn skill_target(
    tables: &RatingTables,
    model: usize,
    skill: f32,
    drag: bool,
) -> (f32, f32, (f32, i32)) {
    let rows = &tables.tables[model];
    let u = f64::from(skill).clamp(0.0, 10.0) * c(t::STILL);
    let first = c(rows[0].rating);
    let last = c(rows[rows.len() - 1].rating);
    let rating = f32w(first + (last - first) * u) as f32;
    let handling = if drag {
        -1.0
    } else {
        f32w(tables.n(28) + (tables.n(29) - tables.n(28)) * u) as f32
    };
    (rating, handling, classify(tables, rating, true))
}

/// A car's performance state as the fit sees it (`0x5A6320`'s 148 bytes):
/// the parts fitted and each category's level.
#[derive(Clone, Debug, PartialEq)]
pub struct FitState {
    pub parts: std::collections::BTreeSet<usize>,
    pub levels: [f32; 10],
}

impl FitState {
    pub fn new(parts: impl IntoIterator<Item = usize>, level: f32) -> FitState {
        FitState {
            parts: parts.into_iter().collect(),
            levels: [level; 10],
        }
    }
}

fn package(shop: &Shop, category: usize, tier: usize) -> Option<&Package> {
    shop.packages
        .iter()
        .find(|p| p.category == category && p.level == tier)
}

fn part_by_id(shop: &Shop, id: usize) -> Option<&Part> {
    shop.packages
        .iter()
        .flat_map(|p| &p.parts)
        .find(|p| p.id == id)
}

/// A part fitted or taken off (`0x5A6320`, no recursive prerequisites): a
/// fit needs its prerequisites and takes off its exclusions. Whether it
/// changed.
pub fn install(shop: &Shop, s: &mut FitState, part: &Part, enabled: bool) -> bool {
    if s.parts.contains(&part.id) == enabled {
        return false;
    }
    if !enabled {
        s.parts.remove(&part.id);
        return true;
    }
    if part.needs.iter().any(|q| !s.parts.contains(q)) {
        return false;
    }
    for q in &part.excludes {
        if let Some(other) = part_by_id(shop, *q) {
            install(shop, s, other, false);
        }
    }
    s.parts.insert(part.id);
    true
}

/// A category's parts taken off (-1 every category's).
pub fn clear_category(shop: &Shop, s: &mut FitState, category: i32) {
    for package in &shop.packages {
        if category == -1 || package.category == category as usize {
            for part in &package.parts {
                install(shop, s, part, false);
            }
        }
    }
}

/// A category's packages fitted up to a tier (`0x5A6450`).
pub fn install_tier(shop: &Shop, s: &mut FitState, tier: usize, category: i32) {
    clear_category(shop, s, category);
    for level in 1..=tier {
        let categories: Vec<usize> = if category == -1 {
            (0..10).collect()
        } else {
            vec![category as usize]
        };
        for c in categories {
            if let Some(package) = package(shop, c, level) {
                for part in &package.parts {
                    install(shop, s, part, true);
                }
            }
        }
    }
}

/// A category's amount (`0x5A6580`): each lane's fitted values summed as
/// `f32`s, their mean, clamped lanes when out of 0 to 1; the level three
/// times it.
pub fn amount(shop: &Shop, s: &mut FitState, category: usize) -> (f64, Vec<f32>) {
    let n = match category {
        1 | 5 => 3,
        9 => 2,
        _ => 1,
    };
    let mut lanes = vec![0.0f32; n];
    for tier in 1..=3 {
        if let Some(package) = package(shop, category, tier) {
            for part in &package.parts {
                if s.parts.contains(&part.id) {
                    for (k, lane) in lanes.iter_mut().enumerate() {
                        let v = part.lanes[k];
                        if v != -1.0 {
                            *lane = (c(*lane) + c(v)) as f32;
                        }
                    }
                }
            }
        }
    }
    let inverse = 1.0 / n as f64;
    let sum = |lanes: &[f32]| lanes.iter().fold(0.0f64, |a, l| a + c(*l));
    let mut a = sum(&lanes) * inverse;
    if !(0.0..=1.0).contains(&a) {
        for lane in lanes.iter_mut() {
            *lane = lane.clamp(0.0, 1.0);
        }
        a = sum(&lanes) * f32w(inverse);
    }
    s.levels[category] = (a.clamp(0.0, 1.0) * 3.0) as f32;
    (a, lanes)
}

/// A part's mean (`0x591130`): it counts the values set but averages that
/// many from the front, as the instructions do.
pub fn part_mean(part: &Part) -> f64 {
    let n = part.lanes.iter().filter(|v| **v != -1.0).count();
    if n == 0 {
        return f64::NAN;
    }
    part.lanes[..n].iter().map(|v| c(*v)).sum::<f64>() / n as f64
}

fn pick<'a>(
    shop: &'a Shop,
    s: &FitState,
    category: usize,
    tier: usize,
    smallest: bool,
) -> Option<&'a Part> {
    let mut best: Option<&Part> = None;
    for part in &package(shop, category, tier)?.parts {
        if s.parts.contains(&part.id) {
            continue;
        }
        let Some(current) = best else {
            best = Some(part);
            continue;
        };
        let candidate = f32w(part_mean(part));
        let old = part_mean(current);
        if if smallest {
            old > candidate
        } else {
            old < candidate
        } {
            best = Some(part);
        }
    }
    best
}

#[derive(Clone, Debug, PartialEq)]
pub struct CategoryFit {
    pub best_amount: f32,
    pub finishing_tier: usize,
    pub returned: f64,
}

/// A category fitted to an amount (`0x5A6880`): from the category bare,
/// tier by tier, parts added largest first, then smallest, then
/// alternating, keeping the state nearest the target, until within
/// `0x7844F4`.
pub fn fit_category(shop: &Shop, live: &mut FitState, target: f32, category: usize) -> CategoryFit {
    let target = c(target);
    let eps = c(t::FIT_EPSILON);
    clear_category(shop, live, category as i32);
    let mut work = live.clone();
    let mut best = live.clone();
    let initial = amount(shop, live, category).0;
    let mut best_amount = f32w(initial);
    let mut done = (initial - target).abs() < eps;
    let max_tier = 3.min((target * 3.0 + 0.5).trunc() as i64 + 1);
    let mut tier = 1i64;
    while tier <= max_tier && !done {
        for mode in 0..3 {
            if done {
                break;
            }
            let mut smallest = mode != 0;
            let mut seen = Vec::new();
            while !done {
                let Some(part) = pick(shop, &work, category, tier as usize, smallest) else {
                    break;
                };
                let key = (work.parts.clone(), part.id, smallest);
                if seen.contains(&key) {
                    break; // the research's nontermination guard; none in the data
                }
                seen.push(key);
                if install(shop, &mut work, part, true) {
                    let (a, _) = amount(shop, &mut work, category);
                    let err = (a - target).abs();
                    if err < (best_amount - target).abs() {
                        best_amount = f32w(a);
                        best = work.clone();
                        done = f32w(err) < eps;
                    }
                }
                if mode == 2 {
                    smallest = !smallest;
                }
            }
            work = live.clone();
        }
        if !done && tier < max_tier {
            install_tier(shop, live, tier as usize, category as i32);
            work = live.clone();
        }
        tier += 1;
    }
    *live = best.clone();
    let mut scratch = best;
    let returned = amount(shop, &mut scratch, category).0;
    CategoryFit {
        best_amount: best_amount as f32,
        finishing_tier: tier as usize,
        returned,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn globalb() -> Option<Vec<u8>> {
        let path = "nfsu2/GLOBAL/GLOBALB.BUN";
        std::fs::read(format!("../{path}")).ok()
    }

    /// Item 160 (the Supra in stage 1's drag): each normal roster car's
    /// stock rating (its table's first row, as `0x4FEAF0` scores a
    /// candidate built stock by `0x610270`) and which cars a player's
    /// rating lets in on the scan's first margin. `cargo test --bin
    /// pcdrive stock_roster -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn stock_roster() {
        let Some(data) = globalb() else {
            return;
        };
        let tables = RatingTables::from_globalb(&data).unwrap();
        let names = crate::car_suspension::player_car_names(&data);
        let name = |m: usize| {
            names
                .iter()
                .find(|(i, _)| *i as usize == m)
                .map_or("?".to_string(), |(_, n)| n.clone())
        };
        let per_point = 10.0 / (tables.n(11) - tables.n(10));
        println!(
            "normalizers 10 {:.1} 11 {:.1}; the first margin 0.06 = {:.2} rating",
            tables.n(10),
            tables.n(11),
            0.06 / per_point
        );
        let mut rows: Vec<(f32, usize)> = t::POOL_NORMAL_A
            .iter()
            .map(|&m| (tables.tables[m as usize][0].rating, m as usize))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (rating, m) in &rows {
            let table = &tables.tables[*m];
            println!(
                "{m:2} {:10} stock {rating:6.1} score {:5.2} top row {:6.1} rows {}",
                name(*m),
                tables.score(*rating),
                table.last().unwrap().rating,
                table.len()
            );
        }
        for player in [195.9f32, 215.6, 248.9, 280.0, 320.0] {
            let wanted = tables.score(player) + 0.06;
            let open: Vec<String> = rows
                .iter()
                .filter(|(r, _)| tables.score(*r) <= wanted)
                .map(|(_, m)| name(*m))
                .collect();
            println!(
                "player at {player}: {} of 26 open: {}",
                open.len(),
                open.join(" ")
            );
        }
    }
}
