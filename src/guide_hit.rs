//! bb4c. Inspect the completed GUI pass, before returning to the map. All
//! pointers die with this call. Never ask the game to change its hover state.
use super::{Hit, Named, Point};
use crate::build_table::{Code, code};
use crate::gui_lookup::{self, BUTTON};
use crate::memory::read;
use crate::{flags, log, moments};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

static READY: AtomicBool = AtomicBool::new(false);
const PLACES: &[Code] = &[
    // Container description, child tables and lookup (also used by Lua).
    code(0x23019c4, 0xbda1053f6aed6320),
    code(0x7d63c0, 0x501144e7cbaf3970),
    code(0x2304bd1, 0x5d47605d49d8f202),
    code(0x230197e, 0x16259f83d9e5f6e3),
    code(0x2311740, 0xd528693822cfc13c),
    code(0x22fce10, 0xa6778a22653ac24d),
    code(0x2307c3c, 0x9c38_f5f7_3a2c_2090),
    code(0x23de1b0, 0x4390_6aae_1f36_ef32),
    code(0x2392275, 0x0fd7_1ad7_d2d7_05d9),
    code(0x2392487, 0x7332_b4d1_5cc7_2e00),
    code(0x7ef4ba, 0x39c5_59fa_ca42_9c2b),
    code(0x23374c0, 0x1a62_11f4_3695_c386),
    // GUI debug outline, position and size of CButtonStandard.
    code(0x22fc1f3, 0x8cd6_4094_736b_9bf7),
    code(0x22fc263, 0x56cc_6e86_718a_a80a),
    code(0x23de050, 0x6781_4f91_0261_716c),
    code(0x23b0720, 0x3a1d_abfc_3e4a_5466),
    code(0x23dde00, 0x6781_4f91_0261_716c),
    // Draw list, client conversion, scissor and native hit dispatch.
    code(0x2335f18, 0xd1de_5b93_5a73_8b70),
    code(0x2336cb3, 0x1751_8f9c_d4a0_a4a6),
    code(0x22f9651, 0x9d78_5d45_9755_c96b),
    code(0x23923d6, 0x3982_19c3_fec2_d689),
    code(0x239255e, 0x126d_09f6_3841_4a05),
];

const SHAPES: &[Code] = &[
    code(0x23925c0, 0xd2e2_3be4_7a0c_3738),
    code(0x23ca590, 0x6764_4635_f55e_969e),
    code(0x23cae10, 0x68a8_be43_5f6a_b8f5),
    code(0x237fc50, 0x68a8_be43_5f6a_b8f5),
    code(0x23c8b30, 0x142f_398a_1480_a319),
    code(0x23cad70, 0xd926_b5cb_a1aa_e7b2),
    code(0x23aeb80, 0xae63_1e36_1e10_2076),
    code(0x2348990, 0x144a_5777_1ea8_bc56),
    code(0x23defa0, 0xd926_b5cb_a1aa_e7b2),
    code(0x243bc70, 0xd430_dd6d_207d_0b57),
];

pub(super) fn check(base: usize) {
    match moments::check(base, PLACES.iter().chain(SHAPES)) {
        Ok(()) => READY.store(true, SeqCst),
        Err(why) => log::line(&format!("named guide pointer off: {why}")),
    }
}

pub(super) fn ready() -> bool {
    READY.load(SeqCst) && super::super::scene_hud::ready()
}

fn centre(pos: Point, size: Point, scale: [f32; 2], client: Point) -> Option<Point> {
    let mut at = [0; 2];
    for i in 0..2 {
        let start = pos[i] as f32 * scale[i];
        let end = pos[i].checked_add(size[i])? as f32 * scale[i];
        if !(start >= 0. && end > start && end <= client[i] as f32) {
            return None;
        }
        at[i] = ((start + end) * 0.5) as i32;
    }
    Some(at)
}

fn within([x, y]: Point, [l, t, r, b]: [i32; 4]) -> bool {
    (l..=r).contains(&x) && (t..=b).contains(&y)
}

fn front(
    draw: &[usize],
    button: usize,
    at: Point,
    mut hit: impl FnMut(usize) -> Option<usize>,
) -> Hit {
    for &sprite in draw.iter().rev() {
        match hit(sprite) {
            Some(0) => continue,
            Some(owner) if owner == button => return Hit::At(at),
            Some(_) => return Hit::Skip("button covered"),
            None => return Hit::Skip("unknown hit shape"),
        }
    }
    Hit::Skip("button clipped or not drawn")
}

// A list can create rows after the named tables were built. Look only
// below this container and only at buttons in the current render pass.
fn row_button(base: usize, window: usize, name: &str, draw: &[usize]) -> Option<usize> {
    let mut pending = vec![window.checked_add(0x30)?];
    let mut seen = std::collections::HashSet::new();
    let mut found = None;
    while let Some(w) = pending.pop() {
        if !seen.insert(w) || !gui_lookup::visible(w) {
            continue;
        }
        for child in moments::pointers(w + 0x1240, w + 0x124c) {
            let Some(class) = read::<usize>(child).and_then(|v| v.checked_sub(base)) else {
                continue;
            };
            if class == gui_lookup::WINDOW {
                pending.push(child);
            } else if class == BUTTON
                && gui_lookup::visible(child)
                && read::<usize>(child + 0xf8)
                    .is_some_and(|image| image != 0 && draw.contains(&image))
                && (flags::text(child + 0x30).as_deref() == Some(name)
                    || read::<usize>(child + 0x60)
                        .and_then(|d| flags::text(d.checked_add(0x28)?))
                        .as_deref()
                        == Some(name))
            {
                if found.is_some_and(|p| p != child) {
                    return None;
                }
                found = Some(child);
            }
        }
    }
    found
}

fn owner(base: usize, sprite: usize, at: Point, inverse: [f32; 2], modal: bool) -> Option<usize> {
    let widget = read::<usize>(sprite.checked_add(0x148)?)?;
    if widget == 0 || read::<u8>(widget.checked_add(0x75)?)? & 12 != 8 {
        return Some(0);
    }
    if modal && read::<u8>(sprite + 0x41)? != 0 {
        return Some(widget);
    }
    if read::<u8>(sprite + 0x155)? != 0 && !within(at, read(sprite + 0x158)?) {
        return Some(0);
    }
    let table = read::<usize>(sprite)?;
    let method = read::<usize>(table.checked_add(0x80)?)?;
    if !SHAPES.iter().any(|c| base + c.rva == method) {
        return None;
    }
    let mut logical: [f32; 2] = std::array::from_fn(|i| (at[i] as f32 * inverse[i]).trunc());
    // A scaled parent scales around the lower left of the drawn sprite.
    let zoom = read::<f32>(sprite + 0x90)?;
    if !zoom.is_finite() || zoom <= 0. {
        return None;
    }
    if (zoom - 1.).abs() > 0.00001 {
        type Position = unsafe extern "system" fn(usize, *mut [f32; 2]) -> usize;
        type Size = unsafe extern "system" fn(usize, *mut Point) -> usize;
        let pos = read::<usize>(table + 0x158)?;
        let size = read::<usize>(table + 0x160)?;
        if !crate::memory::in_image_code(base, pos) || !crate::memory::in_image_code(base, size) {
            return None;
        }
        let mut origin = [0.; 2];
        let mut extent = [0; 2];
        unsafe {
            std::mem::transmute::<usize, Position>(pos)(sprite, &mut origin);
            std::mem::transmute::<usize, Size>(size)(sprite, &mut extent);
        }
        origin[1] += extent[1] as f32;
        logical = std::array::from_fn(|i| origin[i] + (logical[i] - origin[i]) / zoom);
    }
    // Slot 16 is the read-only shape test used by the renderer. The three
    // scratch outputs are local, never the game's active mouse or hit list.
    type Test = unsafe extern "system" fn(
        usize,
        u64,
        *mut [u64; 8],
        *mut [u32; 3],
        *mut [u32; 3],
        u8,
    ) -> f32;
    let test = unsafe { std::mem::transmute::<usize, Test>(method) };
    let packed = logical[0].to_bits() as u64 | ((logical[1].to_bits() as u64) << 32);
    let value = unsafe { test(sprite, packed, &mut [0; 8], &mut [0; 3], &mut [0; 3], 0) };
    Some(if value == 0. { 0 } else { widget })
}

pub(super) fn locate(base: usize, arg: usize, target: &Named, client: Point) -> Hit {
    probe(base, arg, target, client).unwrap_or(Hit::Wait)
}

fn probe(base: usize, arg: usize, target: &Named, client: Point) -> Option<Hit> {
    let gui = gui_lookup::gui(base)?;
    let renderer = read::<usize>(gui + 0xb8)?;
    let screen = read::<usize>(arg)?;
    if renderer == 0
        || read::<usize>(screen.checked_add(0x508)?)? != renderer
        || read::<u8>(base + 0x36edf2e)? != 0
    {
        return None;
    }
    let (window, true) = gui_lookup::in_tree(base, gui, &target.window)? else {
        return None;
    };
    let draw = moments::pointers(renderer + 0x68, renderer + 0x74);
    let p = gui_lookup::find(base, window, &target.button)
        .filter(|item| item.class == BUTTON && gui_lookup::visible(item.p))
        .map(|item| item.p)
        .filter(|p| {
            read::<usize>(p + 0xf8).is_some_and(|image| image != 0 && draw.contains(&image))
        })
        .or_else(|| row_button(base, window, &target.button, &draw))?;
    if read::<u8>(p + 0x75)? & 0x1c != 8 {
        return None;
    }
    if read::<i32>(p + 0xb0)? == 3 || read::<u8>(p + 0x211)? != 0 {
        return Some(Hit::Skip("button disabled"));
    }
    let scale = read::<[f32; 2]>(renderer + 0x228)?;
    let inverse = read::<[f32; 2]>(renderer + 0x220)?;
    if !(0..2).all(|i| scale[i] > 0. && (scale[i] * inverse[i] - 1.).abs() < 0.001) {
        return Some(Hit::Skip("invalid interface scale"));
    }
    // Same methods as the native debug outline, after ancestor placement
    // and scrolling. The layout position alone does not include either.
    type Pair = unsafe extern "system" fn(usize, *mut Point) -> usize;
    let pair = |rva: usize| {
        let get = unsafe { std::mem::transmute::<usize, Pair>(base + rva) };
        let mut out = [0; 2];
        unsafe { get(p, &mut out) };
        out
    };
    let Some(at) = centre(pair(0x23de050), pair(0x23b0720), scale, client) else {
        return Some(Hit::Skip("button outside client"));
    };
    let modal = read::<u8>(gui + 0x11)? == 0;
    Some(front(&draw, p, at, |s| owner(base, s, at, inverse, modal)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn list_rows_must_be_visible_drawn_and_unambiguous_on_each_frame() {
        let base = 0x140000000usize;
        let mut root = vec![0usize; 0x1300 / 8];
        let mut row = vec![0usize; 0x1300 / 8];
        let button = |image| {
            let mut b = vec![0usize; 0x220 / 8];
            b[0] = base + BUTTON;
            b[0x30 / 8] = usize::from_le_bytes(*b"raise\0\0\0");
            b[0x40 / 8] = 5;
            b[0x48 / 8] = 15;
            b[0x70 / 8] = 8 << 40;
            b[0xf8 / 8] = image;
            b
        };
        let a = button(100);
        let b = button(200);
        let children = [a.as_ptr() as usize, b.as_ptr() as usize];
        row[0] = base + gui_lookup::WINDOW;
        row[0x70 / 8] = 8 << 40;
        row[0x1240 / 8] = children.as_ptr() as usize;
        row[0x1248 / 8] = 2 << 32;
        let rows = [row.as_ptr() as usize];
        root[(0x30 + 0x70) / 8] = 8 << 40;
        root[(0x30 + 0x1240) / 8] = rows.as_ptr() as usize;
        root[(0x30 + 0x1248) / 8] = 1 << 32;
        let lookup = |draw: &[usize]| row_button(base, root.as_ptr() as usize, "raise", draw);
        assert_eq!(lookup(&[100]), Some(children[0]));
        assert_eq!(lookup(&[200]), Some(children[1]));
        assert_eq!(lookup(&[100, 200]), None);
        assert_eq!(lookup(&[]), None);
        row[0x70 / 8] = 0;
        assert_eq!(lookup(&[200]), None);
    }

    #[test]
    fn client_pixels_follow_drawn_position_scale_scroll_and_edges() {
        for (client, scale, expected) in [
            ([1280, 720], 0.8, [200, 104]),
            ([1920, 1080], 1., [250, 130]),
            ([2560, 1440], 1.5, [375, 195]),
        ] {
            let panel = [180, 90];
            let row = [20, 200];
            let scroll = 180;
            let position = [panel[0] + row[0], panel[1] + row[1] - scroll];
            assert_eq!(
                centre(position, [100, 40], [scale; 2], client),
                Some(expected)
            );
            assert_eq!(centre([-1, 90], [100, 40], [scale; 2], client), None);
            assert_eq!(centre([100, 0], [4000, 40], [scale; 2], client), None);
        }
        assert_eq!(
            centre([0, 0], [32, 20], [1.25, 1.5], [40, 30]),
            Some([20, 15])
        );
    }
    #[test]
    fn hit_dispatch_maps_client_pixels_to_the_shape_and_respects_the_scissor() {
        // Stand in for a sprite whose hit shape includes only one logical point.
        unsafe extern "system" fn shape(
            _: usize,
            packed: u64,
            _: *mut [u64; 8],
            _: *mut [u32; 3],
            _: *mut [u32; 3],
            _: u8,
        ) -> f32 {
            let x = f32::from_bits(packed as u32);
            let y = f32::from_bits((packed >> 32) as u32);
            if [x, y] == [100., 60.] { 1. } else { 0. }
        }
        let mut table = [0usize; 17];
        table[16] = shape as *const () as usize;
        let base = table[16] - SHAPES[0].rva;
        let mut button = [0u8; 0x80];
        button[0x75] = 8;
        let p = button.as_ptr() as usize;
        let mut image = [0usize; 0x170 / 8];
        image[0] = table.as_ptr() as usize;
        image[0x90 / 8] = 1f32.to_bits() as usize;
        image[0x148 / 8] = p;
        image[0x150 / 8] = 1 << 40;
        image[0x158 / 8] = 140 + (80 << 32);
        image[0x160 / 8] = 160 + (100 << 32);
        let sprite = image.as_ptr() as usize;
        let probe = |at| owner(base, sprite, at, [1. / 1.5; 2], false);
        assert_eq!(probe([150, 90]), Some(p));
        assert_eq!(probe([153, 90]), Some(0));
        image[0x160 / 8] = 149 + (100 << 32);
        assert_eq!(probe([150, 90]), Some(0));
        image[0x150 / 8] = 0;
        assert_eq!(probe([150, 90]), Some(p));
        button[0x75] = 12;
        assert_eq!(probe([150, 90]), Some(0));
        std::hint::black_box((image, button, table));
    }

    #[test]
    fn draw_order_clip_and_missing_shape_decide_who_can_receive_the_click() {
        let at = [50, 80];
        let probe = |order: &[usize], clip| {
            front(order, 7, at, |s| match s {
                1 => Some(7),
                2 => Some(if within(at, clip) { 8 } else { 0 }),
                _ => None,
            })
        };
        let full = [0, 0, 100, 100];
        assert_eq!(probe(&[2, 1], full), Hit::At(at));
        assert_eq!(probe(&[1, 2], full), Hit::Skip("button covered"));
        assert_eq!(probe(&[1, 2], [0, 0, 100, 79]), Hit::At(at));
        assert_eq!(probe(&[1, 3], full), Hit::Skip("unknown hit shape"));
        assert_eq!(probe(&[], full), Hit::Skip("button clipped or not drawn"));
    }
}
