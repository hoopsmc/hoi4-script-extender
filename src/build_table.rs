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
    /// Some builds reset the scope and store a state id directly at this offset.
    pub scope_state_offset: Option<usize>,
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
    /// Length of one flag record and offset of its signed value.
    pub flag_stride: usize,
    pub flag_value: usize,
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
    /// The fingerprint identifies a call site only. It cannot be invoked.
    pub refresh_inlined: bool,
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
    name: "1.20.3.0.bb4c (9926), Steam open beta, Windows",
    sha256: "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    hourly_slot: 0x2cd1cf8,
    hourly: code(0xb71bf0, 0x3022_d1a4_90c0_ef15),
    load_game: code(0x719510, 0x48fa_c62f_1302_7b4a),
    set_controller: code(0x124c130, 0x19c6_b505_2853_e331),
    set_controller_prologue: 15,
    scope_new: code(0x645460, 0x9b7e_b66e_cffe_2ceb),
    scope_drop: code(0x645590, 0x3009_c162_c1cc_672a),
    scope_set_country: code(0x646780, 0xf333_e096_9e16_de59),
    scope_set_state: code(0x646450, 0xda7c_99d7_47f4_6c5f),
    scope_state_offset: Some(0xa8),
    on_action_find: code(0x969050, 0x4341_452d_0587_cd87),
    on_action_fire: code(0x969160, 0xa4e5_a1cd_f175_30e0),
    on_action_database: 0x38476f8,
    in_game_screen: 0x36f4668,
    in_game_screen_table: 0x2ca9088,
    session_slot: 17,
    get_session: code(0x7dd040, 0xb697_da76_1e6e_e68d),
    session_server: 0x40,
    single_player_server_table: 0x2eef558,
    province_controller: 0x188,
    province_state: 0xc0,
    state_id: 0x58,
    scope_from: 0x20,
    token_of_text: code(0x24ef4c0, 0x8c4a_86c8_ad74_1f54),
    text_of_token: code(0x24efd80, 0xa166_687a_6e89_20cb),
    game_state: 0x36f4680,
    flag_clear: code(0x701a80, 0xbea9_299c_b59a_6772),
    global_flags: 0x218,
    flag_stride: 0x18,
    flag_value: 0x14,
    map: Map {
        state_impassable: code(0x124d74b, 0x3009_bd65_4a3c_b640),
        state_definition: 0x30,
        definition_impassable: 0x14c,
        terrain_database: code(0x122180, 0xabbb_7471_1848_0005),
        refresh_province: code(0x124cdbe, 0xba90_4a3d_ad48_4f23),
        refresh_inlined: true,
        map_drawer: 0x37c1730,
        states: 0x288,
        state_count: 0x294,
        supply: 0x398,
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
