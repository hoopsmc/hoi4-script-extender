//! One-shot requests served once on the map frame. Keep the world camera intact.
#[path = "positioned_sound.rs"]
pub(crate) mod sound;
use super::{HOST, Host, View};
use crate::{flags, hour};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(50);
static UPDATING: AtomicBool = AtomicBool::new(false);
static NEXT: Mutex<Option<Instant>> = Mutex::new(None);

/// One flag of this name, or several that agree.
fn value(list: &[flags::Flag], key: &str) -> Option<i16> {
    let mut values = list.iter().filter(|f| f.name.as_ref() == key).map(|f| f.value);
    let first = values.next()?;
    values.all(|v| v == first).then_some(first)
}

pub(crate) fn loaded(base: usize, build: &crate::build_table::Build) {
    let store = flags::global_store(base, build);
    for f in flags::ours(base, build, store) {
        if sound::active() && sound::owns(&f.name) {
            unsafe { flags::clear(base, build, store, f.token) };
        }
    }
}

fn poll(host: &Host, view: View) {
    let now = Instant::now();
    let Ok(mut next) = NEXT.try_lock() else { return };
    if next.is_some_and(|t| now < t) {
        return;
    }
    *next = Some(now + POLL);
    let store = flags::global_store(host.base, &host.build);
    let request = flags::ours(host.base, &host.build, store);
    sound::dispatch(host, view, store, &request);
}

pub(super) fn around(screen: usize, original: impl FnOnce() -> usize) -> usize {
    if !sound::active() || hour::loading() || hour::running() || UPDATING.swap(true, SeqCst) {
        return original();
    }
    let host = HOST.lock().ok().and_then(|h| *h);
    let generation = hour::generation();
    let result = original();
    if let Some(host) = host
        && generation == hour::generation()
        && !hour::loading()
        && !hour::running()
        && let Some(view) = host.view().filter(|v| v.screen == screen)
    {
        poll(&host, view);
    }
    UPDATING.store(false, SeqCst);
    result
}
