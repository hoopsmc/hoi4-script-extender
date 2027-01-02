//! The list of faults on the screen, with `-debug` only: a small line at the lower left and, after
//! Ctrl+Shift+E, the rows. The function keys are the game's (F11 takes a screenshot, whatever is
//! held with it). No shortcut of the game holds Ctrl and Shift with E or L, and both type nothing,
//! so a text box keeps them away from no one.

use super::{Canvas, Colour, titles};
use crate::faults::{self, Fault, Kind};
use crate::memory::read;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::time::Instant;
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_NEXT, VK_PRIOR, VK_SHIFT};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONDBLCLK,
    WM_RBUTTONDOWN, WM_RBUTTONUP,
};

const ROWS: usize = 15;
const ID: usize = 0x4853_4546;

static OPEN: AtomicBool = AtomicBool::new(false);
static PAGE: AtomicUsize = AtomicUsize::new(0);
static WINDOW: AtomicUsize = AtomicUsize::new(0);
/// The drawn box in the window's own pixels: four numbers of 16 bits. Zero when nothing is drawn.
static BOX: AtomicU64 = AtomicU64::new(0);
/// When the box was drawn, on the clock of [`now`].
static DRAWN: AtomicU64 = AtomicU64::new(0);
/// The buttons whose press the list took: 1 left, 2 right.
static PRESSED: AtomicUsize = AtomicUsize::new(0);

fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// The box, while it is on the screen. A frame that does not draw the list may never say so.
fn standing(bits: u64, drawn: u64, now: u64) -> u64 {
    if now.saturating_sub(drawn) <= 200 { bits } else { 0 }
}

/// Before each frame of the game's interface.
pub(super) fn clear() {
    BOX.store(0, SeqCst);
}

/// Whether the list takes this button message, and whether it opens or closes the list. A release
/// is taken only when its press was: the game must see the end of a drag it saw begin.
fn click(pressed: &AtomicUsize, msg: u32, hit: bool) -> (bool, bool) {
    let button = if matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK) { 1 } else { 2 };
    if matches!(msg, WM_LBUTTONUP | WM_RBUTTONUP) {
        let ours = pressed.fetch_and(!button, SeqCst) & button != 0;
        return (ours, ours && hit && msg == WM_LBUTTONUP);
    }
    if hit {
        pressed.fetch_or(button, SeqCst);
    } else {
        pressed.fetch_and(!button, SeqCst);
    }
    (hit, false)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Toggle,
    Copy,
}

/// Ctrl+Shift+E and Ctrl+Shift+L. Not with Alt: AltGr is Ctrl and Alt.
fn shortcut(key: usize, ctrl: bool, shift: bool, alt: bool) -> Option<Key> {
    match u8::try_from(key) {
        Ok(b'E') if ctrl && shift && !alt => Some(Key::Toggle),
        Ok(b'L') if ctrl && shift && !alt => Some(Key::Copy),
        _ => None,
    }
}
/// What the rows on this page say, for the clipboard.
static SHOWN: Mutex<String> = Mutex::new(String::new());

fn pages(rows: usize) -> usize {
    rows.div_ceil(ROWS).max(1)
}

/// The words of the small line.
fn summary(all: &[Fault]) -> Option<String> {
    let faults = all.iter().filter(|fault| fault.kind != Kind::Note).count();
    match (faults, all.len()) {
        (_, 0) => None,
        (0, _) => Some("No errors, Ctrl+Shift+E".into()),
        (1, _) => Some("1 error, Ctrl+Shift+E".into()),
        (many, _) => Some(format!("{many} errors, Ctrl+Shift+E")),
    }
}

/// Keeps the end of a row readable: cuts in the middle of what does not fit.
fn fit(text: &str, most: usize) -> String {
    let length = text.chars().count();
    if length <= most || most < 8 {
        return text.to_owned();
    }
    let front = most * 2 / 3;
    let back = most - front - 3;
    let tail = text.chars().skip(length - back);
    text.chars().take(front).chain("...".chars()).chain(tail).collect()
}

/// Called after the game drew its own interface, on the game's thread.
pub(super) fn show(arg: usize) {
    if !faults::debug() || !crate::hour::is_single_player() {
        return;
    }
    faults::tick();
    let all = faults::all();
    let Some(summary) = summary(&all) else { return };
    let Some(canvas) = read::<usize>(arg).and_then(Canvas::get) else { return };
    let Some(window) = attach() else { return };
    draw(&canvas, window, &all, &summary);
}

fn draw(c: &Canvas, window: HWND, all: &[Fault], summary: &str) {
    let px = (c.h / 68).clamp(13, 28);
    let step = px * 3 / 2;
    let pad = px / 2;
    let open = OPEN.load(SeqCst);
    let last = pages(all.len()) - 1;
    let page = PAGE.load(SeqCst).min(last);
    PAGE.store(page, SeqCst);
    let width = if open { (c.w * 3 / 5).min(px * 62) } else { 0 };
    let rows = if open { all.iter().skip(page * ROWS).take(ROWS).collect::<Vec<_>>() } else { Vec::new() };
    let head = if open {
        format!("{summary}    page {} of {}, PageUp and PageDown    Ctrl+Shift+L copies this page", page + 1, last + 1)
    } else {
        summary.to_owned()
    };
    let Some(head) = titles::line(&head, px) else { return };
    let width = width.max(head.width() + 2 * pad);
    let height = step * (rows.len() as i32 + 1) + pad;
    let (left, bottom) = (pad, c.h - pad);
    let top = bottom - height;
    const BACK: Colour = [0.07, 0.072, 0.066, 1.];
    const EDGE: Colour = [0.63, 0.51, 0.30, 1.];
    const WRONG: Colour = [1.0, 0.56, 0.46, 1.];
    const NEWS: Colour = [0.62, 0.86, 0.60, 1.];
    const PLAIN: Colour = [0.95, 0.93, 0.86, 1.];
    c.fill(left, top, left + width, bottom, EDGE);
    c.fill(left + 1, top + 1, left + width - 1, bottom - 1, BACK);
    let put = |text: &titles::Text, y: i32, ink: Colour| {
        text.draw_in(left + pad + text.width() / 2, y, BACK, ink, |lines, colour| c.strokes(lines, 1., colour));
    };
    // The head stands at the bottom, where the small line was. The rows stand above it, newest on top.
    let wrong = all.iter().any(|fault| fault.kind != Kind::Note);
    put(&head, bottom - step / 2 - pad / 2, if wrong { WRONG } else { NEWS });
    let most = ((width - 2 * pad) * 2 / px).max(8) as usize;
    let mut copy = String::new();
    for (n, fault) in rows.iter().enumerate() {
        let text = fault.text();
        copy += &text;
        copy += "\r\n";
        // Narrow letters leave room, wide ones need the cut again.
        let mut chars = most;
        let mut row = titles::line(&fit(&text, chars), px);
        while chars > 16 && row.as_ref().is_some_and(|row| row.width() > width - 2 * pad) {
            chars = chars * 9 / 10;
            row = titles::line(&fit(&text, chars), px);
        }
        if let Some(row) = row {
            let ink = if fault.kind == Kind::Note { NEWS } else { PLAIN };
            put(&row, top + pad / 2 + step * n as i32 + step / 2, ink);
        }
    }
    if let Ok(mut shown) = SHOWN.lock() {
        *shown = copy;
    }
    let mut bounds: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetClientRect(window, &mut bounds) } != 0 {
        let (x, y) = (|v: i32| v * bounds.right / c.w, |v: i32| v * bounds.bottom / c.h);
        DRAWN.store(now(), SeqCst);
        BOX.store(pack([x(left), y(top), x(left + width), y(bottom)]), SeqCst);
    }
}

fn pack(sides: [i32; 4]) -> u64 {
    sides.iter().enumerate().fold(0, |bits, (n, &v)| bits | (v.clamp(0, 65535) as u64) << (16 * n))
}

fn inside(bits: u64, x: i32, y: i32) -> bool {
    let [left, top, right, bottom] = std::array::from_fn(|n| (bits >> (16 * n) & 65535) as i32);
    x >= left && x < right && y >= top && y < bottom
}

/// The keys and clicks of the list, taken before the game sees them.
fn attach() -> Option<HWND> {
    let known = WINDOW.load(SeqCst) as HWND;
    if !known.is_null() {
        return Some(known);
    }
    let window = super::scene_input::focused_window()?;
    if unsafe { SetWindowSubclass(window, Some(filter), ID, 0) } == 0 {
        return None;
    }
    WINDOW.store(window as usize, SeqCst);
    Some(window)
}

unsafe extern "system" fn filter(window: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    let drawn = standing(BOX.load(SeqCst), DRAWN.load(SeqCst), now());
    let open = OPEN.load(SeqCst);
    let held = |key: u16| unsafe { GetKeyState(key as i32) } < 0;
    match msg {
        WM_KEYDOWN
            if drawn != 0
                && let Some(key) = shortcut(w, held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU)) =>
        {
            if key == Key::Copy {
                if let Ok(shown) = SHOWN.lock() {
                    copy(window, &shown);
                }
            } else {
                OPEN.store(!open, SeqCst);
                PAGE.store(0, SeqCst);
            }
            return 0;
        }
        WM_KEYDOWN if drawn != 0 && open && (w == VK_PRIOR as usize || w == VK_NEXT as usize) => {
            let page = PAGE.load(SeqCst);
            let next = if w == VK_NEXT as usize { page + 1 } else { page.saturating_sub(1) };
            // The next frame holds it inside the pages there are.
            PAGE.store(next, SeqCst);
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_RBUTTONDBLCLK => {
            let hit = inside(drawn, l as i16 as i32, (l >> 16) as i16 as i32);
            let (ours, toggle) = click(&PRESSED, msg, hit);
            // A click on the small line opens and closes the list, too.
            if toggle {
                OPEN.store(!open, SeqCst);
            }
            if ours {
                return 0;
            }
        }
        _ => {}
    }
    unsafe { DefSubclassProc(window, msg, w, l) }
}

fn copy(window: HWND, text: &str) {
    const UNICODE: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(window) == 0 {
            return;
        }
        let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
        let place = if memory.is_null() { std::ptr::null_mut() } else { GlobalLock(memory) };
        if !place.is_null() {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), place.cast(), wide.len());
            GlobalUnlock(memory);
            EmptyClipboard();
            // The clipboard owns the memory from here on.
            if SetClipboardData(UNICODE, memory).is_null() {
                GlobalFree(memory);
            }
        } else if !memory.is_null() {
            GlobalFree(memory);
        }
        CloseClipboard();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_small_line_counts_faults_and_the_rows_page_and_fit() {
        let fault = |kind| Fault { kind, file: "a".into(), line: 1, reason: "b".into(), count: 1, stale: false };
        assert_eq!(summary(&[]), None);
        assert_eq!(summary(&[fault(Kind::Note)]).unwrap(), "No errors, Ctrl+Shift+E");
        assert_eq!(summary(&[fault(Kind::Game), fault(Kind::Note), fault(Kind::Lua)]).unwrap(), "2 errors, Ctrl+Shift+E");
        assert_eq!((pages(0), pages(15), pages(16)), (1, 1, 2));
        let cut = fit("abcdefghijklmnopqrstuvwxyz", 12);
        assert_eq!((cut.as_str(), cut.len()), ("abcdefgh...z", 12));
        let bits = pack([8, 100, 300, 140]);
        assert!(inside(bits, 8, 100) && !inside(bits, 300, 120) && !inside(0, 0, 0));
    }

    #[test]
    fn a_box_that_was_not_drawn_lately_takes_nothing() {
        assert_eq!((standing(7, 1000, 1200), standing(7, 1000, 1201)), (7, 0));
    }

    #[test]
    fn only_the_release_of_a_taken_press_is_taken() {
        let pressed = AtomicUsize::new(0);
        // A drag of the game that ends over the box.
        assert_eq!(click(&pressed, WM_LBUTTONDOWN, false), (false, false));
        assert_eq!(click(&pressed, WM_LBUTTONUP, true), (false, false));
        assert_eq!(click(&pressed, WM_LBUTTONDOWN, true), (true, false));
        assert_eq!(click(&pressed, WM_RBUTTONUP, true), (false, false));
        assert_eq!(click(&pressed, WM_LBUTTONUP, true), (true, true));
        // Pressed on the box, released beside it: the game saw no press.
        click(&pressed, WM_LBUTTONDOWN, true);
        assert_eq!(click(&pressed, WM_LBUTTONUP, false), (true, false));
    }

    #[test]
    fn the_keys_need_ctrl_and_shift_without_alt() {
        assert_eq!(shortcut(b'E' as usize, true, true, false), Some(Key::Toggle));
        assert_eq!(shortcut(b'L' as usize, true, true, false), Some(Key::Copy));
        assert_eq!(shortcut(b'E' as usize, true, false, false), None);
        assert_eq!(shortcut(b'E' as usize, true, true, true), None);
        assert_eq!(shortcut(0x7A, true, true, false), None);
    }
}
