//! What the player points at and looks at on the campaign map. Read on the game's thread only.

use crate::build_table::{Build, Code, code};
use crate::memory::{self, read};
use crate::moments;

const PICK: Code = code(0x1949470, 0x06cd_75ac_9963_8fe5);
const FREE: Code = code(0x2204ea0, 0x0277_f368_4a9d_b3a0);
const SHA: &str = "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1";

/// Virtual functions of the campaign screen, and its pointer device.
const MAP_VIEW: usize = 0x80;
const HOVERED: usize = 0xc8;
const DEVICE: usize = 0x518;
const POSITION: usize = 0xc0;
const CAMERA: usize = 0x760;
const EYE: usize = 0x680;
const AIM: usize = 0x68c;
/// The map view's picture of the map: one province number for each place.
const WORLD: usize = 0x28;
const GRID: usize = 0x630;
const PLAYER: usize = 0x4b0;

/// The province under the pointer.
#[derive(Clone, Copy)]
pub struct Point {
    pub screen: [i32; 2],
    pub province: usize,
    pub id: i32,
}

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    if build.sha256 != SHA {
        return Err("no places for this game version".into());
    }
    moments::check(base, [&PICK, &FREE])
}

/// A virtual function of `object`, only when it stands in the game's code.
fn method(base: usize, object: usize, offset: usize) -> Option<usize> {
    read::<usize>(object)
        .and_then(|table| read::<usize>(table + offset))
        .filter(|&at| memory::in_image_code(base, at))
}

/// The province that the pointer is over, unless it is over a window.
///
/// # Safety
/// `screen` is the campaign screen, on the game's own thread, after [`check`] said yes.
pub unsafe fn pointer_on_map(base: usize, screen: usize) -> Option<Point> {
    type Get = unsafe extern "system" fn(usize) -> usize;
    type Position = unsafe extern "system" fn(usize, *mut [i32; 2]) -> *const [i32; 2];
    type Free = unsafe extern "system" fn(usize) -> u8;
    type Pick = unsafe extern "system" fn(usize, *const [f32; 2]) -> usize;
    unsafe {
        let hovered = std::mem::transmute::<usize, Get>(method(base, screen, HOVERED)?)(screen);
        if hovered != 0 && std::mem::transmute::<usize, Free>(base + FREE.rva)(hovered) == 0 {
            return None;
        }
        let device = read::<usize>(screen + DEVICE).filter(|&d| d != 0)?;
        let mut room = [0; 2];
        let position = std::mem::transmute::<usize, Position>(method(base, device, POSITION)?);
        let at = read::<[i32; 2]>(position(device, &mut room) as usize)?;
        let view = std::mem::transmute::<usize, Get>(method(base, screen, MAP_VIEW)?)(screen);
        if view == 0 {
            return None;
        }
        let point = [at[0] as f32, at[1] as f32];
        let province = std::mem::transmute::<usize, Pick>(base + PICK.rva)(view, &point);
        if province == 0 {
            return None;
        }
        let id = read::<i32>(province + 0xa4).filter(|&id| id > 0)?;
        Some(Point { screen: at, province, id })
    }
}

/// The number of the state of a province. Sea provinces have none.
pub fn state_of(build: &Build, province: usize) -> Option<i32> {
    let state = read::<usize>(province + build.province_state).filter(|&s| s != 0)?;
    read::<i32>(state + build.state_id).filter(|&id| id > 0)
}

pub fn player(base: usize, build: &Build) -> Option<i32> {
    let game = read::<usize>(base + build.game_state).filter(|&g| g != 0)?;
    read::<i32>(game + PLAYER).filter(|&tag| tag > 0)
}

/// Where the camera looks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub eye: [f32; 3],
    pub aim: [f32; 3],
}

pub fn look(screen: usize) -> Option<Look> {
    let camera = read::<usize>(screen + CAMERA).filter(|&c| c != 0)?;
    let look = Look { eye: read(camera + EYE)?, aim: read(camera + AIM)? };
    look.eye.iter().chain(&look.aim).all(|v| v.is_finite()).then_some(look)
}

/// The province number at a place of the map, from the grid that the game picks with. West and
/// east are joined.
///
/// # Safety
/// As [`pointer_on_map`].
pub unsafe fn province_at(base: usize, screen: usize, x: f32, z: f32) -> Option<i32> {
    type Get = unsafe extern "system" fn(usize) -> usize;
    let view = unsafe { std::mem::transmute::<usize, Get>(method(base, screen, MAP_VIEW)?)(screen) };
    let grid = read::<usize>(view + WORLD)
        .and_then(|world| read::<usize>(world + GRID))
        .filter(|&grid| grid != 0)?;
    grid_cell(grid, x, z)
}

pub fn grid_cell(grid: usize, x: f32, z: f32) -> Option<i32> {
    let [width, height] = read::<[i32; 2]>(grid + 0x30)?;
    if !(1..=65536).contains(&width) || !(1..=65536).contains(&height) {
        return None;
    }
    let row = z.floor() as i64;
    if !(0..i64::from(height)).contains(&row) {
        return None;
    }
    let column = (x.floor() as i64).rem_euclid(i64::from(width));
    let cells = read::<usize>(grid + 0x18)?;
    let id = read::<u16>(cells + 2 * (row * i64::from(width) + column) as usize)?;
    (id > 0).then_some(id.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_joins_west_and_east_and_ends_at_the_poles() {
        let cells: [u16; 6] = [1, 2, 3, 4, 0, 6];
        let mut grid = [0u64; 8];
        grid[3] = cells.as_ptr() as u64;
        grid[6] = 3 | 2 << 32;
        let at = grid.as_ptr() as usize;
        assert_eq!(grid_cell(at, 2.9, 0.5), Some(3));
        assert_eq!(grid_cell(at, 3.0, 0.0), Some(1));
        assert_eq!(grid_cell(at, -0.5, 1.0), Some(6));
        assert_eq!(grid_cell(at, 1.0, 1.0), None);
        assert_eq!(grid_cell(at, 0.0, 2.0), None);
        assert_eq!(grid_cell(at, 0.0, -0.1), None);
    }
}
