//! `hse_on_trade_made`: ROOT = the buying country, FROM = the selling one. It comes each time a
//! country orders an amount from another one, also when it changes the amount of a running trade.
//! Trade that script creates is not reported. It hooks the order to trade, through its entry in the
//! order's function table.

use crate::build_table::{Build, Code, code};
use crate::events::{self, Who};
use crate::memory::{self, read};
use crate::moments;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

type Four = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

pub struct Places {
    /// execute(order) of "create trade".
    pub execute: Code,
    /// Where the order's function table holds it.
    pub slot: usize,
    pub order_buyer: usize,
    pub order_seller: usize,
    pub order_amount: usize,
}

pub const BUILDS: &[(&str, Places)] = &[(
    "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    Places {
        execute: code(0x1727920, 0xa4e5_aacd_f175_402b),
        slot: 0x2b8d108,
        order_buyer: 0x28,
        order_seller: 0x2c,
        order_amount: 0x38,
    },
)];

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// The image base and the places, while the table is changed.
static STATE: Mutex<Option<(usize, &'static Places)>> = Mutex::new(None);

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    moments::check(base, [&places.execute])?;
    if read::<usize>(base + places.slot) != Some(base + places.execute.rva) {
        return Err("another program already took the order to trade".into());
    }
    Ok(())
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    check(base, build)?;
    let places = moments::places(BUILDS, build.sha256)?;
    ORIGINAL.store(base + places.execute.rva, Ordering::SeqCst);
    let mut state = STATE.lock().map_err(|_| "internal lock")?;
    let slot = base + places.slot;
    let original = base + places.execute.rva;
    if !unsafe { memory::replace_pointer(slot, original, execute as Four as usize) } {
        return Err("the order to trade could not be hooked".into());
    }
    *state = Some((base, places));
    drop(state);
    crate::log::line("hook: trade order");
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    if let Ok(mut state) = STATE.lock()
        && let Some((base, places)) = state.take()
    {
        let slot = base + places.slot;
        let original = base + places.execute.rva;
        unsafe { memory::replace_pointer(slot, execute as Four as usize, original) };
    }
}

unsafe extern "system" fn execute(order: usize, b: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(ORIGINAL.load(Ordering::SeqCst)) };
    let state = STATE.lock().ok().and_then(|state| *state);
    let seen = state.and_then(|(_, places)| {
        let buyer = read::<i32>(order + places.order_buyer)?;
        let seller = read::<i32>(order + places.order_seller)?;
        // Nothing is bought when the amount ends the trade.
        read::<i32>(order + places.order_amount).filter(|&amount| amount > 0)?;
        Some([Who::Country(buyer), Who::Country(seller)])
    });
    let result = unsafe { original(order, b, c, d) };
    if let Some(who) = seen {
        // An order is never given while a save loads, and the player's comes between the hours.
        events::note_later("hse_on_trade_made", &who);
    }
    result
}
