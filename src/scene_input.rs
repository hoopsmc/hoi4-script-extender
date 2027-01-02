//! A scene may consume game controls in its own window, on the owning thread.
//! Window management and desktop shortcuts keep going to Windows. No cursor
//! capture, global hooks or changes to the state of any input device.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_ESCAPE, VK_F4, VK_LMENU, VK_LWIN, VK_MENU, VK_RMENU, VK_RWIN, VK_SPACE, VK_TAB,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// An earlier timeout or a late destroy message cannot disarm a newer scene.
static NEXT: AtomicUsize = AtomicUsize::new(1);
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static ESCAPE_HELD: AtomicUsize = AtomicUsize::new(0);
static SKIP_PRESSED: AtomicUsize = AtomicUsize::new(0);
static ARMED_AT: AtomicU64 = AtomicU64::new(0);
const MAX_MS: u64 = super::path::MAX_MS as u64;
const LAST_RESORT: Duration = Duration::from_millis(MAX_MS + 5_000);

fn revoke(id: usize) {
    let _ = ACTIVE.compare_exchange(id, 0, SeqCst, SeqCst);
    let _ = ESCAPE_HELD.compare_exchange(id, 0, SeqCst, SeqCst);
    let _ = SKIP_PRESSED.compare_exchange(id, 0, SeqCst, SeqCst);
}

pub(super) fn abort(id: usize) {
    revoke(id);
}

pub(super) fn playing() -> bool {
    ACTIVE.load(SeqCst) != 0
}

pub(super) fn showing(id: usize, window: HWND) -> bool {
    id != 0 && ESCAPE_HELD.load(SeqCst) != id && attached(id, window) && on_time(id)
}

pub(super) fn cancel() {
    revoke(ACTIVE.load(SeqCst));
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Pass,
    Eat,
    Escape,
    Release,
    Cancel,
}

fn action(msg: u32, key: usize) -> Action {
    match msg {
        WM_KILLFOCUS | WM_CANCELMODE | WM_CLOSE | WM_DESTROY | WM_NCDESTROY | WM_ENTERSIZEMOVE
        | WM_ENTERMENULOOP | WM_QUERYENDSESSION => Action::Cancel,
        WM_ACTIVATEAPP if key == 0 => Action::Cancel,
        WM_ACTIVATE if key & 0xffff == WA_INACTIVE as usize => Action::Cancel,
        WM_KEYDOWN | WM_SYSKEYDOWN if key == VK_ESCAPE as usize => Action::Escape,
        WM_KEYUP | WM_SYSKEYUP if key == VK_ESCAPE as usize => Action::Release,
        WM_KEYUP | WM_SYSKEYUP | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP
        | WM_POINTERUP => Action::Pass,
        WM_SYSKEYDOWN
            if [VK_MENU, VK_LMENU, VK_RMENU, VK_TAB, VK_F4, VK_SPACE]
                .into_iter()
                .any(|k| key == usize::from(k)) =>
        {
            Action::Pass
        }
        WM_SYSCHAR if key == VK_SPACE as usize => Action::Pass,
        WM_KEYDOWN if key == VK_LWIN as usize || key == VK_RWIN as usize => Action::Pass,
        WM_KEYDOWN
        | WM_SYSKEYDOWN
        | WM_SYSCHAR
        | WM_SYSDEADCHAR
        | WM_CHAR
        | WM_DEADCHAR
        | WM_UNICHAR
        | WM_MOUSEFIRST..=WM_MOUSELAST
        | WM_POINTERDOWN
        | WM_POINTERWHEEL
        | WM_POINTERHWHEEL => Action::Eat,
        _ => Action::Pass,
    }
}

// The first press hands back every control except this one key. Its repeats,
// translated characters and release must not reach the next window in the game.
fn message(held: &AtomicUsize, id: usize, msg: u32, key: usize) -> Action {
    let choice = action(msg, key);
    if held.load(SeqCst) == id {
        return match choice {
            Action::Escape => Action::Eat,
            Action::Cancel | Action::Release => choice,
            _ if matches!(msg, WM_CHAR | WM_SYSCHAR) && key == VK_ESCAPE as usize => Action::Eat,
            _ => Action::Pass,
        };
    }
    if choice == Action::Escape {
        held.store(id, SeqCst);
    } else if choice == Action::Release {
        return Action::Pass;
    }
    choice
}

fn attached(id: usize, window: HWND) -> bool {
    ACTIVE.load(SeqCst) == id
        && !crate::hour::loading()
        && unsafe { GetForegroundWindow() == window }
}

fn within_limit(elapsed_ms: u64, escape_held: bool) -> bool {
    // After Skip the game already has every other control. Keep consuming just
    // this Escape through key-up, bounded by the original watchdog deadline.
    elapsed_ms < if escape_held { LAST_RESORT.as_millis() as u64 } else { MAX_MS }
}

fn on_time(id: usize) -> bool {
    let elapsed = unsafe { GetTickCount64() }.saturating_sub(ARMED_AT.load(SeqCst));
    within_limit(elapsed, ESCAPE_HELD.load(SeqCst) == id)
}

// SDL remembers the last position sent to the game. Change that position
// without moving the system pointer, pressing a button or touching a new window.
fn pointer(window: HWND, centre: bool) -> Option<LPARAM> {
    let mut pid = 0;
    unsafe {
        if window.is_null()
            || GetForegroundWindow() != window
            || GetWindowThreadProcessId(window, &mut pid) != GetCurrentThreadId()
            || pid != std::process::id()
            || crate::hour::loading()
        {
            return None;
        }
        let mut pt = POINT { x: 0, y: 0 };
        if centre {
            let mut r: RECT = std::mem::zeroed();
            if GetClientRect(window, &mut r) == 0 || r.right < 2 || r.bottom < 2 {
                return None;
            }
            pt.x = r.right / 2;
            pt.y = r.bottom / 2;
        } else if GetCursorPos(&mut pt) == 0 || ScreenToClient(window, &mut pt) == 0 {
            return None;
        }
        let x = i16::try_from(pt.x).ok()? as u16;
        let y = i16::try_from(pt.y).ok()? as u16;
        Some((u32::from(x) | (u32::from(y) << 16)) as LPARAM)
    }
}

fn inside(window: HWND) -> bool {
    let mut bounds: RECT = unsafe { std::mem::zeroed() };
    let mut point = POINT { x: 0, y: 0 };
    unsafe {
        GetForegroundWindow() == window
            && GetClientRect(window, &mut bounds) != 0
            && GetCursorPos(&mut point) != 0
            && ScreenToClient(window, &mut point) != 0
            && (0..bounds.right).contains(&point.x)
            && (0..bounds.bottom).contains(&point.y)
    }
}

fn skip_click(pressed: &AtomicUsize, id: usize, msg: u32, hit: bool) -> Option<Action> {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            pressed.store(if hit { id } else { 0 }, SeqCst);
            Some(Action::Eat)
        }
        WM_LBUTTONUP if pressed.compare_exchange(id, 0, SeqCst, SeqCst).is_ok() => {
            Some(if hit { Action::Release } else { Action::Eat })
        }
        _ => None,
    }
}

unsafe extern "system" fn filter(
    window: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    cursor: usize,
) -> LRESULT {
    // This callback never locks, calls into the simulation or records input.
    let choice = if !attached(id, window) || action(msg, w) == Action::Cancel {
        Action::Cancel
    } else if on_time(id) {
        if ESCAPE_HELD.load(SeqCst) != id {
            if msg == WM_SETCURSOR && (l as u16) == HTCLIENT as u16 && w == window as usize {
                unsafe { SetCursor(std::ptr::null_mut()) };
                return 1;
            }
            if matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK)
                && let Some(result) =
                    skip_click(&SKIP_PRESSED, id, msg, super::scene_hud::button(id, l))
            {
                if result == Action::Release {
                    revoke(id);
                    unsafe { RemoveWindowSubclass(window, Some(filter), id) };
                    if inside(window) {
                        unsafe { SetCursor(cursor as HCURSOR) };
                    }
                }
                return 0;
            }
        }
        message(&ESCAPE_HELD, id, msg, w)
    } else {
        // The last frame of a ten-minute route may still need to report completion.
        // Stop filtering immediately, even when no more frames arrive.
        unsafe { RemoveWindowSubclass(window, Some(filter), id) };
        if inside(window) {
            unsafe { SetCursor(cursor as HCURSOR) };
        }
        Action::Pass
    };
    match choice {
        Action::Escape => {
            if inside(window) {
                unsafe { SetCursor(cursor as HCURSOR) };
            }
            if let Some(pos) = pointer(window, false) {
                unsafe { DefSubclassProc(window, WM_MOUSEMOVE, 0, pos) };
            }
            return 0;
        }
        Action::Release | Action::Cancel => {
            revoke(id);
            unsafe { RemoveWindowSubclass(window, Some(filter), id) };
            if inside(window) {
                unsafe { SetCursor(cursor as HCURSOR) };
            }
            if choice == Action::Release {
                return 0;
            }
        }
        Action::Eat if ACTIVE.load(SeqCst) == id => return 0,
        _ => {}
    }
    unsafe { DefSubclassProc(window, msg, w, l) }
}

/// Only used from the game window's update. A watchdog never touches an
/// HWND or a game object. It revokes permission if updates stop altogether.
pub(super) struct Guard {
    window: usize,
    thread: u32,
    id: usize,
    cursor: usize,
    _timer: Sender<()>,
}

// Also used by the lesson pointer, which never captures or consumes input.
pub(super) fn focused_window() -> Option<HWND> {
    let window = unsafe { GetForegroundWindow() };
    let thread = unsafe { GetCurrentThreadId() };
    let mut owner = 0;
    let mut gui: GUITHREADINFO = unsafe { std::mem::zeroed() };
    gui.cbSize = size_of::<GUITHREADINFO>() as u32;
    if window.is_null()
        || unsafe { GetWindowThreadProcessId(window, &mut owner) } != thread
        || owner != std::process::id()
        || unsafe { GetGUIThreadInfo(thread, &mut gui) } == 0
        || gui.hwndActive != window
        || gui.hwndFocus != window
        || !gui.hwndCapture.is_null()
        || !gui.hwndCaret.is_null()
        || !gui.hwndMenuOwner.is_null()
        || !gui.hwndMoveSize.is_null()
    {
        return None;
    }
    Some(window)
}

impl Guard {
    pub(super) fn arm() -> Result<Self, &'static str> {
        let started = Instant::now();
        let ticks = unsafe { GetTickCount64() };
        let window = focused_window().ok_or("game window busy or unavailable")?;
        let thread = unsafe { GetCurrentThreadId() };
        let id = NEXT.fetch_add(1, SeqCst);
        if id == 0 || ACTIVE.compare_exchange(0, id, SeqCst, SeqCst).is_err() {
            cancel();
            return Err("second scene");
        }
        // Both limits start here. Repeated presses can never extend the timer.
        ARMED_AT.store(ticks, SeqCst);
        let (sender, receiver) = mpsc::channel();
        let guard = Self {
            window: window as usize,
            thread,
            id,
            cursor: unsafe { GetCursor() } as usize,
            _timer: sender,
        };
        std::thread::Builder::new()
            .name("scene timeout".into())
            .spawn(move || {
                let remaining = LAST_RESORT.saturating_sub(started.elapsed());
                if matches!(
                    receiver.recv_timeout(remaining),
                    Err(mpsc::RecvTimeoutError::Timeout)
                ) {
                    revoke(id);
                }
            })
            .map_err(|_| "no scene watchdog")?;
        let centre = pointer(window, true).ok_or("no client position")?;
        unsafe { SendMessageW(window, WM_MOUSEMOVE, 0, centre) };
        if !guard.live()
            || unsafe { SetWindowSubclass(window, Some(filter), id, guard.cursor) } == 0
        {
            return Err("scene window unavailable");
        }
        if inside(window) {
            unsafe { SetCursor(std::ptr::null_mut()) };
        }
        Ok(guard)
    }

    pub(super) fn present(
        &self,
        screen: usize,
        ms: u32,
        duration: u32,
        caption: Option<std::sync::Arc<str>>,
        gui: bool,
        trace: bool,
    ) -> Result<(), &'static str> {
        if !self.live() {
            return Err("scene window lost");
        }
        if inside(self.window as HWND) {
            unsafe { SetCursor(std::ptr::null_mut()) };
        }
        super::scene_hud::present(screen, self.window, self.id, ms, duration, caption, gui, trace)
    }

    fn attached(&self) -> bool {
        unsafe { GetCurrentThreadId() == self.thread && attached(self.id, self.window as HWND) }
    }

    pub(super) fn draining(&self) -> bool {
        ESCAPE_HELD.load(SeqCst) == self.id && self.attached() && on_time(self.id)
    }

    pub(super) fn uninterrupted(&self) -> bool {
        ESCAPE_HELD.load(SeqCst) != self.id && self.attached()
    }

    pub(super) fn live(&self) -> bool {
        self.uninterrupted() && on_time(self.id)
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        // A conflict or the watchdog can revoke the token before Drop runs.
        // Never disturb a newer owner. The focus and HWND checks still apply.
        let current = ACTIVE.load(SeqCst);
        let restore = current == 0 || current == self.id;
        revoke(self.id);
        if unsafe { GetCurrentThreadId() } == self.thread {
            let window = self.window as HWND;
            unsafe { RemoveWindowSubclass(window, Some(filter), self.id) };
            if restore && inside(window) && unsafe { GetCursor() }.is_null() {
                unsafe { SetCursor(self.cursor as HCURSOR) };
            }
            if restore && let Some(pos) = pointer(window, false) {
                unsafe { SendMessageW(window, WM_MOUSEMOVE, 0, pos) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_controls_leave_desktop_and_escape_available() {
        for msg in [WM_KEYDOWN, WM_CHAR, WM_LBUTTONDOWN, WM_MOUSEWHEEL] {
            assert_eq!(action(msg, 32), Action::Eat);
        }
        for msg in [
            WM_KEYUP,
            WM_RBUTTONUP,
            WM_SYSKEYDOWN,
            WM_SYSKEYUP,
            WM_NCHITTEST,
            WM_PAINT,
            WM_SYSCOMMAND,
        ] {
            assert_eq!(action(msg, 32), Action::Pass);
        }
        assert_eq!(action(WM_SYSKEYDOWN, b'X' as usize), Action::Eat);
        assert_eq!(action(WM_SYSCHAR, b'x' as usize), Action::Eat);
        assert_eq!(action(WM_SYSKEYUP, VK_MENU as usize), Action::Pass);
        assert_eq!(action(WM_KEYUP, b'X' as usize), Action::Pass);
        for key in [VK_MENU, VK_TAB, VK_F4, VK_SPACE] {
            assert_eq!(action(WM_SYSKEYDOWN, usize::from(key)), Action::Pass);
        }
        assert_eq!(action(WM_KEYDOWN, VK_ESCAPE as usize), Action::Escape);
        assert_eq!(action(WM_KILLFOCUS, 0), Action::Cancel);
        assert_eq!(action(WM_ACTIVATEAPP, 0), Action::Cancel);
        assert_eq!(action(WM_CLOSE, 0), Action::Cancel);
    }

    #[test]
    fn skip_requires_a_down_and_up_on_the_same_button() {
        let held = AtomicUsize::new(0);
        assert_eq!(skip_click(&held, 2, WM_LBUTTONUP, true), None);
        assert_eq!(
            skip_click(&held, 2, WM_LBUTTONDOWN, true),
            Some(Action::Eat)
        );
        assert_eq!(skip_click(&held, 2, WM_LBUTTONUP, false), Some(Action::Eat));
        assert_eq!(
            skip_click(&held, 2, WM_LBUTTONDOWN, false),
            Some(Action::Eat)
        );
        assert_eq!(skip_click(&held, 2, WM_LBUTTONUP, true), None);
        assert_eq!(
            skip_click(&held, 2, WM_LBUTTONDOWN, true),
            Some(Action::Eat)
        );
        assert_eq!(skip_click(&held, 3, WM_LBUTTONUP, true), None);
        assert_eq!(
            skip_click(&held, 2, WM_LBUTTONUP, true),
            Some(Action::Release)
        );
        assert_eq!(skip_click(&held, 2, WM_LBUTTONUP, true), None);
    }

    #[test]
    fn escape_repeats_and_release_do_not_open_the_menu() {
        let held = AtomicUsize::new(0);
        let send = |msg| message(&held, 7, msg, VK_ESCAPE as usize);
        assert_eq!(send(WM_KEYDOWN), Action::Escape);
        assert_eq!(message(&held, 7, WM_LBUTTONDOWN, 1), Action::Pass);
        assert_eq!(message(&held, 7, WM_KEYDOWN, b'X' as usize), Action::Pass);
        assert_eq!(send(WM_CHAR), Action::Eat);
        assert_eq!(send(WM_KEYDOWN), Action::Eat);
        assert_eq!(send(WM_KEYDOWN), Action::Eat);
        assert_eq!(send(WM_KEYUP), Action::Release);
        assert_eq!(message(&held, 8, WM_KEYDOWN, b'X' as usize), Action::Eat);
    }

    #[test]
    fn held_escape_across_the_ten_minute_limit() {
        let held = AtomicUsize::new(0);
        let key = usize::from(VK_ESCAPE);
        let send = |ms, msg, w| {
            if within_limit(ms, held.load(SeqCst) == 7) {
                message(&held, 7, msg, w)
            } else {
                Action::Pass
            }
        };
        assert_eq!(send(599_999, WM_KEYDOWN, key), Action::Escape);
        assert_eq!(send(600_050, WM_KEYDOWN, key), Action::Eat, "late Escape repeat");
        assert_eq!(send(600_070, WM_CHAR, key), Action::Eat);
        assert_eq!(send(600_090, WM_LBUTTONDOWN, 1), Action::Pass);
        assert_eq!(send(600_100, WM_KEYDOWN, b'X' as usize), Action::Pass);
        assert_eq!(send(600_200, WM_KEYUP, key), Action::Release);
        assert!(within_limit(20_000, false));
        assert!(!within_limit(600_000, false));
        assert!(within_limit(604_999, true));
        assert!(!within_limit(605_000, true));
    }

    #[test]
    fn old_watchdog_cannot_cancel_a_later_playback() {
        ACTIVE.store(23, SeqCst);
        revoke(22);
        assert_eq!(ACTIVE.load(SeqCst), 23);
        revoke(23);
        assert_eq!(ACTIVE.load(SeqCst), 0);
    }
}
