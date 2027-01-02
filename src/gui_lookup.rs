//! Shared bb4c lookup for Lua handles and scene guides. Never retain a widget across frames.
use crate::memory::read;
use crate::{flags, memory, moments};
use std::collections::HashSet;

pub(crate) const ROOT: usize = 0x2ede920;
pub(crate) const WINDOW: usize = 0x2edeb98;
pub(crate) const BUTTON: usize = 0x2eec520;
pub(crate) const ICON: usize = 0x2ee86c8;
pub(crate) const TEXT: usize = 0x2ee1ce0;
pub(crate) const BOX: usize = 0x2ee4c38;
pub(crate) const CHECK: usize = 0x2ee7a10;
pub(crate) const EDIT: usize = 0x2ee1778;
pub(crate) const BASE_BUTTON: usize = 0x2ee20b0;
pub(crate) const GUI: usize = 0x36f4c38;
pub(crate) fn gui(base: usize) -> Option<usize> {
    let p = read::<usize>(base + GUI)?;
    (read::<usize>(p)? == base + 0x2edd8f0).then_some(p)
}
pub(crate) fn window_name(base: usize, p: usize) -> Option<String> {
    if read::<usize>(p)? != base + ROOT || read::<usize>(p + 0x30)? != base + WINDOW {
        return None;
    }
    let desc = read::<usize>(p + 0x17d0)?;
    flags::text(desc.checked_add(0x28)?)
}
pub(crate) fn visible(p: usize) -> bool {
    read::<u8>(p + 0x75).is_some_and(|v| v & 0x18 == 8)
}

// Traverse named containers only. Never descend into list rows or map objects.
// Walk the frontmost root first and prefer a visible match over a hidden one.
#[cfg(feature = "lua")]
pub(crate) fn window(base: usize, name: &str) -> Option<(usize, bool)> {
    in_tree(base, gui(base)?, name)
}
pub(crate) fn in_tree(base: usize, gui: usize, name: &str) -> Option<(usize, bool)> {
    let mut stack: std::collections::VecDeque<_> = moments::pointers(gui + 0xe8, gui + 0xf4)
        .into_iter()
        .rev()
        .filter_map(|p| Some((p.checked_sub(0x30)?, true)))
        .collect();
    let mut seen = HashSet::new();
    let mut fallback = None;
    while let Some((p, parent)) = stack.pop_front() {
        if !seen.insert(p) {
            continue;
        }
        let Some(found) = window_name(base, p) else {
            continue;
        };
        let shown = parent && visible(p + 0x30);
        if found == name {
            if shown {
                return Some((p, true));
            }
            fallback.get_or_insert((p, false));
        }
        stack.extend(
            moments::pointers(p + 0x1508, p + 0x1514)
                .into_iter()
                .rev()
                .map(|child| (child, shown)),
        );
    }
    fallback
}
#[derive(Clone, Copy)]
pub(crate) struct Widget {
    #[cfg_attr(not(feature = "lua"), allow(dead_code))]
    pub(crate) base: usize,
    pub(crate) p: usize,
    pub(crate) class: usize,
}
pub(crate) fn find(base: usize, window: usize, name: &str) -> Option<Widget> {
    type Find = unsafe extern "system" fn(usize, *const [usize; 2]) -> usize;
    type Lookup = unsafe extern "system" fn(usize, *const [usize; 2], *mut usize) -> usize;
    let key = [name.as_ptr() as usize, name.len()];
    let lookup = unsafe { std::mem::transmute::<usize, Find>(base + 0x2311740) };
    in_tables(base, window, |w, offset| {
        if offset == 0x1408 {
            let mut missing = 0;
            let other = unsafe { std::mem::transmute::<usize, Lookup>(base + 0x22fce10) };
            read::<usize>(unsafe { other(w + offset, &key, &mut missing) })
        } else {
            Some(unsafe { lookup(w + offset, &key) })
        }
    })
}
pub(crate) fn in_tables(
    base: usize,
    window: usize,
    lookup: impl Fn(usize, usize) -> Option<usize>,
) -> Option<Widget> {
    let mut stack = vec![window];
    let mut seen = HashSet::new();
    while let Some(w) = stack.pop() {
        if !seen.insert(w) || read::<usize>(w) != Some(base + ROOT) || !memory::writable(w, 0x1518)
        {
            continue;
        }
        for offset in [0x12a0, 0x1310, 0x1380, 0x12d8, 0x1348, 0x1408] {
            let p = lookup(w, offset)?;
            if p == 0 {
                continue;
            }
            let class = read::<usize>(p)?.checked_sub(base)?;
            if matches!(
                class,
                BUTTON | ICON | TEXT | BOX | CHECK | EDIT | BASE_BUTTON
            ) && memory::writable(p, 0x76)
            {
                return Some(Widget { base, p, class });
            }
        }
        stack.extend(moments::pointers(w + 0x1508, w + 0x1514));
    }
    None
}
