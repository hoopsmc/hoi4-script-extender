//! State-local rendering data. Time is the game's saved hour, including on the
//! first paused paint. No callbacks into the game and no process-side route timer.
use super::{LIGHTS, STILL, colour};
use crate::build_table::{Build, Code, code};
use crate::flags::{self, Flag};
use crate::memory::read;

const DATE: usize = 0x41c;
const EPOCH: i32 = 43_800_000;
const YEAR: i32 = 365 * 24;
// The flag writer and the script trigger that compares its date to the current
// hour. A different layout disables only the time-dependent effects.
pub const CLOCK_LAYOUT: [Code; 5] = [
    code(0x701550, 0x0b42_9272_c0bb_1cad),
    code(0x1761a90, 0x8393_d20e_6c73_08db),
    code(0x12582a0, 0x86a4_b6ef_623f_93a1),
    code(0x701821, 0x3e73_47ff_67ba_4184), // saved timestamp
    code(0x1761d4b, 0xbea4_130b_ff70_1c76), // current game hour
];

pub(super) fn clock(base: usize, build: &Build) -> Option<i32> {
    let game = read::<usize>(base.checked_add(build.game_state)?).filter(|&p| p != 0)?;
    valid_hour(read(game.checked_add(DATE)?)?)
}

fn valid_hour(raw: i32) -> Option<i32> {
    let hour = raw.checked_sub(EPOCH)?;
    (0..10_000 * YEAR).contains(&hour).then_some(hour)
}

pub(super) fn timestamp(store: flags::Store, token: i32) -> Option<i32> {
    let mut stamp = None;
    for row in store.entries() {
        if row.token == token {
            if stamp.is_some() {
                return None;
            }
            stamp = Some(valid_hour(row.stamp)?);
        }
    }
    stamp
}

fn step(value: i16) -> u32 {
    if (2..=100).contains(&value) { (value.clamp(20, 90) as u32 - 15) / 10 } else { 7 }
}

fn number(text: &str, low: u32, high: u32) -> Option<u32> {
    if text.len() > 3 || !text.bytes().all(|c| c.is_ascii_digit()) || (text.len() > 1 && text.starts_with('0')) {
        return None;
    }
    text.parse().ok().filter(|n| (low..=high).contains(n))
}

fn spread(flag: &Flag, age: i32) -> Option<(u8, u32)> {
    let mut parts = flag.name.strip_prefix("hse_ground_spread_")?.splitn(4, '_');
    let hue = parts.next()?;
    let hours = number(parts.next()?, 2, 720)?;
    let index = number(parts.next()?, 0, 31)?;
    let route = parts.next()?;
    if age < 0 || !super::valid_route(route) {
        return None;
    }
    let colour = LIGHTS.iter().position(|&(key, _)| key == hue)?;
    // The source is lit immediately. A new state starts at zero while its
    // predecessor stays lit. Unreached states keep their previous appearance.
    let elapsed = (age as u32 + hours).saturating_sub(index * hours).min(hours);
    let progress = (255 * elapsed + hours / 2) / hours;
    if progress == 0 {
        return None;
    }
    let paint = ((STILL + step(flag.value)) << 24) | ((210 + colour as u32) << 16) | (progress << 8);
    Some(([6, 3, 4, 5, 2, 1][colour], paint))
}

fn snowline(flag: &Flag, hour: i32) -> Option<(u32, u32)> {
    let bounds = flag.name.strip_prefix("hse_ground_snowline")?;
    let (winter, summer) = if bounds.is_empty() {
        (125, 210)
    } else {
        let (lo, hi) = bounds.strip_prefix('_')?.split_once('_')?;
        (number(lo, 1, 255)?, number(hi, 1, 255)?)
    };
    // January 15 and half a year later. One unit is 0.1 world height.
    // Reversing the bounds gives a southern winter. Equal bounds pin a line.
    let phase = (hour.rem_euclid(YEAR) - 14 * 24) as f32 * std::f32::consts::TAU / YEAR as f32;
    let level = winter as f32 + (summer as f32 - winter as f32) * (0.5 - 0.5 * phase.cos());
    Some((level.round() as u32, step(flag.value)))
}

fn weather(flag: &Flag, height: bool) -> Option<(u32, u32, u32)> {
    let key = flag.name.strip_prefix("hse_weather_")?;
    let (kind, floor) = match key.split_once('_') {
        None => (key, 0),
        Some((kind, "125")) if height => (kind, 1),
        Some((kind, "155")) if height => (kind, 2),
        Some((kind, "185")) if height => (kind, 3),
        _ => return None,
    };
    let mode = match kind {
        "snowstorm" => 4,
        "ash" => 3,
        "cloud" => 2,
        "fog" => 1,
        _ => return None,
    };
    Some((mode, floor, step(flag.value)))
}

// Convert a percentage of the land above sea level to tenths of a map unit.
// The end points deliberately include every shore and exclude every summit.
fn monthly_line(now: i32, start: i32, target: i16, previous: Option<i16>) -> Option<u32> {
    if start > now || !(0..=100).contains(&target) {
        return None;
    }
    let old = previous.filter(|n| (0..=100).contains(n)).unwrap_or_else(|| {
        const MONTHS: [i32; 12] = [31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365];
        const WINTER: [i16; 12] = [45, 45, 55, 65, 75, 85, 92, 92, 85, 75, 65, 55];
        let day = start.rem_euclid(YEAR) / 24;
        let month = MONTHS.partition_point(|&last| last <= day);
        WINTER[(month + 11) % 12]
    });
    let t = ((now - start) as f32 / (20.0 * 24.0)).min(1.0);
    let percent = old as f32 + (target - old) as f32 * (t * t * (3.0 - 2.0 * t));
    if percent >= 100.0 { return None; }
    if percent <= 0.0 { return Some(1); }
    Some((95.0 + 1.6 * percent).round() as u32)
}

pub(super) fn global_line(base: usize, build: &Build, hour: Option<i32>) -> Option<u32> {
    let now = hour?;
    let store = flags::global_store(base, build);
    let all = flags::ours(base, build, store);
    let line = all.iter().find(|f| &*f.name == "hse_snow_line")?;
    let previous = all.iter().find(|f| &*f.name == "hse_snow_line_from").map(|f| f.value);
    monthly_line(now, timestamp(flags::Store::new(build, store), line.token)?, line.value, previous)
}

// Keep snow, local weather and a regular light independent in a single
// province cell. R 16..80 carries 13 light choices and 5 weather choices.
// G carries the line. B carries a two-bit height floor and two strengths.
// The reserved alpha range carries the remaining strength. Never collide
// with the wet markers, frost, dark, burned, or any of the route codes.
fn climate(flags: &[Flag], base: Option<u32>, hour: i32, height: bool, global: Option<u32>) -> Option<u32> {
    let snow = if height {
        flags.iter().filter_map(|f| snowline(f, hour)).max().or_else(|| global.map(|line| (line, 7)))
    } else { None };
    let air = flags.iter().filter_map(|f| weather(f, height)).max();
    if snow.is_none() && air.is_none() {
        return base;
    }
    let (line, snow_step) = snow.unwrap_or_default();
    let (mode, floor, air_step) = air.unwrap_or_default();
    let (light, level) = match base {
        Some(paint) => match (paint >> 16) & 255 {
            code @ 192..=203 => (code - 191, (paint >> 24) - STILL),
            // A tint or a travelling light owns the cell until it clears.
            _ => return base,
        },
        None => (0, 0),
    };
    Some(((STILL + air_step) << 24) | ((16 + 5 * light + mode) << 16)
        | (line << 8) | (floor << 6) | (snow_step << 3) | level)
}

pub(super) fn snow_only(paint: u32) -> bool {
    // The ordinary stripe fallback for green also has 16 in the red byte.
    // A snow line without weather or light always carries the base alpha.
    paint >> 16 == ((STILL << 8) | 16)
}

pub(super) fn paint(flags: &[Flag], store: flags::Store, solid: bool, hour: Option<i32>, height: bool, global: Option<u32>) -> Option<u32> {
    let base = colour(flags, solid);
    if !solid || (flags.is_empty() && global.is_none()) {
        return base;
    }
    if let Some(now) = hour {
        let front = flags.iter()
            .filter(|f| f.name.starts_with("hse_ground_spread_"))
            .filter_map(|f| {
                let (rank, rgb) = spread(f, now.checked_sub(timestamp(store, f.token)?)?)?;
                Some((rank, &*f.name, rgb))
            })
            .max();
        if let Some((_, _, rgb)) = front {
            return Some(rgb);
        }
        if let Some(paint) = base {
            let code = (paint >> 16) & 255;
            if (192..=203).contains(&code) {
                let tint = super::front::tint(flags);
                if tint != 0 {
                    return Some((paint & 0xff00_0000) | ((210 + (code - 192) % 6) << 16)
                        | 0xff00 | (4 * tint + 1 + (code - 192) / 6));
                }
            }
        }
        return climate(flags, base, now, height, global);
    }
    base
}

#[cfg(test)]
mod tests {
    use super::*;
    fn flag(key: &str, value: i16) -> Flag {
        Flag { token: 41, name: key.into(), value }
    }

    fn paint(flags: &[Flag], store: usize, solid: bool, hour: Option<i32>, height: bool) -> Option<u32> {
        super::paint(flags, flags::Store::wide(store), solid, hour, height, None)
    }

    #[test]
    fn monthly_global_line_uses_saved_transition_and_restores_the_original() {
        let march = 59 * 24;
        assert_eq!(monthly_line(march, march, 55, None), Some(167));
        assert_eq!(monthly_line(march + 240, march, 55, None), Some(175));
        assert_eq!(monthly_line(march + 480, march, 55, None), Some(183));
        assert_eq!(monthly_line(0, 0, 45, None), Some(183));
        assert_eq!(monthly_line(240, 0, 0, Some(100)), Some(175));
        assert_eq!(monthly_line(480, 0, 0, Some(100)), Some(1));
        assert_eq!(monthly_line(480, 0, 100, Some(0)), None);
        assert_eq!(monthly_line(0, 10, 50, None), None);
        assert_eq!(monthly_line(5, 0, 101, None), None);
        let map = |line| super::paint(&[], flags::Store::wide(0), true, Some(march), true, line);
        assert_eq!(map(Some(175)), Some(0xf610_af38));
        assert!(snow_only(map(Some(175)).unwrap()));
        assert!(!snow_only(super::super::GLOW_GREEN));
        assert!(!snow_only(0xf614_af38));
        assert_eq!(map(None), None);
    }

    #[test]
    fn a_year_moves_the_line_both_ways_and_repeats_on_load() {
        let winter = 14 * 24;
        let snow = flag("hse_ground_snowline", 70);
        let line = |t| snowline(&snow, t).unwrap().0;
        assert_eq!(line(winter), 125);
        assert_eq!(line(winter + YEAR / 2), 210);
        assert_eq!(line(winter + YEAR), 125);
        assert_eq!(line(winter + YEAR / 4), line(winter + 3 * YEAR / 4));
        assert!((winter..winter + YEAR).all(|t| line(t).abs_diff(line(t + 24)) <= 1));
        assert_eq!(snowline(&flag("hse_ground_snowline_210_125", 40), winter), Some((210, 2)));
        for invalid in ["_0_125", "_125_256", "_-2_50", "_1_2_3", "_3", "s"] {
            assert_eq!(snowline(&flag(&format!("hse_ground_snowline{invalid}"), 80), winter), None);
        }
    }

    #[test]
    fn weather_shares_the_mask_with_snow_and_a_pulse_then_clears() {
        let at = |f: &[Flag], height| paint(f, 0, true, Some(14 * 24), height);
        for (i, kind) in ["fog", "cloud", "ash", "snowstorm"].iter().enumerate() {
            let f = [flag("hse_ground_pulse_green", 50), flag("hse_ground_snowline", 70),
                     flag(&format!("hse_weather_{kind}_155"), 80)];
            let [b, g, r, a] = at(&f, true).unwrap().to_le_bytes();
            assert_eq!([a, r, g, b], [252, 16 + 5 * 10 + i as u8 + 1, 125, 128 + 5 * 8 + 3]);
            assert_eq!(at(&f, false), colour(&f[..1], true));
            assert_eq!(at(&f[..1], true), colour(&f[..1], true));
            assert_eq!(at(&f[2..], false), None);
            assert_eq!(paint(&f[1..], 0, false, Some(0), true), None);
            assert_eq!(paint(&f[1..], 0, true, None, true), None);
        }
        assert_eq!(at(&[], true), None);
        assert_eq!(at(&[flag("hse_weather_fog_135", 50)], true), None);
        let fog = flag("hse_weather_fog", 50);
        let ash = flag("hse_weather_ash", 30);
        assert_eq!(at(&[fog, ash.clone()], true), at(&[ash], true));
    }

    #[test]
    fn spread_replays_the_same_hour_from_saved_records() {
        let mut row = [0u8; 48];
        row[8..12].copy_from_slice(&41i32.to_le_bytes());
        let start = 1936 * YEAR + 20;
        row[24..28].copy_from_slice(&(start + EPOCH).to_le_bytes());
        let head = [0u64, row.as_ptr() as u64, 1 << 32];
        let store = head.as_ptr() as usize;
        let key = "hse_ground_spread_green_48_1_dawn";
        let flags = [flag(key, 80), flag("hse_ground_frost", 40)];
        let before = colour(&flags[1..], true);
        let at = |age| paint(&flags, store, true, Some(start + age), true);
        assert_eq!(at(-1), before);
        assert_eq!(at(0), before);
        assert_eq!(at(24), Some(0xfcd5_8000));
        assert_eq!(at(48), Some(0xfcd5_ff00));
        assert_eq!(at(720), at(48));
        assert_eq!(at(24), Some(0xfcd5_8000), "load an earlier save");
        assert_eq!(paint(&flags, store, true, None, true), before);
        assert_eq!(paint(&flags[..1], 0, true, Some(start), true), None);
        assert_eq!(paint(&flags[..1], store, false, Some(start + 48), false), None);
        let source = flag("hse_ground_spread_green_48_0_dawn", 80);
        let last = flag("hse_ground_spread_green_48_2_dawn", 80);
        assert_eq!(spread(&source, 0).unwrap().1, at(48).unwrap());
        assert_eq!(spread(&last, 48), None);
        assert_eq!(spread(&last, 72).unwrap().1, at(24).unwrap());
        for bad in ["red_0_1_bad", "red_2_32_bad", "red_721_2_bad", "red_12_1_", "pink_12_1_bad"] {
            assert_eq!(spread(&flag(&format!("hse_ground_spread_{bad}"), 80), 40), None);
        }
    }
}
