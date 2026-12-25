//! The loaded game executable.

use crate::memory::read;
use std::ops::Range;

struct Image {
    base: usize,
    size: usize,
    directories: usize,
}

impl Image {
    /// Only a 64-bit PE with both import directories can provide a safe slot.
    fn at(base: usize) -> Option<Self> {
        if read::<[u8; 2]>(base)? != *b"MZ" {
            return None;
        }
        let offset = read::<u32>(base.checked_add(0x3c)?)? as usize;
        let header = base.checked_add(offset)?;
        let optional = header.checked_add(24)?;
        let directories = optional.checked_add(112)?;
        let end = directories.checked_add(13 * 8)?;
        if offset < 64 || read::<[u8; 6]>(header)? != *b"PE\0\0\x64\x86"
            || read::<u16>(header + 20)? < 112 + 13 * 8
            || read::<u16>(optional)? != 0x20b || read::<u32>(optional + 108)? < 13
        {
            return None;
        }
        let size = read::<u32>(optional + 56)? as usize;
        (end <= base.checked_add(size)?).then_some(Self { base, size, directories })
    }

    fn range(&self, offset: usize, length: usize) -> Option<Range<usize>> {
        let end = offset.checked_add(length)?;
        (offset != 0 && end <= self.size).then(|| self.base + offset..self.base + end)
    }

    fn directory(&self, index: usize) -> Option<Range<usize>> {
        let [offset, size] = read::<[u32; 2]>(self.directories + index * 8)?;
        self.range(offset as usize, size as usize)
    }

    fn name(&self, offset: usize, expected: &str, ignore_case: bool) -> Option<bool> {
        let range = self.range(offset, expected.len().checked_add(1)?)?;
        for (at, byte) in range.zip(expected.bytes().chain([0])) {
            let actual = read::<u8>(at)?;
            if actual != byte && !(ignore_case && actual.eq_ignore_ascii_case(&byte)) {
                return Some(false);
            }
        }
        Some(true)
    }
}

/// Address of the import entry of `function` from `library` in the image at `base`.
pub fn import_slot(base: usize, library: &str, function: &str) -> Option<usize> {
    let image = Image::at(base)?;
    let imports = image.directory(1)?;
    let table = image.directory(12)?;
    for i in 0..imports.len() / 20 {
        let [names, _, _, name, slots] = read::<[u32; 5]>(imports.start + i * 20)?;
        if name == 0 {
            return None;
        }
        if names == 0 || !image.name(name as usize, library, true)? {
            continue;
        }
        let slot = image.range(slots as usize, 8)?.start;
        if !slot.is_multiple_of(8) || !table.contains(&slot) {
            return None;
        }
        for index in 0..(table.end - slot) / 8 {
            let at = image.range(names as usize + 8 * index, 8)?.start;
            let item = read::<u64>(at)?;
            if item == 0 {
                break;
            }
            if item >> 63 == 0 && image.name(item as usize + 2, function, false)? {
                return Some(slot + 8 * index);
            }
        }
    }
    None
}
