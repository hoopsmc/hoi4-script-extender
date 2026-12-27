use windows_sys::Win32::System::Memory::{MEM_COMMIT, PAGE_EXECUTE_READWRITE, VirtualAlloc};

/// Stand-in with a whole 16-byte entry, using no data from the game.
pub fn entry(target: usize) -> usize {
    let mut code = vec![0x90; 16];
    code.extend([0x48, 0xb8]);
    code.extend(target.to_le_bytes());
    code.extend([0xff, 0xe0]);
    let page = unsafe {
        VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT, PAGE_EXECUTE_READWRITE) as usize
    };
    assert_ne!(page, 0);
    unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len()) };
    page
}
