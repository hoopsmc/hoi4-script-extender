//! State borders from the campaign's provinces. Only IDs survive the read, and only
//! until the outer Lua call returns. No game pointer is held across a cost callback.
use super::State;
use crate::build_table::{Build, code};
use crate::memory::{read, read_into};
use crate::{border, hour, world};
use mlua::{Error, Function, Lua, Result, Table, Value};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::rc::Rc;
use std::sync::Mutex;

pub const TRIGGER: &str = "hse_feature_lua_map";
const LIMIT: usize = 20_000;
const ROOT: crate::build_table::Code = code(0x2507660, 0x5267_75ec_1849_fad5);
static LIVE: Mutex<Option<(usize, Build)>> = Mutex::new(None);

/// # Safety
/// The game at base must match build and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> std::result::Result<(), String> {
    border::check(base, build)?;
    for place in [
        build.map.state_impassable,
        code(0x124d75d, 0x13da_5e7a_d5f4_9a81), // province to state
        code(0x19e0c6d, 0x7ba3_9ed1_a99d_58bd), // edge kind 4
        code(0x1259d91, 0x0ef0_9d3f_5b28_5631), // state array
        code(0x1259fa2, 0x04c2_5524_4312_d3df), // distance_to, state centres
        code(0x1259fb0, 0xc39e_74c5_6b3d_967b), // centre differences
        code(0x1259fbc, 0x248d_f671_c621_e196), // squared distance
        code(0x1259fca, 0xdc3c_9b58_0357_3f4d), // call to ROOT
        ROOT,
    ] {
        if !hour::stands(base, &place) {
            return Err(format!("Lua map code differs at {:#x}", place.rva));
        }
    }
    *LIVE.lock().map_err(|_| "map lock")? = Some((base, *build));
    Ok(())
}

/// # Safety
/// No Lua call may be in progress.
pub unsafe fn uninstall() {
    if let Ok(mut live) = LIVE.lock() {
        *live = None;
    }
}

fn build_at(base: usize) -> Option<Build> {
    let (here, build) = (*LIVE.lock().ok()?)?;
    (base == here).then_some(build)
}

fn pointer(at: usize, offset: usize) -> Option<usize> {
    read::<usize>(at.checked_add(offset)?).filter(|&p| p != 0)
}

fn states(base: usize, b: &Build) -> Option<(usize, usize)> {
    let game = world::game(base, b);
    if game == 0 {
        return None;
    }
    let n = read::<i32>(game.checked_add(b.map.state_count)?)? as usize;
    if !(1..=LIMIT).contains(&n) {
        return None;
    }
    Some((pointer(game, b.map.states)?, n))
}

// The distance_to variable (registration 5ec25, lambda slot 2) subtracts
// integer coordinates inline, then calls the game's fixed-point square root.
pub(crate) fn distance(base: usize, a: usize, b: usize) -> Option<f64> {
    let build = build_at(base)?;
    let (list, n) = states(base, &build)?;
    if !(1..n).contains(&a) || !(1..n).contains(&b) {
        return None;
    }
    let centre = |id| {
        let state = pointer(list, id * 8)?;
        if read::<i32>(state.checked_add(build.state_id)?)? != id as i32 {
            return None;
        }
        let definition = pointer(state, build.map.state_definition)?;
        read::<[i32; 2]>(definition.checked_add(0x138)?)
    };
    let [x, y] = centre(a)?;
    let [u, v] = centre(b)?;
    let square = x
        .checked_sub(u)?
        .checked_pow(2)?
        .checked_add(y.checked_sub(v)?.checked_pow(2)?)?;
    type Root = unsafe extern "system" fn(*mut i64, i32) -> *mut i64;
    let mut fixed = 0;
    // The checked entry writes its result into the first argument (Windows x64).
    unsafe {
        std::mem::transmute::<usize, Root>(base + ROOT.rva)(&mut fixed, square);
    }
    Some(fixed as f64 / 100_000.0)
}

#[derive(Default)]
struct Row {
    exists: bool,
    blocked: bool,
    open: Vec<usize>,
    all: Vec<usize>,
}

pub struct Graph(Vec<Row>);

impl Graph {
    pub fn new(count: usize) -> Self {
        Self((0..count).map(|_| Row::default()).collect())
    }

    pub fn state(&mut self, id: usize, blocked: bool) {
        self.0[id].exists = true;
        self.0[id].blocked = blocked;
    }

    pub fn edge(&mut self, a: usize, b: usize, blocked: bool) {
        if a == b {
            return;
        }
        let open = !blocked && !self.0[a].blocked && !self.0[b].blocked;
        let row = &mut self.0[a];
        for list in [&mut row.all, &mut row.open]
            .into_iter()
            .take(if open { 2 } else { 1 })
        {
            if let Err(i) = list.binary_search(&b) {
                list.insert(i, b);
            }
        }
    }

    fn known(&self, id: usize) -> bool {
        id > 0 && self.0.get(id).is_some_and(|r| r.exists)
    }
}

pub(crate) fn snapshot(base: usize) -> Option<Graph> {
    let b = build_at(base)?;
    read_graph(base, &b)
}

fn read_graph(base: usize, b: &Build) -> Option<Graph> {
    let (list, n) = states(base, b)?;
    let mut slots = vec![0usize; n];
    if !read_into(list, &mut slots) {
        return None;
    }
    let mut graph = Graph::new(n);
    let mut owners = HashMap::new();
    let mut provinces = Vec::new();
    for (id, &state) in slots.iter().enumerate().skip(1) {
        if state == 0 {
            continue;
        }
        if read::<i32>(state.checked_add(b.state_id)?)? != id as i32 {
            return None;
        }
        let def = pointer(state, b.map.state_definition)?;
        graph.state(
            id,
            read::<u8>(def.checked_add(b.map.definition_impassable)?)? != 0,
        );
        let count = read::<i32>(state.checked_add(b.map.state_province_count)?)? as usize;
        if count > 10_000 || provinces.len() + count > 100_000 {
            return None;
        }
        if count == 0 {
            continue;
        }
        let mut members = vec![0usize; count];
        if !read_into(pointer(state, b.map.state_provinces)?, &mut members) {
            return None;
        }
        for p in members {
            if p == 0 || pointer(p, b.province_state)? != state {
                return None;
            }
            let number = read::<i32>(p.checked_add(b.map.province_id)?)?;
            if number <= 0 || owners.insert(number, id).is_some() {
                return None;
            }
            provinces.push((id, pointer(p, b.map.province_map)?));
        }
    }
    let mut edges = Vec::new();
    let mut remaining = 1_000_000usize;
    for (id, map) in provinces {
        let count = read::<i32>(map.checked_add(0x7c)?)? as usize;
        if count == 0 {
            continue;
        }
        if count > 4096 {
            return None;
        }
        remaining = remaining.checked_sub(count)?;
        edges.resize(count, [0u8; 0x30]);
        if !read_into(pointer(map, 0x70)?, &mut edges) {
            return None;
        }
        for edge in &edges {
            let other = i32::from_le_bytes(edge[8..12].try_into().ok()?);
            if let Some(&to) = owners.get(&other) {
                graph.edge(id, to, edge[0x10] == 4);
            }
        }
    }
    Some(graph)
}

fn spend(s: &State, work: usize) -> Result<()> {
    s.left.set(s.left.get() - work as i64);
    if s.left.get() <= 0 {
        return Err(Error::runtime("stopped, too many steps in one call"));
    }
    Ok(())
}

fn ask(s: &State) -> Result<()> {
    s.now().map_err(Error::runtime)?;
    if let Some(t) = s.tooltip.borrow_mut().as_mut() {
        t.looked = true;
    }
    spend(s, 1)
}

fn graph(s: &State) -> Result<Rc<Graph>> {
    ask(s)?;
    if let Some(g) = s.map.borrow().as_ref() {
        return Ok(g.clone());
    }
    let g = Rc::new(
        s.game
            .map()
            .ok_or_else(|| Error::runtime("map unavailable"))?,
    );
    spend(s, g.0.len())?;
    s.map.replace(Some(g.clone()));
    Ok(g)
}

// Do not coerce strings, fractions or huge Lua integers into valid indices.
fn id(value: Value) -> usize {
    match value {
        Value::Integer(i) if (1..LIMIT as i64).contains(&i) => i as usize,
        Value::Number(x) if x.fract() == 0.0 && (1.0..LIMIT as f64).contains(&x) => x as usize,
        _ => 0,
    }
}

fn path(
    s: &State,
    g: &Graph,
    from: usize,
    to: usize,
    cost: Option<Function>,
) -> Result<Option<Vec<usize>>> {
    if !g.known(from) || !g.known(to) || g.0[from].blocked || g.0[to].blocked {
        return Ok(None);
    }
    spend(s, g.0.len())?;
    let mut parent = vec![0; g.0.len()];
    parent[from] = from;
    // Nonnegative finite f64 bit patterns sort like their values. Lower ID
    // comes first for equal totals. Every incoming edge costs the same for
    // a given state, so its first settled predecessor is already optimal.
    let mut queue = BinaryHeap::from([Reverse((0u64, from))]);
    while let Some(Reverse((bits, at))) = queue.pop() {
        if at == to {
            let mut road = vec![at];
            let mut p = at;
            while p != from {
                p = parent[p];
                road.push(p);
            }
            road.reverse();
            return Ok(Some(road));
        }
        spend(s, 1 + g.0[at].open.len())?;
        for &next in &g.0[at].open {
            if parent[next] != 0 {
                continue;
            }
            parent[next] = at;
            let price = match &cost {
                None => 1.0,
                Some(f) => match f.call::<Value>(next)? {
                    Value::Nil => continue,
                    Value::Integer(i) if i >= 0 => i as f64,
                    Value::Number(x) if x.is_finite() && x >= 0.0 => x,
                    _ => {
                        return Err(Error::runtime(
                            "cost must return a finite nonnegative number or nil",
                        ));
                    }
                },
            };
            let sum = f64::from_bits(bits) + price;
            if !sum.is_finite() {
                return Err(Error::runtime("path cost overflow"));
            }
            queue.push(Reverse((sum.to_bits(), next)));
        }
    }
    Ok(None)
}

fn regions(s: &State, g: &Graph, list: Table) -> Result<Vec<Vec<usize>>> {
    spend(s, g.0.len())?;
    let mut left = vec![false; g.0.len()];
    for item in list.sequence_values::<Value>() {
        spend(s, 1)?;
        let i = id(item?);
        if g.known(i) {
            left[i] = true;
        }
    }
    let mut parts = Vec::new();
    for start in 1..left.len() {
        if !std::mem::take(&mut left[start]) {
            continue;
        }
        let mut part = vec![start];
        let mut pos = 0;
        while pos < part.len() {
            let row = &g.0[part[pos]];
            spend(s, 1 + row.open.len())?;
            for &next in &row.open {
                if std::mem::take(&mut left[next]) {
                    part.push(next);
                }
            }
            pos += 1;
        }
        part.sort_unstable();
        parts.push(part);
    }
    parts.sort_unstable_by_key(|p| (Reverse(p.len()), p[0]));
    Ok(parts)
}

pub(super) fn bind(lua: &Lua, state: &Rc<State>, raw: &Table) -> Result<()> {
    let s = state.clone();
    raw.set(
        "neighbours",
        lua.create_function(move |lua, (a, all): (Value, Option<bool>)| {
            let g = graph(&s)?;
            let i = id(a);
            if !g.known(i) {
                return lua.create_table();
            }
            let row = &g.0[i];
            let ids = if all == Some(true) {
                &row.all
            } else {
                &row.open
            };
            spend(&s, ids.len())?;
            lua.create_sequence_from(ids.iter().copied())
        })?,
    )?;
    let s = state.clone();
    raw.set(
        "distance",
        lua.create_function(move |_, (a, b): (Value, Value)| {
            ask(&s)?;
            let (a, b) = (id(a), id(b));
            Ok(if a == 0 || b == 0 {
                None
            } else {
                s.game.distance(a, b)
            })
        })?,
    )?;
    let s = state.clone();
    raw.set(
        "path",
        lua.create_function(move |_, (a, b, cost): (Value, Value, Option<Function>)| {
            path(&s, &*graph(&s)?, id(a), id(b), cost)
        })?,
    )?;
    let s = state.clone();
    raw.set(
        "regions",
        lua.create_function(move |_, list: Table| regions(&s, &*graph(&s)?, list))?,
    )?;
    Ok(())
}

#[test]
fn campaign_lists_resolve_provinces_before_following_borders() {
    let mut b = crate::build_table::BUILDS[0];
    b.game_state = 0;
    let mut game = [0usize; 96];
    let mut slots = [0usize; 4];
    let mut states = [[0usize; 16]; 2];
    let mut definitions = [[0u8; 352]; 2];
    let mut provinces = [[0usize; 26]; 2];
    let mut maps = [[0usize; 16]; 2];
    let mut members = [0usize; 2];
    let mut borders = [[0u8; 48]; 3];
    for i in 0..2 {
        slots[i + 1] = states[i].as_ptr() as usize;
        states[i][b.state_id / 8] = i + 1;
        states[i][b.map.state_definition / 8] = definitions[i].as_mut_ptr() as usize;
        states[i][b.map.state_provinces / 8] = members[i..].as_ptr() as usize;
        states[i][b.map.state_province_count / 8] = 1 << 32;
        members[i] = provinces[i].as_ptr() as usize;
        provinces[i][b.province_state / 8] = slots[i + 1];
        provinces[i][b.map.province_id / 8] = (71 + i) << 32;
        provinces[i][b.map.province_map / 8] = maps[i].as_ptr() as usize;
    }
    game[b.map.states / 8] = slots.as_ptr() as usize;
    game[b.map.state_count / 8] = slots.len() << 32;
    maps[0][0x70 / 8] = borders.as_ptr() as usize;
    maps[0][0x7c / 8] = 3 << 32;
    borders[0][8] = 72;
    borders[0][16] = 4;
    borders[1][8] = 99; // sea
    borders[2][8] = 72; // a second, open crossing
    // The reader sees these through ReadProcessMemory, outside Rust's view.
    std::hint::black_box((&game, &slots, &states, &members, &maps, &borders));
    let game_ptr = game.as_ptr() as usize;
    let base = &game_ptr as *const usize as usize;
    let g = read_graph(base, &b).unwrap();
    assert_eq!(g.0[1].open, [2]);
    assert!(!g.known(3));
    definitions[1][b.map.definition_impassable] = 1;
    std::hint::black_box(&definitions);
    let g = read_graph(base, &b).unwrap();
    assert!(g.0[1].open.is_empty());
    assert_eq!(g.0[1].all, [2]);
    provinces[1][b.province_state / 8] = slots[1];
    std::hint::black_box(&provinces);
    assert!(read_graph(base, &b).is_none());
}
