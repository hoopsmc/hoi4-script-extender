//! The game builds this version knows, and where things are in each of them.
//!
//! A build is recognised by the SHA-256 of `hoi4.exe` alone. Every code address carries a fingerprint
//! of the 16 bytes that must stand there, so a file that another program changed in memory is noticed too.

/// A place in the game's code: offset from the image base, and the fingerprint (FNV-1a) of the first
/// 16 bytes there. The game's code itself is not written down.
#[derive(Clone, Copy, Debug)]
pub struct Code {
    pub rva: usize,
    pub print: u64,
}

impl Code {
    pub fn of(rva: usize, bytes: [u8; 16]) -> Self {
        let print = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |print, &byte| {
            (print ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        Self { rva, print }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Build {
    pub name: &'static str,
    pub sha256: &'static str,
    /// Entry of the hourly tick command in its function table, and the function that stands there.
    pub hourly_slot: usize,
    pub hourly: Code,
    /// load(controller, save, player tag) returns success after an in-game load.
    pub load_game: Code,
    /// set_controller(province, &tag, bool, bool): every change of a province's controller.
    pub set_controller: Code,
    /// How many whole instructions at the start of `set_controller` the hook replaces.
    pub set_controller_prologue: usize,
    pub scope_new: Code,
    pub scope_drop: Code,
    pub scope_set_country: Code,
    pub scope_set_state: Code,
    pub on_action_find: Code,
    pub on_action_fire: Code,
    pub on_action_database: usize,
    /// The screen object that exists only inside a campaign, and its function table.
    pub in_game_screen: usize,
    pub in_game_screen_table: usize,
    /// Position and expected target of "get session" in that table.
    pub session_slot: usize,
    pub get_session: Code,
    pub session_server: usize,
    /// Function table of the local server that only a single-player session has.
    pub single_player_server_table: usize,
    pub province_controller: usize,
    pub province_state: usize,
    pub state_id: usize,
    /// Where a scope keeps its link to FROM.
    pub scope_from: usize,
    pub token_of_text: Code,
    pub text_of_token: Code,
    /// clear(store, token) of the script flags.
    pub flag_clear: Code,
    pub game_state: usize,
    pub global_flags: usize,
    pub map: Map,
}

/// Places of the module `map`.
#[derive(Clone, Copy, Debug)]
pub struct Map {
    /// "state is impassable?": its code names the two offsets below.
    pub state_impassable: Code,
    pub state_definition: usize,
    pub definition_impassable: usize,
    pub terrain_database: Code,
    /// refresh(drawer, province): draws the border lines of a province anew.
    pub refresh_province: Code,
    pub map_drawer: usize,
    pub states: usize,
    pub state_count: usize,
    pub supply: usize,
    /// Position of "a province changed" in the supply system's function table.
    pub supply_notify_slot: usize,
    pub state_flags: usize,
    pub state_provinces: usize,
    pub state_province_count: usize,
    pub state_terrain_mask: usize,
    pub province_id: usize,
    pub province_map: usize,
    pub map_terrain: usize,
    pub terrain_token: usize,
    pub terrain_valid: usize,
    pub terrain_mask: usize,
}

pub const fn code(rva: usize, print: u64) -> Code {
    Code { rva, print }
}

pub const BUILDS: &[Build] = &[Build {
    name: "1.20.3.0.ffbb (02c5), Steam open beta, Windows",
    sha256: "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    hourly_slot: 0x2b1bc80,
    hourly: code(0xf8bde0, 0x9851_fb34_7753_174e),
    load_game: code(0xe13180, 0x41d0_2055_b55c_1a85),
    set_controller: code(0xef87b0, 0x19c6_b505_2853_e331),
    set_controller_prologue: 15,
    scope_new: code(0x5806c0, 0x8fdd_c6a6_919a_85c2),
    scope_drop: code(0x580f00, 0xda26_fe62_c870_0a9d),
    scope_set_country: code(0x586280, 0xf333_e096_9e16_de59),
    scope_set_state: code(0x5872b0, 0xce42_fa2a_5c09_6120),
    on_action_find: code(0xad1880, 0x8e09_230a_5d52_d683),
    on_action_fire: code(0xad2170, 0xd93c_b301_2cb9_ad3f),
    on_action_database: 0x356dbe0,
    in_game_screen: 0x356e320,
    in_game_screen_table: 0x2b0dc48,
    session_slot: 17,
    get_session: code(0xb96420, 0xb697_da76_1e6e_e68d),
    session_server: 0x40,
    single_player_server_table: 0x2cf6db0,
    province_controller: 0x188,
    province_state: 0xc0,
    state_id: 0x58,
    scope_from: 0x20,
    token_of_text: code(0x2659620, 0x836e_1ff7_6d81_52ea),
    text_of_token: code(0x265a420, 0x6dbe_9419_ceb2_c98b),
    game_state: 0x356dea0,
    flag_clear: code(0xd26400, 0xff6b_3eff_8a45_4c32),
    global_flags: 0x258,
    map: Map {
        state_impassable: code(0xa2ce30, 0xfca2_825c_a7f0_d02c),
        state_definition: 0x30,
        definition_impassable: 0x15c,
        terrain_database: code(0x2475b0, 0x87b5_6590_d1b5_f9e4),
        refresh_province: code(0xabfaa0, 0xe248_155c_62ac_a691),
        map_drawer: 0x3578038,
        states: 0x2c8,
        state_count: 0x2d4,
        supply: 0x3d8,
        supply_notify_slot: 3,
        state_flags: 0x540,
        state_provinces: 0x18,
        state_province_count: 0x24,
        state_terrain_mask: 0x860,
        province_id: 0xa4,
        province_map: 0xb8,
        map_terrain: 0xa8,
        terrain_token: 0x8,
        terrain_valid: 0x10,
        terrain_mask: 0x8c,
    },
}];

pub fn find(sha256: &str) -> Option<&'static Build> {
    BUILDS.iter().find(|build| build.sha256 == sha256)
}
