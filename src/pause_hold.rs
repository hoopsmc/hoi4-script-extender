//! A mod may borrow the clock for a choice that can be made while paused.
//! Only the game's normal pause command changes the clock, including on a host.
use super::{Places, STATE, TogglePause, agreed};
use crate::build_table::{Build, code};
use crate::memory::{self, read};
use crate::{flags, hour, log};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

pub(crate) const TRIGGER: &str = "hse_feature_pause_hold";
pub(crate) const GUIDE: &str = "hse_feature_guide_pause";
const FLAG: &str = "hse_pause_hold";
const GUIDE_FLAG: &str = "hse_guide_pause";
const LIMIT: Duration = Duration::from_secs(120);
const ACK: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(50);
const HOST: usize = 0x2ef0490;
const COMMAND: usize = 0x2ca9b38;
const VETO: usize = 0x1f7b3b0;
static ENABLED: AtomicBool = AtomicBool::new(false);
static WATCH: Mutex<Watch> = Mutex::new(Watch {
    world: None,
    phase: Phase::Idle,
    next: None,
});

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Order {
    Pause,
    Resume,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Request {
    Off,
    Window(Option<i32>),
    Lesson(i32),
}

impl Request {
    // A country flag alone cannot stop the clock. Never consult a local
    // country to decide a shared order, including on the host.
    fn read(held: bool, host: bool, local: impl FnOnce() -> Option<(i32, bool)>) -> Self {
        if !held {
            return Self::Off;
        }
        if host {
            return Self::Window(None);
        }
        match local() {
            Some((tag, true)) => Self::Lesson(tag),
            other => Self::Window(other.map(|(tag, _)| tag)),
        }
    }

    fn acknowledged(self, since: Instant) -> Phase {
        match self {
            Self::Lesson(tag) => Phase::Reading(tag),
            _ => Phase::Owned(since),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Idle,
    Waiting { since: Instant, initial: Request },
    Owned(Instant),
    Reading(i32),
    // A saved or expired window cannot rearm itself. A separate local
    // lesson may follow it without a frame between the two requests.
    Dormant,
    // Manual input or a pre-existing pause wins until an observed clear.
    Ignored,
}

impl Phase {
    fn step(&mut self, now: Instant, request: Request, paused: bool) -> Option<Order> {
        let requested = request != Request::Off;
        if *self == Self::Dormant && matches!(request, Request::Lesson(_)) {
            *self = Self::Idle;
        }
        match *self {
            Self::Idle if requested && !paused => {
                *self = Self::Waiting {
                    since: now,
                    initial: request,
                };
                return Some(Order::Pause);
            }
            Self::Idle if requested => *self = Self::Ignored,
            Self::Waiting { since, initial } => {
                // A network command may be delivered after the window closed.
                // Do not toggle twice, or claim a later unrelated pause.
                if now.duration_since(since) > ACK {
                    *self = if requested { Self::Ignored } else { Self::Idle };
                } else if paused {
                    if initial == Request::Off {
                        *self = if requested { Self::Ignored } else { Self::Idle };
                        return Some(Order::Resume);
                    }
                    *self = initial.acknowledged(since);
                    return self.step(now, request, true);
                } else if !requested
                    || matches!(initial, Request::Lesson(tag) if request != Request::Lesson(tag)
                        && request != Request::Window(Some(tag)))
                {
                    // Once the owner is gone, a late acknowledgement must
                    // release the pause even if that player has returned.
                    *self = Self::Waiting {
                        since,
                        initial: Request::Off,
                    };
                }
            }
            Self::Owned(_) | Self::Reading(_) if !paused => {
                *self = if requested { Self::Ignored } else { Self::Idle };
            }
            Self::Owned(_) | Self::Reading(_) if !requested => {
                *self = Self::Idle;
                return Some(Order::Resume);
            }
            // A film, lesson and queued reader can share one uninterrupted
            // pause. A new local player must never inherit the old lesson.
            Self::Owned(since) => {
                if let Request::Lesson(tag) = request {
                    *self = Self::Reading(tag);
                } else if now.duration_since(since) >= LIMIT {
                    *self = Self::Dormant;
                    return Some(Order::Resume);
                }
            }
            Self::Reading(tag) => match request {
                Request::Lesson(current) if current == tag => {}
                Request::Window(Some(current)) if current == tag => *self = Self::Owned(now),
                _ => {
                    *self = Self::Ignored;
                    return Some(Order::Resume);
                }
            },
            Self::Ignored | Self::Dormant if !requested => *self = Self::Idle,
            _ => {}
        }
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct World {
    campaign: hour::Campaign,
    screen: usize,
    server: usize,
    host: bool,
}

struct Watch {
    world: Option<World>,
    phase: Phase,
    next: Option<Instant>,
}

impl Watch {
    fn loaded(&mut self) {
        self.world = None;
        self.phase = Phase::Dormant;
        self.next = None;
    }

    fn manual(&mut self, screen: usize) {
        // Space can arrive between a successful load and the first camera poll.
        if self.world.is_some_and(|w| w.screen == screen)
            || (self.world.is_none() && self.phase == Phase::Dormant)
        {
            self.phase = Phase::Ignored;
        }
    }
}

pub(crate) fn select(base: usize, build: &Build) -> bool {
    let ok = base != 0
        && !crate::stubs::pictures_only()
        && build.sha256 == super::PLACES[0].sha256
        && read::<usize>(base + COMMAND + 20 * 8) == Some(base + 0x806510)
        && [
            code(VETO, 0x0712_6b3f_6acb_557c),
            code(0x7f6ee9, 0x5ba3_4631_a75f_7893),
            code(0x7f6f0b, 0xebd5_2948_dda4_b637),
            code(0x806510, 0x0e52_d29d_aa7f_e8b6),
        ]
        .iter()
        .all(|site| memory::in_image_code(base, base + site.rva) && hour::stands(base, site));
    ENABLED.store(ok, SeqCst);
    ok
}

fn world(base: usize, build: &Build, screen: usize) -> Option<World> {
    if screen == 0
        || read::<usize>(base + build.in_game_screen) != Some(screen)
        || read::<usize>(screen) != Some(base + build.in_game_screen_table)
    {
        return None;
    }
    // Do not consume a saved request from a half-restored map.
    let (campaign, single) = hour::paint_campaign()?;
    let session = hour::current_session();
    if session == 0 {
        return None;
    }
    let server = read::<usize>(session.checked_add(build.session_server)?)?;
    let table = read::<usize>(server)?;
    if !authority(
        table,
        base + build.single_player_server_table,
        base + HOST,
        single,
    ) {
        return None;
    }
    Some(World {
        campaign,
        screen,
        server,
        host: !single,
    })
}

fn authority(table: usize, solo: usize, host: usize, single: bool) -> bool {
    table == if single { solo } else { host }
}

// Called only for the two verified pause inputs, before forwarding the press.
pub(crate) fn manual(screen: usize) {
    if ENABLED.load(SeqCst)
        && let Ok(mut watch) = WATCH.lock()
    {
        watch.manual(screen);
    }
}

pub(crate) fn on_load() {
    if let Ok(mut watch) = WATCH.lock() {
        watch.loaded();
    }
}

fn can_toggle(base: usize, build: &Build, places: &Places, current: World) -> bool {
    let slot = base + build.in_game_screen_table + 8 * places.toggle_slot;
    if !super::no_pause::matches(slot, base + places.toggle_pause.rva)
        || !hour::stands(base, &places.toggle_pause)
        || world(base, build, current.screen) != Some(current)
    {
        return false;
    }
    let Some(ui) = read::<usize>(current.screen + 0x6d0).filter(|p| *p != 0) else {
        return false;
    };
    // Respect the same modal-window veto as the space key. Do not send a
    // second network order while waiting for the first to be processed.
    type Veto = unsafe extern "system" fn(usize) -> u8;
    let veto = unsafe { std::mem::transmute::<usize, Veto>(base + VETO) };
    unsafe { veto(ui) == 0 }
}

pub(crate) fn frame(screen: usize) {
    if !ENABLED.load(SeqCst) || hour::running() || hour::loading() {
        return;
    }
    let now = Instant::now();
    {
        let Ok(mut watch) = WATCH.try_lock() else {
            return;
        };
        if watch.next.is_some_and(|next| now < next) {
            return;
        }
        watch.next = Some(now + POLL);
    }
    let Some((base, build, places)) = STATE
        .lock()
        .ok()
        .and_then(|s| s.as_ref().map(|s| (s.base, s.build, s.places)))
    else {
        return;
    };
    let Some(current) = world(base, &build, screen) else {
        // A client cannot release the old host's pause, even if the screen
        // address survived a host change.
        if let Ok(mut watch) = WATCH.lock()
            && watch.world.take().is_some()
        {
            watch.phase = Phase::Ignored;
        }
        return;
    };
    let reason = agreed(
        flags::global(base, &build)
            .iter()
            .filter(|f| f.name.as_ref() == FLAG)
            .map(|f| f.value),
    )
    .filter(|n| (1..=9).contains(n));
    let request = Request::read(reason.is_some(), current.host, || {
        let (tag, store) = crate::camera::local_player::player_flags(base, &build, &mut None)?;
        let marked = flags::ours(base, &build, store)
            .iter()
            .any(|f| f.name.as_ref() == GUIDE_FLAG);
        Some((tag, marked))
    });
    let Some([paused @ 0..=1, manual]) = read::<[u8; 2]>(screen + places.paused) else {
        return;
    };
    let (prior, next, order) = {
        let Ok(mut watch) = WATCH.lock() else { return };
        if watch
            .world
            .replace(current)
            .is_some_and(|old| old != current)
            || (!current.host && paused == 1 && manual != 0)
        {
            watch.phase = Phase::Ignored;
        }
        let prior = watch.phase;
        let Some(order) = watch.phase.step(now, request, paused != 0) else {
            return;
        };
        (prior, watch.phase, order)
    };
    // Never hold a lock across the game's own code.
    if !can_toggle(base, &build, &places, current) {
        if let Ok(mut watch) = WATCH.lock()
            && watch.world == Some(current)
            && watch.phase == next
        {
            watch.phase = prior;
        }
        return;
    }
    if !WATCH
        .lock()
        .is_ok_and(|w| w.world == Some(current) && w.phase == next)
        || read::<u8>(screen + places.paused) != Some(paused)
    {
        return;
    }
    let toggle =
        unsafe { std::mem::transmute::<usize, TogglePause>(base + places.toggle_pause.rva) };
    // Solo uses an automatic pause so the game can protect a manual one.
    // The host uses the exact player order, which the game sends to peers.
    unsafe { toggle(screen, i32::from(current.host)) };
    // A long frame after a synchronous pause must not lose ownership to
    // the network acknowledgement timeout.
    if order == Order::Pause
        && world(base, &build, screen) == Some(current)
        && read::<u8>(screen + places.paused) == Some(1)
        && let Ok(mut watch) = WATCH.lock()
        && watch.world == Some(current)
        && watch.phase == next
    {
        watch.phase = request.acknowledged(now);
    }
    log::line(&format!(
        "pause hold: {order:?} order, host {}, reason {}, request {request:?}",
        current.host,
        reason.unwrap_or(0)
    ));
}

#[cfg(test)]
mod tests {
    use super::Request::Off;
    use super::*;

    const WINDOW: Request = Request::Window(Some(1));
    const LESSON: Request = Request::Lesson(1);

    #[test]
    fn only_a_solo_game_or_the_actual_host_may_send_an_order() {
        assert!(authority(1, 1, 2, true));
        assert!(authority(2, 1, 2, false));
        for table in [0, 1, 3, usize::MAX] {
            assert!(!authority(table, 1, 2, false));
        }
    }

    #[test]
    fn an_existing_pause_or_a_player_override_is_never_reversed() {
        let now = Instant::now();
        let mut p = Phase::Idle;
        assert_eq!(p.step(now, WINDOW, true), None);
        assert_eq!(p.step(now, Off, true), None);
        assert_eq!(p.step(now, WINDOW, false), Some(Order::Pause));
        assert_eq!(p.step(now, WINDOW, true), None);
        assert_eq!(p.step(now, WINDOW, false), None);
        assert_eq!(p.step(now + LIMIT, WINDOW, true), None);
        assert_eq!(p.step(now + LIMIT, Off, true), None);
    }

    #[test]
    fn release_on_click_or_real_time_even_if_the_network_is_late() {
        let now = Instant::now();
        let mut p = Phase::Idle;
        assert_eq!(p.step(now, WINDOW, false), Some(Order::Pause));
        assert_eq!(p.step(now, WINDOW, false), None);
        assert_eq!(p.step(now, Off, false), None);
        assert_eq!(p.step(now + POLL, Off, true), Some(Order::Resume));
        assert_eq!(p.step(now + POLL, Off, true), None);
        assert_eq!(p.step(now, WINDOW, false), Some(Order::Pause));
        assert_eq!(p.step(now, WINDOW, true), None);
        assert_eq!(p.step(now + LIMIT - POLL, WINDOW, true), None);
        assert_eq!(p.step(now + LIMIT, WINDOW, true), Some(Order::Resume));
        assert_eq!(p.step(now + LIMIT, WINDOW, false), None);
        assert_eq!(p.step(now + LIMIT, Off, false), None);
        assert_eq!(p.step(now + LIMIT, WINDOW, false), Some(Order::Pause));
        assert_eq!(p.step(now + LIMIT + ACK + POLL, WINDOW, true), None);
        assert_eq!(p.step(now + LIMIT + ACK + POLL, Off, true), None);
    }

    #[test]
    fn only_a_local_solo_lesson_can_extend_a_window() {
        assert_eq!(Request::read(false, false, || panic!("no hold")), Off);
        assert_eq!(
            Request::read(true, true, || panic!("shared game")),
            Request::Window(None)
        );
        assert_eq!(Request::read(true, false, || Some((1, false))), WINDOW);
        assert_eq!(Request::read(true, false, || Some((1, true))), LESSON);
    }

    #[test]
    fn losing_the_player_releases_only_the_lesson_even_during_acknowledgement() {
        let now = Instant::now();
        for local in [None, Some((2, false)), Some((2, true))] {
            let other = Request::read(true, false, || local);
            let mut pending = Phase::Idle;
            assert_eq!(pending.step(now, LESSON, false), Some(Order::Pause));
            assert_eq!(pending.step(now, other, false), None);
            assert_eq!(pending.step(now, LESSON, true), Some(Order::Resume));
            assert_eq!(pending.step(now, LESSON, false), None);
            for mut p in [
                Phase::Reading(1),
                Phase::Waiting {
                    since: now,
                    initial: LESSON,
                },
            ] {
                assert_eq!(p.step(now, other, true), Some(Order::Resume));
                assert_eq!(p.step(now, other, false), None);
                assert_eq!(p.step(now, Off, false), None);
                assert_eq!(p.step(now, LESSON, false), Some(Order::Pause));
            }
        }
    }

    #[test]
    fn only_the_saved_lesson_rearms_and_space_before_the_first_poll_wins() {
        let now = Instant::now();
        let mut watch = Watch {
            world: None,
            phase: Phase::Reading(1),
            next: Some(now + POLL),
        };
        watch.loaded();
        assert_eq!(watch.next, None);
        assert_eq!(watch.phase.step(now, WINDOW, false), None);
        assert_eq!(watch.phase.step(now, LESSON, false), Some(Order::Pause));
        assert_eq!(watch.phase.step(now, LESSON, true), None);
        let later = now + Duration::from_secs(15 * 60);
        assert_eq!(watch.phase.step(later, LESSON, true), None);
        assert_eq!(watch.phase.step(later, Off, true), Some(Order::Resume));
        assert_eq!(watch.phase.step(later, Off, false), None);

        watch.loaded();
        watch.manual(1);
        assert_eq!(watch.phase.step(later, LESSON, false), None);
        assert_eq!(watch.phase.step(later, WINDOW, false), None);
        assert_eq!(watch.phase.step(later, Off, false), None);
        watch.loaded();
        assert_eq!(watch.phase.step(later, LESSON, true), None);
        assert_eq!(watch.phase.step(later, Off, true), None);
    }

    #[test]
    fn film_lesson_and_queued_reader_need_no_gap_in_the_global_flag() {
        let start = Instant::now();
        let mut p = Phase::Idle;
        assert_eq!(p.step(start, WINDOW, false), Some(Order::Pause));
        assert_eq!(p.step(start, WINDOW, true), None);
        assert_eq!(p.step(start + LIMIT, LESSON, true), None);
        let end = start + Duration::from_secs(17 * 60);
        assert_eq!(p.step(end, LESSON, true), None);
        assert_eq!(p.step(end, WINDOW, true), None);
        assert_eq!(p.step(end + LIMIT - POLL, WINDOW, true), None);
        assert_eq!(p.step(end + LIMIT, WINDOW, true), Some(Order::Resume));
        assert_eq!(p.step(end + LIMIT, WINDOW, false), None);
        assert_eq!(p.step(end + LIMIT, LESSON, false), Some(Order::Pause));
        assert_eq!(p.step(end + LIMIT, LESSON, true), None);
        assert_eq!(p.step(end + LIMIT, LESSON, false), None);
        assert_eq!(p.step(end + LIMIT, LESSON, false), None);
        assert_eq!(p.step(end + LIMIT, Off, true), None);
    }
}
