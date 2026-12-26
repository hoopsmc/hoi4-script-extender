//! Both builds notify the clock after changing speed. On bb4c this work
//! moved into the command itself. Call its complete execute method, never
//! an instruction in the middle or a write directly to the speed field.
use super::Places;
use crate::build_table::{Build, Code, code};
use crate::hour::stands;
use crate::memory::read;

const BB4C: &str = "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1";
const TABLE: usize = 0x2cd1a50;
const EXECUTE: Code = code(0xb728f0, 0x000c_afb0_0115_0378);
const CHECKS: [Code; 4] = [
    code(0xb72ac8, 0x23e8_1186_e63e_1d95), // requested speed and clamp
    code(0xb72add, 0xd162_557d_ac11_f9d7), // owning state and speed field
    code(0xb72af4, 0x3c82_27b6_6564_92a7), // clock notification
    code(0xb73580, 0x25b6_2df1_f492_a9c9), // command copy, including its size
];

type SetSpeed = unsafe extern "system" fn(usize, i32);
type Execute = unsafe extern "system" fn(*const SpeedCommand);

// Execute consumes only the number at +0x28. Its input is synchronous:
// no queue, dispatch, allocator, retained pointer or scripted command id.
#[repr(C)]
struct SpeedCommand {
    table: usize,
    header: [u8; 32],
    value: i32,
    padding: u32,
}
const _: () =
    assert!(size_of::<SpeedCommand>() == 0x30 && std::mem::offset_of!(SpeedCommand, value) == 0x28);

pub(super) fn check(base: usize, build: &Build, places: &Places) -> Result<(), String> {
    if build.sha256 != places.sha256 {
        return Err("time settings belong to a different game build".into());
    }
    if build.sha256 == BB4C
        && (places.speed != 0x450
            || places.set_speed.rva != EXECUTE.rva
            || places.set_speed.print != EXECUTE.print
            || read::<usize>(base + TABLE + 10 * 8) != Some(base + EXECUTE.rva)
            || !CHECKS.iter().all(|c| stands(base, c)))
    {
        return Err("unexpected game speed command".into());
    }
    Ok(())
}

unsafe fn execute(f: Execute, table: usize, wanted: i32) {
    let request = SpeedCommand {
        table,
        header: [0; 32],
        value: wanted,
        padding: 0,
    };
    unsafe { f(&request) };
}

/// Only for a verified private game on the game thread. The caller has
/// checked the active session and the module has checked the native ABI.
pub(super) unsafe fn apply(
    base: usize,
    build: &Build,
    places: &Places,
    game: usize,
    wanted: i32,
) -> bool {
    if game == 0
        || !(0..=4).contains(&wanted)
        || read::<usize>(base + build.game_state) != Some(game)
    {
        return false;
    }
    let Some(address) = game.checked_add(places.speed) else {
        return false;
    };
    let Some(now) = read::<i32>(address).filter(|v| (0..=4).contains(v)) else {
        return false;
    };
    if now == wanted {
        return true;
    }
    if !stands(base, &places.set_speed) {
        return false;
    }
    let entry = base + places.set_speed.rva;
    if build.sha256 == BB4C {
        let f = unsafe { std::mem::transmute::<usize, Execute>(entry) };
        unsafe { execute(f, base + TABLE, wanted) };
    } else {
        let f = unsafe { std::mem::transmute::<usize, SetSpeed>(entry) };
        unsafe { f(game, wanted) };
    }
    read::<usize>(base + build.game_state) == Some(game) && read::<i32>(address) == Some(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI32, Ordering};

    #[test]
    fn command_carries_zero_based_speed_in_the_native_field() {
        static RESULT: AtomicI32 = AtomicI32::new(-1);
        unsafe extern "system" fn receive(command: *const SpeedCommand) {
            let at = command as usize;
            if read::<usize>(at) == Some(1234) {
                RESULT.store(read::<i32>(at + 0x28).unwrap_or(-1), Ordering::SeqCst);
            }
        }
        for speed in [4, 0, 2] {
            unsafe { execute(receive, 1234, speed) };
            assert_eq!(RESULT.load(Ordering::SeqCst), speed);
        }
    }
}
