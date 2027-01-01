//! One-shot sound effects at a point in the world. The game resolves the
//! effect name, applies its 3D falloff and owns the resulting voice.
use super::{Host, View};
use crate::build_table::{Code, code};
use crate::memory::{self, read};
use crate::{flags, hour, log};
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

pub(crate) const TRIGGER: &str = "hse_feature_positioned_sound";
const PREFIX: &str = "hse_sound_at_";
const RESOLVE: Code = code(0x2473a50, 0x7d1e_d784_7987_782a);
const PLAY: Code = code(0x24787e0, 0x0682_2e49_cfb5_a358);
static ACTIVE: AtomicBool = AtomicBool::new(false);

fn compatible(base: usize) -> bool {
    base != 0
        && [
            RESOLVE,
            PLAY,
            code(0x260660, 0x4fa4_1c94_2e09_8d5f), // listener XYZ
            code(0x260688, 0x7455_280d_cec3_67c6),
            code(0x7fae89, 0xe61f_cbff_9e87_a63b), // sound bank and mixer
            code(0x2473aa8, 0x8c32_f0c2_500e_254c),
            code(0x24787f6, 0x252a_16e1_183a_2a7e),
            code(0x2478a11, 0x1676_e8fb_10a5_60e4), // instance and handle
            code(0x2473f40, 0xb4b9_d7f9_399a_125d),
            code(0x2473f93, 0xf007_aae8_b3a8_e492), // copies XYZ
            code(0x2478a70, 0xd986_4d7f_3062_833c),
        ]
        .iter()
        .all(|c| memory::in_image_code(base, base + c.rva) && hour::stands(base, c))
}

pub(crate) fn select(base: usize) -> bool {
    let ok = compatible(base);
    ACTIVE.store(ok, SeqCst);
    ok
}

pub(super) fn active() -> bool {
    ACTIVE.load(SeqCst)
}

pub(super) fn owns(key: &str) -> bool {
    key.starts_with(PREFIX) || matches!(key, "hse_sound_x" | "hse_sound_y" | "hse_sound_z")
}

#[derive(Debug)]
struct Request {
    effect: CString,
    xyz: [f32; 3],
}

impl Request {
    fn parse(list: &[flags::Flag], width: u32, height: u32, listener: f32) -> Option<Self> {
        let mut effects = list.iter().filter_map(|f| f.name.strip_prefix(PREFIX));
        let name = effects.next()?;
        if effects.next().is_some()
            || !(1..=96).contains(&name.len())
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || width == 0
            || !listener.is_finite()
        {
            return None;
        }
        let x = super::value(list, "hse_sound_x").filter(|&x| (x as u32) < width)? as f32;
        let z = super::value(list, "hse_sound_z").filter(|&z| (z as u32) < height)? as f32;
        let y = super::value(list, "hse_sound_y").unwrap_or(10);
        if !(0..=255).contains(&y) {
            return None;
        }
        // Choose the closest copy of a sound across the left/right seam.
        let width = width as f32;
        let x = x + ((listener - x) / width).round() * width;
        Some(Self {
            effect: CString::new(name).ok()?,
            xyz: [x, y as f32, z],
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Audio {
    bank: usize,
    mixer: usize,
}

fn pointer(p: usize, offset: usize) -> Option<usize> {
    read::<usize>(p.checked_add(offset)?).filter(|v| *v != 0)
}

impl Audio {
    fn current(screen: usize) -> Option<Self> {
        let audio = pointer(screen, 0x548)?;
        let bank = pointer(pointer(audio, 0x358)?, 0)?;
        let mixer = pointer(audio, 0x90)?;
        pointer(mixer, 0)?;
        pointer(bank, 0x850)?;
        let mask = read::<i32>(bank.checked_add(0x85c)?)?;
        if !(1..=16_777_215).contains(&mask) || !(mask as u32 + 1).is_power_of_two() {
            return None;
        }
        let free = read::<i32>(mixer.checked_add(0x2c)?)?;
        if !(0..=65535).contains(&free) {
            return None;
        }
        if free > 0 {
            pointer(mixer, 8)?;
            pointer(mixer, 0x20)?;
        }
        Some(Self { bank, mixer })
    }
}

type Resolve = unsafe extern "system" fn(usize, *const u8, u8) -> usize;
type Play = unsafe extern "system" fn(usize, *mut u32, usize, *const f32) -> *mut u32;

fn play(host: &Host, view: View, request: &Request) -> Option<u32> {
    let audio = Audio::current(view.screen)?;
    let resolve = unsafe { std::mem::transmute::<usize, Resolve>(host.base + RESOLVE.rva) };
    let effect = unsafe { resolve(audio.bank, request.effect.as_ptr().cast(), 0) };
    if effect == 0 || host.view() != Some(view) || Audio::current(view.screen) != Some(audio) {
        return None;
    }
    let play = unsafe { std::mem::transmute::<usize, Play>(host.base + PLAY.rva) };
    let mut handle = 0u32;
    let out = unsafe { play(audio.mixer, &mut handle, effect, request.xyz.as_ptr()) };
    (out == &raw mut handle && handle >> 16 != 0).then_some(handle)
}

pub(super) fn dispatch(host: &Host, view: View, store: usize, list: &[flags::Flag]) {
    if !active()
        || !list.iter().any(|f| f.name.starts_with(PREFIX))
        || !host.attached()
        || host.view() != Some(view)
        || !compatible(host.base)
    {
        return;
    }
    let request = read::<f32>(view.camera + 0x72c)
        .and_then(|x| Request::parse(list, view.width, view.height, x));
    // Consume first. A missing effect or a closed mixer must never retry every frame.
    for f in list.iter().filter(|f| owns(&f.name)) {
        unsafe { flags::clear(host.base, &host.build, store, f.token) };
    }
    let Some(req) = request else {
        log::line("positioned sound: invalid name, map coordinates or multiple effects");
        return;
    };
    if host.view() != Some(view) {
        return;
    }
    if let Some(handle) = play(host, view, &req) {
        log::line(&format!(
            "positioned sound: queued {:?} at {:?}, handle {handle}",
            req.effect, req.xyz
        ));
    } else {
        log::line("positioned sound: effect or mixer unavailable");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_named_sound_uses_world_coordinates_and_the_nearest_wrapped_copy() {
        let f = |name: &str, value| flags::Flag {
            name: name.into(),
            token: 0,
            value,
        };
        let mut flags = vec![
            f("hse_sound_x", 4),
            f("hse_sound_z", 320),
            f("hse_sound_at_bells_big_ben_normal", 1),
        ];
        let parse = |values: &[flags::Flag]| Request::parse(values, 1024, 512, 1021.);
        let request = parse(&flags).unwrap();
        assert_eq!(
            request.effect.to_bytes_with_nul(),
            b"bells_big_ben_normal\0"
        );
        assert_eq!(request.xyz, [1028., 10., 320.]);
        flags.push(f("hse_sound_y", 43));
        assert_eq!(
            Request::parse(&flags, 1024, 512, 33.).unwrap().xyz,
            [4., 43., 320.]
        );
        flags.push(f("hse_sound_at_double", 1));
        assert!(parse(&flags).is_none());
        flags.pop();
        flags[2] = f("hse_sound_at_bad/path", 1);
        assert!(parse(&flags).is_none());
        flags[2] = f("hse_sound_at_storm", 1);
        flags[1].value = 512;
        assert!(parse(&flags).is_none());
    }
}
