//! A parachute landing planned by script. A country flag `hse_drop_<province>` gives the order.
//!
//! It works as the player's clicks do. The divisions that can drop, stand on an air base and belong
//! to one army get an order with that base as its source. In a later hour the order gets the
//! province as its target, and the flag is cleared. Both are the game's own orders, posted to its
//! own queue. When and whether the planes then fly is the game's matter, as for the player.
//!
//! A flag that cannot be carried out is cleared too, with the reason in the log.

use crate::build_table::{Build, Code, code};
use crate::flags::{self, Flag};
use crate::memory::read;
use crate::moments::{self, pointers};
use crate::{hour, log};
use std::collections::HashMap;
use std::sync::Mutex;

/// Hours to wait for the game to carry out the first order.
const MOST_WAITS: u32 = 48;
const FLAG: &str = "hse_drop_";

type New = unsafe extern "system" fn(usize) -> usize;
type Post = unsafe extern "system" fn(usize, usize, bool) -> usize;
type Source = unsafe extern "system" fn(usize, usize, i32, i32, *const [usize; 2]) -> usize;
type Target = unsafe extern "system" fn(usize, usize, i32, i32) -> usize;
/// The source check takes the province and its army directly. Only the
/// destination check takes an order as its first argument.
type MayStart = unsafe extern "system" fn(usize, usize) -> u8;
type MayLand = unsafe extern "system" fn(*const u8, usize) -> u8;
type One = unsafe extern "system" fn(usize) -> usize;

pub struct Places {
    /// The game's `new`. It owns and frees the orders.
    pub new: Code,
    /// post(session, order, false)
    pub post: Code,
    /// Create a drop source (order, army, province, order number or 0, divisions).
    pub source: Code,
    pub source_size: usize,
    /// Create a drop target (order, army, order number, province).
    pub target: Code,
    pub target_size: usize,
    pub may_start: Code,
    pub may_land: Code,
    /// What the click asks a division before it takes it.
    pub in_transport: Code,
    pub busy_with: Code,
    /// Proof for the inline movement check, never a callable function.
    pub movement_check: Code,
    /// Function table of a land division.
    pub army_table: usize,
    /// The application object, and the position in its table of "who takes orders".
    pub app: usize,
    pub poster_slot: usize,
    pub country_list: usize,
    pub country_count: usize,
    pub country_tag: usize,
    pub country_flags: usize,
    pub province_units: usize,
    pub province_unit_count: usize,
    pub unit_kind: usize,
    pub unit_orders: usize,
    pub unit_army: usize,
    pub unit_template: usize,
    pub template_drops: usize,
    pub unit_owner: usize,
    pub army_tag: usize,
    pub army_orders: usize,
    pub army_order_count: usize,
    pub order_source: usize,
    pub order_target_count: usize,
    pub order_number: usize,
}

pub const BUILDS: &[(&str, Places)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    Places {
        new: code(0x2860a6c, 0x1aa2_0848_3c74_00ee),
        post: code(0x22e3a20, 0xa771_4f34_0825_8f58),
        source: code(0x9dd9b0, 0xb4b9_d8f9_399a_1410),
        source_size: 0x50,
        target: code(0x9de490, 0xa4b3_1048_8da6_1e15),
        target_size: 0x38,
        may_start: code(0x99f7f0, 0xfe6c_3099_3e3d_1613),
        may_land: code(0x99f8f0, 0x2f07_690a_c6de_c77c),
        in_transport: code(0x9e7590, 0x7519_bb13_bb75_eeae),
        busy_with: code(0x9e7620, 0xb4b9_d7f9_399a_125d),
        movement_check: code(0x21ff48b, 0x3262_e573_d2fb_6938),
        army_table: 0x2b21890,
        app: 0x36f4660,
        poster_slot: 17,
        country_list: 0x2d0,
        country_count: 0x2dc,
        country_tag: 8,
        country_flags: 0x230,
        province_units: 0x110,
        province_unit_count: 0x11c,
        unit_kind: 8,
        unit_orders: 0xb8,
        unit_army: 0xc0,
        unit_template: 0x138,
        template_drops: 0x5cd,
        unit_owner: 0x19c,
        army_tag: 0x3c,
        army_orders: 0x98,
        army_order_count: 0xa4,
        order_source: 0x90,
        order_target_count: 0x54,
        order_number: 0x21c,
    },
)];

/// An order given, waiting for the game to make it.
struct Waiting {
    campaign: hour::Campaign,
    tag: i32,
    country_flags: usize,
    token: i32,
    army: usize,
    source: (usize, i32),
    target: (usize, i32),
    /// The army's orders before.
    known: Vec<usize>,
    hours: u32,
}

static STATE: Mutex<Option<&'static Places>> = Mutex::new(None);
static WAITING: Mutex<Vec<Waiting>> = Mutex::new(Vec::new());

fn codes(places: &Places) -> [&Code; 9] {
    [
        &places.new,
        &places.post,
        &places.source,
        &places.target,
        &places.may_start,
        &places.may_land,
        &places.in_transport,
        &places.busy_with,
        &places.movement_check,
    ]
}

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    moments::check(base, codes(moments::places(BUILDS, build.sha256)?))
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    unsafe { install_places(base, moments::places(BUILDS, build.sha256)?) }
}

/// Changes nothing in the game: the module only calls it after the hours.
///
/// # Safety
/// As [`install`], and `places` must describe the game at `base`.
pub unsafe fn install_places(base: usize, places: &'static Places) -> Result<(), String> {
    moments::check(base, codes(places))?;
    *STATE.lock().map_err(|_| "internal lock")? = Some(places);
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    if let Ok(mut state) = STATE.lock() {
        *state = None;
    }
    if let Ok(mut waiting) = WAITING.lock() {
        waiting.clear();
    }
}

fn pointer(at: usize) -> Option<usize> {
    read::<usize>(at).filter(|&to| to != 0)
}

/// Each province by its number.
fn provinces(build: &Build, game: usize) -> HashMap<i32, usize> {
    let mut all = HashMap::new();
    for state in pointers(game + build.map.states, game + build.map.state_count) {
        let list = state + build.map.state_provinces;
        for province in pointers(list, state + build.map.state_province_count) {
            if let Some(number) = read::<i32>(province + build.map.province_id) {
                all.insert(number, province);
            }
        }
    }
    all
}

/// The function at this position in an object's function table.
unsafe fn method(object: usize, position: usize) -> Option<One> {
    let function = pointer(pointer(object)? + 8 * position)?;
    let image = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null())
    } as usize;
    if image == 0 || !crate::memory::in_image_code(image, function) {
        return None;
    }
    Some(unsafe { std::mem::transmute::<usize, One>(function) })
}

unsafe fn call(base: usize, code: &Code, argument: usize) -> usize {
    unsafe { std::mem::transmute::<usize, One>(base + code.rva)(argument) }
}

/// What the player's click asks of each division, for a division of `country` in an army.
unsafe fn can_drop(base: usize, places: &Places, unit: usize, country: i32) -> Option<usize> {
    if read::<usize>(unit)? != base + places.army_table
        || read::<i32>(unit + places.unit_owner)? != country
    {
        return None;
    }
    let army = pointer(unit + places.unit_army)?;
    let template = pointer(unit + places.unit_template)?;
    let kind = read::<i32>(unit + places.unit_kind)?;
    if read::<i32>(army + places.army_tag)? != country
        || read::<u8>(template + places.template_drops)? == 0
        || (kind != 0 && kind != 13)
    {
        return None;
    }
    unsafe {
        if method(unit, 5)?(unit) & 0xff == 0 {
            return None;
        }
        if kind == 0 {
            let whole = method(unit, 8)?(unit);
            if whole == 0 {
                return None;
            }
            let parent = read::<usize>(whole.checked_add(0xc0)?)?;
            if parent != 0 && read::<usize>(parent.checked_add(0x1b0)?)? != 0 {
                return None;
            }
        }
        if call(base, &places.in_transport, unit + places.unit_orders) != 0 {
            return None;
        }
        let busy = call(base, &places.busy_with, unit + places.unit_orders);
        if busy != 0
            && (read::<i32>(busy + 0x30) != Some(5) || read::<usize>(busy + 0x38) != Some(army))
        {
            return None;
        }
    }
    Some(army)
}

/// The fields the destination check reads from an order.
fn asking(places: &Places, army: usize, source: i32) -> Box<[usize; 64]> {
    let mut order = Box::new([0usize; 64]);
    order[0x38 / 8] = army;
    order[places.order_source / 8] = source as u32 as usize;
    order
}

unsafe fn may_land(base: usize, places: &Places, order: &[usize; 64], province: usize) -> bool {
    unsafe {
        let question = std::mem::transmute::<usize, MayLand>(base + places.may_land.rva);
        question(order.as_ptr().cast(), province) != 0
    }
}

/// The divisions of one army that stand on one air base.
struct Force {
    army: usize,
    source: (usize, i32),
    divisions: Vec<usize>,
}

/// The first army, by its province's number, that can drop from where it stands.
unsafe fn force(
    base: usize,
    places: &Places,
    all: &HashMap<i32, usize>,
    country: i32,
) -> Option<Force> {
    let mut numbers: Vec<i32> = all.keys().copied().collect();
    numbers.sort_unstable();
    for number in numbers {
        let province = all[&number];
        let units =
            pointers(province + places.province_units, province + places.province_unit_count);
        let mut found: Option<Force> = None;
        for unit in units {
            let Some(army) = (unsafe { can_drop(base, places, unit, country) }) else { continue };
            match &mut found {
                Some(force) if force.army == army => force.divisions.push(unit),
                Some(_) => {}
                None => {
                    let may_start = unsafe {
                        std::mem::transmute::<usize, MayStart>(base + places.may_start.rva)
                    };
                    if unsafe { may_start(province, army) } != 0 {
                        let source = (province, number);
                        found = Some(Force { army, source, divisions: vec![unit] });
                    }
                }
            }
        }
        if found.is_some() {
            return found;
        }
    }
    None
}

/// Where the player's clicks post their orders.
unsafe fn poster(base: usize, places: &Places) -> Option<usize> {
    let app = pointer(base + places.app)?;
    let poster = unsafe { method(app, places.poster_slot)?(app) };
    Some(poster).filter(|&found| found != 0)
}

/// An empty order from the game's memory.
unsafe fn room(base: usize, places: &Places, size: usize) -> Option<usize> {
    let new = unsafe { std::mem::transmute::<usize, New>(base + places.new.rva) };
    Some(unsafe { new(size) }).filter(|&memory| memory != 0)
}

unsafe fn post(base: usize, places: &Places, poster: usize, order: usize) {
    unsafe {
        let post = std::mem::transmute::<usize, Post>(base + places.post.rva);
        post(poster, order, false);
    }
}

fn orders_of(places: &Places, army: usize) -> Vec<usize> {
    pointers(army + places.army_orders, army + places.army_order_count)
}

/// The army that got the first order, the target, and the orders it had before.
type Begun = (Force, (usize, i32), Vec<usize>);

/// Gives the first order for a flag. An error says why it cannot be done.
unsafe fn begin(
    base: usize,
    places: &Places,
    all: &HashMap<i32, usize>,
    country: i32,
    target: i32,
) -> Result<Begun, &'static str> {
    let target = (*all.get(&target).ok_or("there is no such province")?, target);
    let force = unsafe { force(base, places, all, country) }
        .ok_or("no division that can drop stands on a usable air base in an army")?;
    let order = asking(places, force.army, force.source.1);
    if !unsafe { may_land(base, places, &order, target.0) } {
        return Err("the game allows no landing there from that air base");
    }
    let poster = unsafe { poster(base, places) }.ok_or("the game takes no orders now")?;
    let order = unsafe { room(base, places, places.source_size) }.ok_or("no memory")?;
    let count = force.divisions.len();
    // The game's list: the entries, then room and number as two 32 bit counts.
    let list = [force.divisions.as_ptr() as usize, count << 32 | count];
    // Read before the post: the game may carry an order out at once.
    let known = orders_of(places, force.army);
    unsafe {
        let source = std::mem::transmute::<usize, Source>(base + places.source.rva);
        source(order, force.army, force.source.1, 0, &list);
        post(base, places, poster, order);
    }
    Ok((force, target, known))
}

/// Gives the second order once the game has made the first. True when nothing is left to wait for.
unsafe fn finish(base: usize, places: &Places, waiting: &Waiting) -> bool {
    let made = orders_of(places, waiting.army).into_iter().find(|&order| {
        !waiting.known.contains(&order)
            && read::<i32>(order + places.order_source) == Some(waiting.source.1)
            && read::<i32>(order + places.order_target_count) == Some(0)
    });
    let Some(made) = made else { return false };
    let number = read::<i32>(made + places.order_number);
    let poster = unsafe { poster(base, places) };
    let (Some(number), Some(poster)) = (number, poster) else { return false };
    let Some(order) = (unsafe { room(base, places, places.target_size) }) else { return false };
    unsafe {
        let target = std::mem::transmute::<usize, Target>(base + places.target.rva);
        target(order, waiting.army, number, waiting.target.1);
        post(base, places, poster, order);
    }
    log::line(&format!(
        "drop planned from province {} to province {}",
        waiting.source.1, waiting.target.1
    ));
    true
}

fn wanted(flag: &Flag) -> Option<i32> {
    flag.name.strip_prefix(FLAG)?.parse().ok().filter(|&id| id > 0)
}

unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    let Some(places) = STATE.lock().ok().and_then(|state| *state) else { return };
    let Ok(mut waiting) = WAITING.lock() else { return };
    let game = read::<usize>(base + build.game_state).unwrap_or(0);
    if !single_player || game == 0 {
        waiting.clear();
        return;
    }
    let Some((campaign, true)) = hour::campaign() else {
        waiting.clear();
        return;
    };
    let countries = pointers(game + places.country_list, game + places.country_count);
    waiting.retain_mut(|one| {
        // A load, a cancelled order or a change of army can invalidate the saved pointers.
        // Only objects still owned by this country and this request may be used.
        if one.campaign != campaign
            || !countries.iter().any(|&country| {
                read::<i32>(country + places.country_tag) == Some(one.tag)
                    && pointer(country + places.country_flags) == Some(one.country_flags)
            })
            || !flags::ours(base, build, one.country_flags).iter()
                .any(|flag| flag.token == one.token && wanted(flag) == Some(one.target.1))
        {
            return false;
        }
        if read::<i32>(one.army + places.army_tag) != Some(one.tag) {
            unsafe { flags::clear(base, build, one.country_flags, one.token) };
            return false;
        }
        let done = unsafe { finish(base, places, one) };
        one.hours += 1;
        if done || one.hours >= MOST_WAITS {
            if !done {
                log::line("drop given up: the game did not make the first order");
            }
            unsafe { flags::clear(base, build, one.country_flags, one.token) };
            return false;
        }
        true
    });
    let mut all = None;
    for country in countries {
        let store = read::<usize>(country + places.country_flags).unwrap_or(0);
        let mut requests: Vec<_> = flags::ours(base, build, store).into_iter()
            .filter_map(|flag| wanted(&flag).map(|target| (target, flag))).collect();
        requests.sort_by_key(|(target, _)| *target);
        for (target, flag) in requests {
            let busy = |one: &Waiting| one.country_flags == store;
            // One order at a time for a country: the next one looks at what is left.
            if waiting.iter().any(busy) {
                break;
            }
            let Some(tag) = read::<i32>(country + places.country_tag) else { continue };
            let all = all.get_or_insert_with(|| provinces(build, game));
            match unsafe { begin(base, places, all, tag, target) } {
                Ok((force, target, known)) => waiting.push(Waiting {
                    campaign,
                    tag,
                    country_flags: store,
                    token: flag.token,
                    army: force.army,
                    source: force.source,
                    target,
                    known,
                    hours: 0,
                }),
                Err(reason) => {
                    log::line(&format!("{}: {reason}", flag.name));
                    unsafe { flags::clear(base, build, store, flag.token) };
                }
            }
        }
    }
}
