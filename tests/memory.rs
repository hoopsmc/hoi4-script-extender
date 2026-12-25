//! Memory guards in a scratch allocation owned by this test process.
#![cfg(windows)]

use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_GUARD, PAGE_READONLY, PAGE_READWRITE,
    VirtualAlloc, VirtualFree, VirtualProtect,
};
use winmm::memory;

fn test_function() {}

#[test]
fn data_writes_and_virtual_calls_stay_within_their_regions() {
    let page = unsafe { VirtualAlloc(std::ptr::null(), 8192, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
    assert!(!page.is_null());
    let at = page as usize;
    let protect = |flags| {
        let mut old = 0;
        assert_ne!(
            unsafe { VirtualProtect((at + 4096) as *const _, 4096, flags, &mut old) },
            0
        );
    };
    assert!(!memory::writable(0, 1));
    assert!(!memory::writable(at, 0));
    assert!(!memory::writable(at, usize::MAX));
    assert!(memory::writable(at, 8192));
    assert!(!memory::in_image_code(0, at));
    protect(PAGE_READONLY);
    assert!(memory::writable(at, 4096));
    assert!(!memory::writable(at, 4097));
    assert!(!unsafe { memory::write(at + 4095, &[1, 2], false) });
    assert_eq!(memory::read::<[u8; 2]>(at + 4095), Some([0, 0]));
    protect(PAGE_READWRITE | PAGE_GUARD);
    assert!(!memory::writable(at + 4096, 1));
    protect(PAGE_EXECUTE_READ);
    let image = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    assert!(!memory::writable(at + 4096, 1));
    assert!(memory::in_image_code(0, at + 4096));
    assert!(!memory::in_image_code(image, at + 4096));
    assert!(memory::in_image_code(image, test_function as *const () as usize));
    assert_ne!(unsafe { VirtualFree(page, 0, MEM_RELEASE) }, 0);
}

#[test]
fn a_foreign_change_is_neither_hidden_nor_overwritten_by_removal() {
    let page = unsafe {
        VirtualAlloc(
            std::ptr::null(),
            4096,
            MEM_RESERVE | MEM_COMMIT,
            PAGE_EXECUTE_READ,
        )
    };
    assert!(!page.is_null());
    let at = page as usize;
    // Nothing here is ever executed.
    unsafe {
        assert!(memory::redirect(at, 19, test_function as *const () as usize));
        assert_eq!(memory::code_at(at + 3), Some([0; 16]));
        assert!(memory::trampoline(at + 18, 14).is_none());
        let patch = memory::read::<[u8; 19]>(at).unwrap();
        assert!(memory::write(at + 18, &[42], true));
        assert_eq!(memory::code_at(at), None);
        memory::restore(at);
        assert_eq!(memory::read::<u8>(at + 18), Some(42));
        assert!(memory::write(at, &patch, true));
        memory::restore(at);
        assert_eq!(memory::read::<[u8; 19]>(at), Some([0; 19]));
        assert_ne!(VirtualFree(page, 0, MEM_RELEASE), 0);
    }
}
