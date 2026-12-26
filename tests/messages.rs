//! The hook of the module `messages` runs for real, against a stand-in for the game's function.
#![cfg(all(windows, feature = "general"))]

mod rules_common;

mod common;

use rules_common::*;
use std::sync::Mutex;
use windows_sys::Win32::System::Memory::{MEM_COMMIT, PAGE_EXECUTE_READWRITE, VirtualAlloc};
use winmm::build_table::{BUILDS, Build, Code};
use winmm::{hour, memory, messages};

static DELETED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

unsafe extern "system" fn hourly(a: usize, _: usize, _: usize, _: usize) -> usize {
    a
}
unsafe extern "system" fn session(screen: usize) -> usize {
    memory::read(screen + 8).unwrap()
}
unsafe extern "system" fn entry() {}

#[test]
fn hidden_messages_are_deleted_and_the_others_arrive() {
    if common::no_game() {
        return;
    }
    // The real first instructions of the game's function. Then, when switched off: note the
    // message as deleted. Else: keep it in the handler.
    let mut code = common::real(&messages::PLACES[0].add)[..14].to_vec();
    code.extend([0x75, 0]); // jne keep, set below
    code.extend([0x48, 0x89, 0xd1]); // mov rcx, rdx
    code.extend([0x48, 0x83, 0xc4, 0x20, 0x5d]); // add rsp, 0x20; pop rbp
    code.extend([0x48, 0xb8]); // mov rax, delete
    let delete_at = code.len();
    code.extend([0; 8]);
    code.extend([0xff, 0xe0]); // jmp rax
    code[15] = (code.len() - 16) as u8;
    code.extend([0x48, 0x89, 0x51, 0x08]); // keep: mov [rcx+8], rdx
    code.extend([0x48, 0x83, 0xc4, 0x20, 0x5d, 0xc3]); // add rsp, 0x20; pop rbp; ret
    unsafe extern "system" fn delete(message: usize) {
        DELETED.lock().unwrap().push(message);
    }
    let page = unsafe {
        VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT, PAGE_EXECUTE_READWRITE) as usize
    };
    code[delete_at..delete_at + 8].copy_from_slice(&(delete as *const () as usize).to_le_bytes());
    unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len()) };

    let at_entry = at(entry as *const () as usize);
    let plain = leak([at_entry.rva]);
    let diplomatic = leak([at_entry.rva]);
    let places = messages::Places {
        add: at(page),
        message_table: plain,
        message_entry: at_entry,
        diplomatic_table: diplomatic,
        diplomatic_entry: at_entry,
        ..messages::PLACES[0]
    };

    let game = block(0x400);
    let mut table = [0usize; BUILDS[0].session_slot + 1];
    table[BUILDS[0].session_slot] = session as *const () as usize;
    let table = leak(table);
    let server_table = leak([0usize]);
    let server = leak([server_table]);
    let the_session = leak([0, 0, 0, 0, 0, 0, 0, 0, server]);
    let screen = leak([table, the_session]);
    let slot = leak([hourly as *const () as usize]);
    let build = Build {
        hourly_slot: slot,
        hourly: at(hourly as *const () as usize),
        in_game_screen: leak([screen]),
        in_game_screen_table: table,
        get_session: at(session as *const () as usize),
        single_player_server_table: server_table,
        game_state: leak([game]),
        text_of_token: at(text_of_token as *const () as usize),
        session_server: 0x40,
        flag_stride: 0x30,
        flag_value: 0x28,
        ..BUILDS[0]
    };
    let tick = || {
        let hourly: unsafe extern "system" fn(usize, usize, usize, usize) -> usize =
            unsafe { std::mem::transmute(memory::read::<usize>(slot).unwrap()) };
        unsafe { hourly(0, 0, 0, 0) };
    };
    // A handler that is switched on.
    let handler = block(0x80);
    unsafe { put(handler + 0x70, 1u8) };
    let (news, treaty) = (leak([plain]), leak([diplomatic]));
    let arrives = |message: usize| {
        unsafe { put(handler + 8, 0usize) };
        let add: unsafe extern "system" fn(usize, usize) = unsafe { std::mem::transmute(page) };
        unsafe { add(handler, message) };
        memory::read::<usize>(handler + 8) == Some(message)
    };

    unsafe { hour::install(0, &build).unwrap() };
    unsafe { messages::install_at(0, &places).unwrap() };
    assert!(arrives(news) && arrives(treaty));

    unsafe { put(game + build.global_flags, store(&[("hse_diplomatic_messages_hidden", 1)])) };
    tick();
    assert!(arrives(news) && !arrives(treaty));

    // Without an hour in between, and with an ending of the mod's own.
    unsafe { put(game + build.global_flags, store(&[("hse_messages_hidden_mymod", 1)])) };
    assert!(!arrives(news) && !arrives(treaty));
    assert_eq!(*DELETED.lock().unwrap(), [treaty, news, treaty]);

    unsafe { put(server, 0usize) };
    assert!(arrives(news) && arrives(treaty), "before the first tick of a shared session");
    unsafe { put(server, server_table) };
    unsafe { put(game + build.global_flags, 0usize) };
    assert!(arrives(news));
    unsafe { messages::uninstall() };
    unsafe { hour::uninstall() };
    let left = Code::of(page, memory::read(page).unwrap());
    assert_eq!(left.print, places.add.print, "the first bytes are back");
}
