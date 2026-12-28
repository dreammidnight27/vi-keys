//! Native semantic `CControl` Keyboard & Mouse input for GTA VI (Scarlett 1.0.2.1).
//!
//! Instead of cramming keyboard and mouse inputs onto 14 Xbox gamepad buttons
//! (where `LMB`/`RMB` collide with `RT`/`LT` and `W`/`S` collide between on-foot
//! movement and vehicle throttle), this module injects semantic `INPUT_*` actions
//! directly into the game's `CControl` action readers (`ACTION_ROW_READ` and
//! `NATIVE_DIGITAL_PRESS`) and drives left-stick / vehicle-trigger writers
//! context-sensitively while leaving real Xbox and DualSense controllers untouched.

use alloc::string::String;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use crate::input::{AltTab, Home, KeySet, Kind, Place, Places, Scroll};

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
use alloc::{vec, vec::Vec};
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
use core::ffi::c_void;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
use core::sync::atomic::{AtomicI32, AtomicIsize, AtomicU32, AtomicU64, AtomicUsize};

// Verified Scarlett 1.0.2.1 RVAs.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const ACTION_HASH_TABLE: usize = 0x0619_1240;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const PAD_ONE: usize = 0x0AB7_78D0;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const LOCAL_PLAYER: usize = 0x0AB5_6E38;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const VEHICLE_OF_PED: usize = 0x04DD_7510;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const DRIVER_OF_VEHICLE: usize = 0x04EB_3750;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const GAMEPLAY_PAD_OF_PED: usize = 0x0507_18B0;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const RESOLVE_ACTION: usize = 0x0501_BDD0;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const PED_WEAPONS: usize = 0x04F3_A1D0;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const READ_HAND_WEAPON: usize = 0x00C1_7400;

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const WRITE_PAD_CONNECTED: u32 = 0x01BC_F170;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const WRITE_BUTTON: u32 = 0x0439_EEB0;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const WRITE_TRIGGER: u32 = 0x0439_EEF0;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const WRITE_LEFT_STICK: u32 = 0x001F_EC90;
/// Twin of `WRITE_LEFT_STICK` for the right stick `(device, x, y)`. Called from `0x007A_4689`, right
/// after the left-stick call, with the next two floats of the same input state.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const WRITE_RIGHT_STICK: u32 = 0x020C_D2B0;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const ACTION_ROW_READ: u32 = 0x04DB_8680;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const NATIVE_DIGITAL_PRESS: u32 = 0x007C_CB90;

// Sniper telescopic sight snapshot state.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const RENDER_SNAPSHOT_INDEX: usize = 0x0A21_0D14;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const RENDER_SNAPSHOTS: usize = 0x0918_8CD0;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const SNAPSHOT_STRIDE: usize = 0x11E50;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const SIGHT_FLAGS: usize = 0x11028;

// Weapon group hashes for armed vs melee/unarmed distinction.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const UNARMED: u32 = 0xA271_9263;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const GROUP_UNARMED: u32 = 0xA00F_C1E4;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const GROUP_MELEE: u32 = 0xD493_21D4;

// Verified baseline action IDs (anchors for table discovery + direct hooks).
const ID_SELECT_NEXT_WEAPON: usize = 0x024;
const ID_SELECT_PREV_WEAPON: usize = 0x025;
const ID_ENTER: usize = 0x032;
const ID_ATTACK: usize = 0x033;
const ID_AIM: usize = 0x034;
const ID_OPEN_WHEEL_MENU: usize = 0x04A;
const ID_QUICK_SWAP_WEAPON: usize = 0x04C;
const ID_PICKUP: usize = 0x04D;
const ID_SNIPER_ZOOM_IN: usize = 0x052;
const ID_SNIPER_ZOOM_OUT: usize = 0x053;
const ID_VEH_EXIT: usize = 0x0A9;
const ID_MELEE_ATTACK: usize = 0x135;
const ID_MAP: usize = 0x16A;
const ID_FRONTEND_DOWN: usize = 0x17C;
const ID_FRONTEND_UP: usize = 0x17D;
const ID_FRONTEND_ACCEPT: usize = 0x18C;
const ID_GAME_MENU_UP: usize = 0x1AD;
const ID_GAME_MENU_DOWN: usize = 0x1AE;
const ID_INTERACT_LOCKON: usize = 0x210;
// Verified via the static action-name hash table (`ACTION_HASH_TABLE[id] == joaat(name)`).
const ID_CELLPHONE_CANCEL: usize = 0x177;
const ID_PICKUP_CARRIABLE: usize = 0x24D;
const ID_PICKUP_CARRIABLE2: usize = 0x24E;
const ID_PICKUP_CARRIABLE_FROM_PARENT: usize = 0x250;
/// Number of entries in the static action-name hash table (`ACTION_HASH_TABLE`).
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const ACTION_TABLE_LEN: usize = 0x35C;

/// HUD prompt list (the RAGE UI-prompt display list, bottom-right prompts).
///
/// `*(PROMPT_HUD)` is the prompt HUD singleton (returned by `sub_1406FAEB0`). Its display list
/// (`atArray<Entry>`) sits at `+0x48`: count `u32` at `+0x64`, data pointer at `+0x68`. Each entry
/// is `0x2F8` bytes: label text at `+0x000` (512 bytes), glyph string (`INPUTHC_0x<hash>,...`) at
/// `+0x200` (64 bytes), action list (`u16 index, u8 scheme, u8 pad` x count) at `+0x2C0`, action
/// count `i32` at `+0x2D8`, owner `i32` at `+0x2EC` (`-1` = dead), submitted-this-frame flag at
/// `+0x2F2`, dirty bits at `+0x2F5` (`1` label, `2` glyph, `4` secondary text). The game drops
/// entries whose owner is `-1` or whose flag is clear (`sub_1406FAEC0`, `sub_1422B04C0`).
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub(crate) mod hud {
    pub const PROMPT_HUD: usize = 0x078A_EEE0;
    pub const LIST_COUNT: usize = 0x64;
    pub const LIST_DATA: usize = 0x68;
    pub const ENTRY_SIZE: usize = 0x2F8;
    pub const ENTRY_LABEL: usize = 0x000;
    pub const ENTRY_LABEL_CAP: usize = 0x200;
    pub const ENTRY_GLYPHS: usize = 0x200;
    pub const ENTRY_ACTIONS: usize = 0x2C0;
    pub const ENTRY_ACTION_COUNT: usize = 0x2D8;
    pub const ENTRY_OWNER: usize = 0x2EC;
    pub const ENTRY_SUBMITTED: usize = 0x2F2;
    pub const ENTRY_DIRTY: usize = 0x2F5;
    pub const MAX_ENTRIES: u32 = 64;
    pub const MAX_ACTIONS: i32 = 6;
}

/// One 48-byte `CControl` action row (`row[1]` = current f32, `row[3]` = previous f32).
type ActionRow = [u32; 12];

/// Semantic actions we route from Keyboard & Mouse into `CControl`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(usize)]
enum SemAction {
    // Combat / Mouse
    Attack = 0,
    Aim,
    MeleeAttack,
    MeleeBlock,
    MeleeGrapple,
    InteractLockon,
    AccurateAim,
    SwitchShoulder,
    QuickSwapWeapon,
    SniperZoomIn,
    SniperZoomOut,
    SelectNextWeapon,
    SelectPrevWeapon,
    // On-foot / Swimming / Parachute
    Jump,
    Sprint,
    Duck,
    Dive,
    Cover,
    OpenWheelMenu,
    LookBehind,
    Context,
    Enter,
    Pickup,
    ParachuteDeploy,
    ParachuteDetach,
    ParachuteBrakeLeft,
    ParachuteBrakeRight,
    // Vehicle / Bicycle
    VehAccelerate,
    VehBrake,
    VehHandbrake,
    VehExit,
    VehAim,
    VehAttack,
    VehAttack2,
    VehHorn,
    VehHeadlight,
    VehDuck,
    VehLookBehind,
    VehIndicatorLeft,
    VehIndicatorRight,
    VehPushbikeSprint,
    VehPushbikeFrontBrake,
    // Global / Menus
    Map,
    Phone,
    RadioWheel,
    HudSpecial,
    Detonate,
    PartnerMenu,
    FrontendPause,
    FrontendAccept,
    FrontendCancel,
    FrontendUp,
    FrontendDown,
    FrontendLeft,
    FrontendRight,
    GameMenuUp,
    GameMenuDown,
    // As a passenger
    VehPassengerAim,
    VehPassengerAttack,
}

const ACTION_COUNT: usize = 59;
const _: () = assert!(SemAction::VehPassengerAttack as usize + 1 == ACTION_COUNT);

impl SemAction {
    const fn bit(self) -> u64 {
        1u64 << (self as usize)
    }

    const fn all() -> [SemAction; ACTION_COUNT] {
        use SemAction::*;
        [
            Attack,
            Aim,
            MeleeAttack,
            MeleeBlock,
            MeleeGrapple,
            InteractLockon,
            AccurateAim,
            SwitchShoulder,
            QuickSwapWeapon,
            SniperZoomIn,
            SniperZoomOut,
            SelectNextWeapon,
            SelectPrevWeapon,
            Jump,
            Sprint,
            Duck,
            Dive,
            Cover,
            OpenWheelMenu,
            LookBehind,
            Context,
            Enter,
            Pickup,
            ParachuteDeploy,
            ParachuteDetach,
            ParachuteBrakeLeft,
            ParachuteBrakeRight,
            VehAccelerate,
            VehBrake,
            VehHandbrake,
            VehExit,
            VehAim,
            VehAttack,
            VehAttack2,
            VehHorn,
            VehHeadlight,
            VehDuck,
            VehLookBehind,
            VehIndicatorLeft,
            VehIndicatorRight,
            VehPushbikeSprint,
            VehPushbikeFrontBrake,
            Map,
            Phone,
            RadioWheel,
            HudSpecial,
            Detonate,
            PartnerMenu,
            FrontendPause,
            FrontendAccept,
            FrontendCancel,
            FrontendUp,
            FrontendDown,
            FrontendLeft,
            FrontendRight,
            GameMenuUp,
            GameMenuDown,
            VehPassengerAim,
            VehPassengerAttack,
        ]
    }

    /// Candidate RAGE `INPUT_*` names to resolve in the title's action hash table.
    const fn names(self) -> &'static [&'static str] {
        use SemAction::*;
        match self {
            Attack => &["INPUT_ATTACK"],
            Aim => &["INPUT_AIM"],
            MeleeAttack => &["INPUT_MELEE_ATTACK", "INPUT_MELEE_ATTACK_LIGHT"],
            MeleeBlock => &["INPUT_MELEE_BLOCK"],
            MeleeGrapple => &["INPUT_MELEE_GRAPPLE", "INPUT_MELEE_ATTACK_ALTERNATE"],
            InteractLockon => &["INPUT_INTERACT_LOCKON"],
            AccurateAim => &["INPUT_ACCURATE_AIM"],
            SwitchShoulder => &["INPUT_AIM_SWITCH_SHOULDER", "INPUT_SWITCH_SHOULDER"],
            QuickSwapWeapon => &["INPUT_QUICK_SWAP_WEAPON"],
            SniperZoomIn => &["INPUT_SNIPER_ZOOM_IN", "INPUT_SNIPER_ZOOM_IN_SECONDARY"],
            SniperZoomOut => &["INPUT_SNIPER_ZOOM_OUT", "INPUT_SNIPER_ZOOM_OUT_SECONDARY"],
            SelectNextWeapon => &["INPUT_SELECT_NEXT_WEAPON", "INPUT_NEXT_WEAPON"],
            SelectPrevWeapon => &["INPUT_SELECT_PREV_WEAPON", "INPUT_PREV_WEAPON"],
            Jump => &["INPUT_JUMP"],
            Sprint => &["INPUT_SPRINT"],
            Duck => &["INPUT_DUCK"],
            Dive => &["INPUT_DIVE"],
            Cover => &["INPUT_COVER"],
            OpenWheelMenu => &["INPUT_OPEN_WHEEL_MENU", "INPUT_SELECT_WEAPON"],
            LookBehind => &["INPUT_LOOK_BEHIND"],
            Context => &["INPUT_CONTEXT"],
            Enter => &["INPUT_ENTER"],
            Pickup => &["INPUT_PICKUP"],
            ParachuteDeploy => &["INPUT_PARACHUTE_DEPLOY"],
            ParachuteDetach => &["INPUT_PARACHUTE_DETACH"],
            ParachuteBrakeLeft => &["INPUT_PARACHUTE_BRAKE_LEFT"],
            ParachuteBrakeRight => &["INPUT_PARACHUTE_BRAKE_RIGHT"],
            VehAccelerate => &["INPUT_VEH_ACCELERATE"],
            VehBrake => &["INPUT_VEH_BRAKE"],
            VehHandbrake => &["INPUT_VEH_HANDBRAKE"],
            VehExit => &["INPUT_VEH_EXIT"],
            VehAim => &["INPUT_VEH_AIM"],
            VehAttack => &["INPUT_VEH_ATTACK"],
            VehAttack2 => &["INPUT_VEH_ATTACK2"],
            VehHorn => &["INPUT_VEH_HORN"],
            VehHeadlight => &["INPUT_VEH_HEADLIGHT"],
            VehDuck => &["INPUT_VEH_DUCK"],
            VehLookBehind => &["INPUT_VEH_LOOK_BEHIND"],
            VehIndicatorLeft => &["INPUT_VEH_INDICATOR_LEFT"],
            VehIndicatorRight => &["INPUT_VEH_INDICATOR_RIGHT"],
            VehPushbikeSprint => &["INPUT_VEH_PUSHBIKE_SPRINT"],
            VehPushbikeFrontBrake => &["INPUT_VEH_PUSHBIKE_FRONT_BRAKE"],
            Map => &["INPUT_MAP"],
            Phone => &["INPUT_PHONE"],
            RadioWheel => &["INPUT_VEH_RADIO_WHEEL"],
            HudSpecial => &["INPUT_HUD_SPECIAL", "INPUT_MULTIPLAYER_INFO"],
            Detonate => &["INPUT_DETONATE"],
            PartnerMenu => &["INPUT_CHARACTER_WHEEL", "INPUT_SELECT_CHARACTER_MICHAEL"],
            FrontendPause => &["INPUT_FRONTEND_PAUSE", "INPUT_FRONTEND_PAUSE_ALTERNATE"],
            FrontendAccept => &["INPUT_FRONTEND_ACCEPT"],
            FrontendCancel => &["INPUT_FRONTEND_CANCEL"],
            FrontendUp => &["INPUT_FRONTEND_UP"],
            FrontendDown => &["INPUT_FRONTEND_DOWN"],
            FrontendLeft => &["INPUT_FRONTEND_LEFT"],
            FrontendRight => &["INPUT_FRONTEND_RIGHT"],
            GameMenuUp => &["INPUT_GAME_MENU_UP"],
            GameMenuDown => &["INPUT_GAME_MENU_DOWN"],
            VehPassengerAim => &["INPUT_VEH_PASSENGER_AIM"],
            VehPassengerAttack => &["INPUT_VEH_PASSENGER_ATTACK"],
        }
    }

    /// Known verified Scarlett 1.0.2.1 fallback IDs (even before table scan).
    const fn known_id(self) -> Option<usize> {
        use SemAction::*;
        match self {
            Attack => Some(ID_ATTACK),
            Aim => Some(ID_AIM),
            MeleeAttack => Some(ID_MELEE_ATTACK),
            InteractLockon => Some(ID_INTERACT_LOCKON),
            QuickSwapWeapon => Some(ID_QUICK_SWAP_WEAPON),
            SniperZoomIn => Some(ID_SNIPER_ZOOM_IN),
            SniperZoomOut => Some(ID_SNIPER_ZOOM_OUT),
            SelectNextWeapon => Some(ID_SELECT_NEXT_WEAPON),
            SelectPrevWeapon => Some(ID_SELECT_PREV_WEAPON),
            OpenWheelMenu => Some(ID_OPEN_WHEEL_MENU),
            Enter => Some(ID_ENTER),
            Pickup => Some(ID_PICKUP),
            VehExit => Some(ID_VEH_EXIT),
            Map => Some(ID_MAP),
            FrontendAccept => Some(ID_FRONTEND_ACCEPT),
            FrontendUp => Some(ID_FRONTEND_UP),
            FrontendDown => Some(ID_FRONTEND_DOWN),
            GameMenuUp => Some(ID_GAME_MENU_UP),
            GameMenuDown => Some(ID_GAME_MENU_DOWN),
            _ => None,
        }
    }
}

/// Which of the 3 GTA VI Keyboard & Mouse layouts is active.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Layout {
    #[default]
    Default,
    Classic,
    LeftHanded,
}

impl Layout {
    pub fn parse(s: &str) -> Self {
        let trimmed = s.trim();
        if trimmed.eq_ignore_ascii_case("classic") {
            Self::Classic
        } else if trimmed.eq_ignore_ascii_case("left")
            || trimmed.eq_ignore_ascii_case("left-handed")
            || trimmed.eq_ignore_ascii_case("lefthanded")
            || trimmed.eq_ignore_ascii_case("lh")
        {
            Self::LeftHanded
        } else {
            Self::Default
        }
    }

    fn encode(self) -> u8 {
        match self {
            Self::Default => 1,
            Self::Classic => 2,
            Self::LeftHanded => 3,
        }
    }

    fn decode(v: u8) -> Self {
        match v {
            2 => Self::Classic,
            3 => Self::LeftHanded,
            _ => Self::Default,
        }
    }
}

/// A bindable keyboard key, mouse button, mouse wheel direction, or `None` (unbound).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum Bind {
    #[default]
    None = 0,
    // Letters A-Z
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    // Top-row digits 0-9
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    // Function keys F1-F12
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    // Numpad 0-9
    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    // Modifiers & special keys
    Space,
    Shift,
    LShift,
    RShift,
    Ctrl,
    LCtrl,
    RCtrl,
    Alt,
    LAlt,
    RAlt,
    Tab,
    Enter,
    Esc,
    Backspace,
    Up,
    Down,
    Left,
    Right,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    CapsLock,
    // Punctuation
    Comma,
    Period,
    Slash,
    Semicolon,
    Quote,
    LBracket,
    RBracket,
    Minus,
    Equal,
    Grave,
    Backslash,
    // Mouse
    Lmb,
    Rmb,
    Mmb,
    XButton1,
    XButton2,
    WheelUp,
    WheelDown,
}

impl Bind {
    /// Parses a binding name (case-insensitive) into a [`Bind`].
    pub fn parse(s: &str) -> Option<Self> {
        let t = s.trim();
        if t.is_empty() {
            return None;
        }
        // Single ASCII character fast path.
        if t.len() == 1 {
            let b = t.as_bytes()[0].to_ascii_uppercase();
            return match b {
                b'A' => Some(Self::A),
                b'B' => Some(Self::B),
                b'C' => Some(Self::C),
                b'D' => Some(Self::D),
                b'E' => Some(Self::E),
                b'F' => Some(Self::F),
                b'G' => Some(Self::G),
                b'H' => Some(Self::H),
                b'I' => Some(Self::I),
                b'J' => Some(Self::J),
                b'K' => Some(Self::K),
                b'L' => Some(Self::L),
                b'M' => Some(Self::M),
                b'N' => Some(Self::N),
                b'O' => Some(Self::O),
                b'P' => Some(Self::P),
                b'Q' => Some(Self::Q),
                b'R' => Some(Self::R),
                b'S' => Some(Self::S),
                b'T' => Some(Self::T),
                b'U' => Some(Self::U),
                b'V' => Some(Self::V),
                b'W' => Some(Self::W),
                b'X' => Some(Self::X),
                b'Y' => Some(Self::Y),
                b'Z' => Some(Self::Z),
                b'0' => Some(Self::Digit0),
                b'1' => Some(Self::Digit1),
                b'2' => Some(Self::Digit2),
                b'3' => Some(Self::Digit3),
                b'4' => Some(Self::Digit4),
                b'5' => Some(Self::Digit5),
                b'6' => Some(Self::Digit6),
                b'7' => Some(Self::Digit7),
                b'8' => Some(Self::Digit8),
                b'9' => Some(Self::Digit9),
                b',' => Some(Self::Comma),
                b'.' => Some(Self::Period),
                b'/' => Some(Self::Slash),
                b';' => Some(Self::Semicolon),
                b'\'' => Some(Self::Quote),
                b'[' => Some(Self::LBracket),
                b']' => Some(Self::RBracket),
                b'-' => Some(Self::Minus),
                b'=' => Some(Self::Equal),
                b'`' => Some(Self::Grave),
                b'\\' => Some(Self::Backslash),
                _ => None,
            };
        }

        // Normalize into a small stack buffer (lowercase, no spaces/underscores/hyphens).
        let mut buf = [0u8; 24];
        let mut n = 0usize;
        for &b in t.as_bytes() {
            if matches!(b, b' ' | b'_' | b'-') {
                continue;
            }
            if n >= buf.len() {
                return None;
            }
            buf[n] = b.to_ascii_lowercase();
            n += 1;
        }
        let norm = core::str::from_utf8(&buf[..n]).ok()?;

        match norm {
            "none" | "unbound" | "disabled" => Some(Self::None),
            // Function keys
            "f1" => Some(Self::F1),
            "f2" => Some(Self::F2),
            "f3" => Some(Self::F3),
            "f4" => Some(Self::F4),
            "f5" => Some(Self::F5),
            "f6" => Some(Self::F6),
            "f7" => Some(Self::F7),
            "f8" => Some(Self::F8),
            "f9" => Some(Self::F9),
            "f10" => Some(Self::F10),
            "f11" => Some(Self::F11),
            "f12" => Some(Self::F12),
            // Numpad
            "num0" | "numpad0" => Some(Self::Numpad0),
            "num1" | "numpad1" => Some(Self::Numpad1),
            "num2" | "numpad2" => Some(Self::Numpad2),
            "num3" | "numpad3" => Some(Self::Numpad3),
            "num4" | "numpad4" => Some(Self::Numpad4),
            "num5" | "numpad5" => Some(Self::Numpad5),
            "num6" | "numpad6" => Some(Self::Numpad6),
            "num7" | "numpad7" => Some(Self::Numpad7),
            "num8" | "numpad8" => Some(Self::Numpad8),
            "num9" | "numpad9" => Some(Self::Numpad9),
            // Digits
            "digit0" => Some(Self::Digit0),
            "digit1" => Some(Self::Digit1),
            "digit2" => Some(Self::Digit2),
            "digit3" => Some(Self::Digit3),
            "digit4" => Some(Self::Digit4),
            "digit5" => Some(Self::Digit5),
            "digit6" => Some(Self::Digit6),
            "digit7" => Some(Self::Digit7),
            "digit8" => Some(Self::Digit8),
            "digit9" => Some(Self::Digit9),
            // Modifiers & special
            "space" | "spacebar" => Some(Self::Space),
            "shift" => Some(Self::Shift),
            "lshift" | "leftshift" | "shiftleft" => Some(Self::LShift),
            "rshift" | "rightshift" | "shiftright" => Some(Self::RShift),
            "ctrl" | "control" => Some(Self::Ctrl),
            "lctrl" | "leftctrl" | "controlleft" | "leftcontrol" => Some(Self::LCtrl),
            "rctrl" | "rightctrl" | "controlright" | "rightcontrol" => Some(Self::RCtrl),
            "alt" => Some(Self::Alt),
            "lalt" | "leftalt" | "altleft" => Some(Self::LAlt),
            "ralt" | "rightalt" | "altright" => Some(Self::RAlt),
            "tab" => Some(Self::Tab),
            "enter" | "return" => Some(Self::Enter),
            "esc" | "escape" => Some(Self::Esc),
            "backspace" | "bksp" => Some(Self::Backspace),
            "up" | "arrowup" => Some(Self::Up),
            "down" | "arrowdown" => Some(Self::Down),
            "left" | "arrowleft" => Some(Self::Left),
            "right" | "arrowright" => Some(Self::Right),
            "insert" | "ins" => Some(Self::Insert),
            "delete" | "del" => Some(Self::Delete),
            "home" => Some(Self::Home),
            "end" => Some(Self::End),
            "pageup" | "pgup" => Some(Self::PageUp),
            "pagedown" | "pgdn" => Some(Self::PageDown),
            "capslock" | "caps" => Some(Self::CapsLock),
            // Punctuation names
            "comma" => Some(Self::Comma),
            "period" | "dot" => Some(Self::Period),
            "slash" => Some(Self::Slash),
            "semicolon" => Some(Self::Semicolon),
            "quote" | "apostrophe" => Some(Self::Quote),
            "lbracket" | "bracketleft" => Some(Self::LBracket),
            "rbracket" | "bracketright" => Some(Self::RBracket),
            "minus" => Some(Self::Minus),
            "equal" | "equals" => Some(Self::Equal),
            "grave" | "backquote" | "tilde" => Some(Self::Grave),
            "backslash" => Some(Self::Backslash),
            // Mouse
            "lmb" | "mouse1" | "mouseleft" | "leftmouse" | "mb1" => Some(Self::Lmb),
            "rmb" | "mouse2" | "mouseright" | "rightmouse" | "mb2" => Some(Self::Rmb),
            "mmb" | "mouse3" | "mousemiddle" | "middlemouse" | "mb3" => Some(Self::Mmb),
            "xbutton1" | "mouse4" | "x1" | "mb4" => Some(Self::XButton1),
            "xbutton2" | "mouse5" | "x2" | "mb5" => Some(Self::XButton2),
            "wheelup" | "scrollup" | "mwheelup" => Some(Self::WheelUp),
            "wheeldown" | "scrolldown" | "mwheeldown" => Some(Self::WheelDown),
            _ => None,
        }
    }

    /// Short human-readable label for on-screen prompts (e.g. `"LMB"`, `"Space"`, `"Shift"`).
    pub const fn display_label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
            Self::E => "E",
            Self::F => "F",
            Self::G => "G",
            Self::H => "H",
            Self::I => "I",
            Self::J => "J",
            Self::K => "K",
            Self::L => "L",
            Self::M => "M",
            Self::N => "N",
            Self::O => "O",
            Self::P => "P",
            Self::Q => "Q",
            Self::R => "R",
            Self::S => "S",
            Self::T => "T",
            Self::U => "U",
            Self::V => "V",
            Self::W => "W",
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::Digit0 => "0",
            Self::Digit1 => "1",
            Self::Digit2 => "2",
            Self::Digit3 => "3",
            Self::Digit4 => "4",
            Self::Digit5 => "5",
            Self::Digit6 => "6",
            Self::Digit7 => "7",
            Self::Digit8 => "8",
            Self::Digit9 => "9",
            Self::F1 => "F1",
            Self::F2 => "F2",
            Self::F3 => "F3",
            Self::F4 => "F4",
            Self::F5 => "F5",
            Self::F6 => "F6",
            Self::F7 => "F7",
            Self::F8 => "F8",
            Self::F9 => "F9",
            Self::F10 => "F10",
            Self::F11 => "F11",
            Self::F12 => "F12",
            Self::Numpad0 => "Num0",
            Self::Numpad1 => "Num1",
            Self::Numpad2 => "Num2",
            Self::Numpad3 => "Num3",
            Self::Numpad4 => "Num4",
            Self::Numpad5 => "Num5",
            Self::Numpad6 => "Num6",
            Self::Numpad7 => "Num7",
            Self::Numpad8 => "Num8",
            Self::Numpad9 => "Num9",
            Self::Space => "Space",
            Self::Shift => "Shift",
            Self::LShift => "LShift",
            Self::RShift => "RShift",
            Self::Ctrl => "Ctrl",
            Self::LCtrl => "LCtrl",
            Self::RCtrl => "RCtrl",
            Self::Alt => "Alt",
            Self::LAlt => "LAlt",
            Self::RAlt => "RAlt",
            Self::Tab => "Tab",
            Self::Enter => "Enter",
            Self::Esc => "Esc",
            Self::Backspace => "Backspace",
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Insert => "Insert",
            Self::Delete => "Delete",
            Self::Home => "Home",
            Self::End => "End",
            Self::PageUp => "PageUp",
            Self::PageDown => "PageDown",
            Self::CapsLock => "CapsLock",
            Self::Comma => ",",
            Self::Period => ".",
            Self::Slash => "/",
            Self::Semicolon => ";",
            Self::Quote => "'",
            Self::LBracket => "[",
            Self::RBracket => "]",
            Self::Minus => "-",
            Self::Equal => "=",
            Self::Grave => "`",
            Self::Backslash => "\\",
            Self::Lmb => "LMB",
            Self::Rmb => "RMB",
            Self::Mmb => "MMB",
            Self::XButton1 => "Mouse4",
            Self::XButton2 => "Mouse5",
            Self::WheelUp => "Scroll Up",
            Self::WheelDown => "Scroll Down",
        }
    }

    /// Returns `Some(label)` if bound, or `None` if `Bind::None`.
    pub const fn label(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            _ => Some(self.display_label()),
        }
    }

    /// Win32 virtual-key code(s) associated with this binding (empty for `None` and wheel).
    pub const fn vks(self) -> &'static [u8] {
        match self {
            Self::None | Self::WheelUp | Self::WheelDown => &[],
            Self::A => b"A",
            Self::B => b"B",
            Self::C => b"C",
            Self::D => b"D",
            Self::E => b"E",
            Self::F => b"F",
            Self::G => b"G",
            Self::H => b"H",
            Self::I => b"I",
            Self::J => b"J",
            Self::K => b"K",
            Self::L => b"L",
            Self::M => b"M",
            Self::N => b"N",
            Self::O => b"O",
            Self::P => b"P",
            Self::Q => b"Q",
            Self::R => b"R",
            Self::S => b"S",
            Self::T => b"T",
            Self::U => b"U",
            Self::V => b"V",
            Self::W => b"W",
            Self::X => b"X",
            Self::Y => b"Y",
            Self::Z => b"Z",
            Self::Digit0 => b"0",
            Self::Digit1 => b"1",
            Self::Digit2 => b"2",
            Self::Digit3 => b"3",
            Self::Digit4 => b"4",
            Self::Digit5 => b"5",
            Self::Digit6 => b"6",
            Self::Digit7 => b"7",
            Self::Digit8 => b"8",
            Self::Digit9 => b"9",
            Self::F1 => &[0x70],
            Self::F2 => &[0x71],
            Self::F3 => &[0x72],
            Self::F4 => &[0x73],
            Self::F5 => &[0x74],
            Self::F6 => &[0x75],
            Self::F7 => &[0x76],
            Self::F8 => &[0x77],
            Self::F9 => &[0x78],
            Self::F10 => &[0x79],
            Self::F11 => &[0x7A],
            Self::F12 => &[0x7B],
            Self::Numpad0 => &[0x60],
            Self::Numpad1 => &[0x61],
            Self::Numpad2 => &[0x62],
            Self::Numpad3 => &[0x63],
            Self::Numpad4 => &[0x64],
            Self::Numpad5 => &[0x65],
            Self::Numpad6 => &[0x66],
            Self::Numpad7 => &[0x67],
            Self::Numpad8 => &[0x68],
            Self::Numpad9 => &[0x69],
            Self::Space => &[0x20],
            Self::Shift => &[0xA0, 0xA1],
            Self::LShift => &[0xA0],
            Self::RShift => &[0xA1],
            Self::Ctrl => &[0xA2, 0xA3],
            Self::LCtrl => &[0xA2],
            Self::RCtrl => &[0xA3],
            Self::Alt => &[0xA4, 0xA5],
            Self::LAlt => &[0xA4],
            Self::RAlt => &[0xA5],
            Self::Tab => &[0x09],
            Self::Enter => &[0x0D],
            Self::Esc => &[0x1B],
            Self::Backspace => &[0x08],
            Self::Up => &[0x26],
            Self::Down => &[0x28],
            Self::Left => &[0x25],
            Self::Right => &[0x27],
            Self::Insert => &[0x2D],
            Self::Delete => &[0x2E],
            Self::Home => &[0x24],
            Self::End => &[0x23],
            Self::PageUp => &[0x21],
            Self::PageDown => &[0x22],
            Self::CapsLock => &[0x14],
            Self::Comma => &[0xBC],
            Self::Period => &[0xBE],
            Self::Slash => &[0xBF],
            Self::Semicolon => &[0xBA],
            Self::Quote => &[0xDE],
            Self::LBracket => &[0xDB],
            Self::RBracket => &[0xDD],
            Self::Minus => &[0xBD],
            Self::Equal => &[0xBB],
            Self::Grave => &[0xC0],
            Self::Backslash => &[0xDC],
            Self::Lmb => &[0x01],
            Self::Rmb => &[0x02],
            Self::Mmb => &[0x04],
            Self::XButton1 => &[0x05],
            Self::XButton2 => &[0x06],
        }
    }
}

/// Complete customizable key-binding configuration across all gameplay contexts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KeyBindings {
    /// Active base layout preset (used for a few layout-specific behaviors like LeftHanded parachute brakes).
    pub layout: Layout,
    // Movement
    pub move_forward: Bind,
    pub move_back: Bind,
    pub move_left: Bind,
    pub move_right: Bind,
    // On-Foot & Combat
    pub shoot: Bind,
    pub aim: Bind,
    pub jump: Bind,
    pub sprint: Bind,
    pub crouch: Bind,
    pub dive: Bind,
    pub reload: Bind,
    pub cover: Bind,
    pub weapon_wheel: Bind,
    pub interact: Bind,
    pub enter_vehicle: Bind,
    pub melee_attack: Bind,
    pub melee_block: Bind,
    pub look_behind: Bind,
    pub special: Bind,
    pub switch_shoulder: Bind,
    pub sniper_zoom_in: Bind,
    pub sniper_zoom_out: Bind,
    // Vehicle
    pub veh_accel: Bind,
    pub veh_brake: Bind,
    pub veh_steer_left: Bind,
    pub veh_steer_right: Bind,
    pub veh_handbrake: Bind,
    pub veh_shoot: Bind,
    pub veh_aim: Bind,
    pub veh_weapon_cycle: Bind,
    pub veh_melee: Bind,
    pub veh_horn: Bind,
    pub veh_headlights: Bind,
    pub veh_look_behind: Bind,
    pub veh_radio_next: Bind,
    pub veh_radio_prev: Bind,
    pub veh_cinematic: Bind,
    pub veh_indicator_left: Bind,
    pub veh_indicator_right: Bind,
    /// The left stick's up and down: stoppies and wheelies on bikes.
    pub veh_lean_forward: Bind,
    pub veh_lean_back: Bind,
    /// Hide from the cops (hold Xbox B).
    pub veh_duck: Bind,
    // Planes and helicopters. Shooting, the radio and looking behind are the vehicle keys above.
    /// The throttle; helicopters go up and down with it.
    pub fly_up: Bind,
    pub fly_down: Bind,
    /// The rudder (Xbox X / B in GTA VI, the bumpers in GTA V).
    pub fly_left: Bind,
    pub fly_right: Bind,
    /// The left stick.
    pub fly_nose_down: Bind,
    pub fly_nose_up: Bind,
    pub fly_roll_left: Bind,
    pub fly_roll_right: Bind,
    pub fly_gear: Bind,
    /// While it is held the mouse flies instead of looking around, or the other way round.
    pub fly_mouse: Bind,
    // Global & Phone
    pub pause: Bind,
    pub map: Bind,
    pub camera_switch: Bind,
    pub phone_open: Bind,
    pub phone_up: Bind,
    pub phone_down: Bind,
    pub phone_left: Bind,
    pub phone_right: Bind,
    pub phone_accept: Bind,
    pub phone_back: Bind,
    pub menu_select: Bind,
    pub menu_back: Bind,
    /// Front-end menu Xbox X / Y / LB / RB / L3 / R3 (pause-menu footer, map, tabs, profile).
    pub menu_x: Bind,
    pub menu_y: Bind,
    pub menu_tab_left: Bind,
    pub menu_tab_right: Bind,
    pub menu_lstick: Bind,
    pub menu_rstick: Bind,
    pub character_wheel: Bind,
    pub detonate: Bind,
    pub partner_menu: Bind,
    pub objective: Bind,
}

impl KeyBindings {
    /// Returns the built-in preset defaults for `layout`.
    pub const fn for_layout(layout: Layout) -> Self {
        match layout {
            Layout::Default => Self {
                layout,
                move_forward: Bind::W,
                move_back: Bind::S,
                move_left: Bind::A,
                move_right: Bind::D,
                shoot: Bind::Lmb,
                aim: Bind::Rmb,
                jump: Bind::Space,
                sprint: Bind::Shift,
                crouch: Bind::C,
                dive: Bind::Ctrl,
                reload: Bind::R,
                cover: Bind::Q,
                weapon_wheel: Bind::Tab,
                interact: Bind::E,
                enter_vehicle: Bind::F,
                melee_attack: Bind::V,
                melee_block: Bind::Rmb,
                look_behind: Bind::Mmb,
                special: Bind::G,
                switch_shoulder: Bind::LAlt,
                sniper_zoom_in: Bind::WheelUp,
                sniper_zoom_out: Bind::WheelDown,
                veh_accel: Bind::W,
                veh_brake: Bind::S,
                veh_steer_left: Bind::A,
                veh_steer_right: Bind::D,
                veh_handbrake: Bind::Space,
                veh_shoot: Bind::Lmb,
                veh_aim: Bind::Rmb,
                veh_weapon_cycle: Bind::Tab,
                veh_melee: Bind::V,
                veh_horn: Bind::E,
                veh_headlights: Bind::H,
                veh_look_behind: Bind::C,
                veh_radio_next: Bind::Z,
                veh_radio_prev: Bind::None,
                veh_cinematic: Bind::None,
                veh_indicator_left: Bind::Comma,
                veh_indicator_right: Bind::Period,
                veh_lean_forward: Bind::Shift,
                veh_lean_back: Bind::Ctrl,
                veh_duck: Bind::None,
                fly_up: Bind::W,
                fly_down: Bind::S,
                fly_left: Bind::A,
                fly_right: Bind::D,
                fly_nose_down: Bind::Numpad8,
                fly_nose_up: Bind::Numpad5,
                fly_roll_left: Bind::Numpad4,
                fly_roll_right: Bind::Numpad6,
                fly_gear: Bind::G,
                fly_mouse: Bind::Shift,
                pause: Bind::Esc,
                map: Bind::M,
                camera_switch: Bind::M,
                phone_open: Bind::T,
                phone_up: Bind::Up,
                phone_down: Bind::Down,
                phone_left: Bind::Left,
                phone_right: Bind::Right,
                phone_accept: Bind::Enter,
                phone_back: Bind::Backspace,
                menu_select: Bind::Enter,
                menu_back: Bind::Backspace,
                menu_x: Bind::R,
                menu_y: Bind::F,
                menu_tab_left: Bind::Q,
                menu_tab_right: Bind::E,
                menu_lstick: Bind::C,
                menu_rstick: Bind::V,
                character_wheel: Bind::N,
                detonate: Bind::None,
                partner_menu: Bind::None,
                objective: Bind::None,
            },
            Layout::Classic => Self {
                layout,
                crouch: Bind::Ctrl,
                melee_attack: Bind::R,
                melee_block: Bind::Space,
                veh_melee: Bind::R,
                ..Self::for_layout(Layout::Default)
            },
            Layout::LeftHanded => Self {
                layout,
                move_forward: Bind::Up,
                move_back: Bind::Down,
                move_left: Bind::Left,
                move_right: Bind::Right,
                shoot: Bind::Rmb,
                aim: Bind::Lmb,
                sprint: Bind::RShift,
                crouch: Bind::RCtrl,
                dive: Bind::RCtrl,
                cover: Bind::RAlt,
                weapon_wheel: Bind::Backspace,
                melee_attack: Bind::Enter,
                melee_block: Bind::Lmb,
                veh_accel: Bind::Up,
                veh_brake: Bind::Down,
                veh_steer_left: Bind::Left,
                veh_steer_right: Bind::Right,
                veh_shoot: Bind::Rmb,
                veh_aim: Bind::Lmb,
                veh_weapon_cycle: Bind::Backspace,
                veh_melee: Bind::Enter,
                veh_horn: Bind::RShift,
                veh_headlights: Bind::RAlt,
                veh_look_behind: Bind::Numpad0,
                veh_lean_forward: Bind::None,
                veh_lean_back: Bind::None,
                fly_up: Bind::Up,
                fly_down: Bind::Down,
                fly_left: Bind::Left,
                fly_right: Bind::Right,
                fly_mouse: Bind::RShift,
                phone_up: Bind::None,
                phone_down: Bind::None,
                phone_left: Bind::None,
                phone_right: Bind::None,
                phone_accept: Bind::None,
                phone_back: Bind::None,
                ..Self::for_layout(Layout::Default)
            },
        }
    }

    /// Applies any `bind_*` overrides from `[mod]` settings.
    pub fn apply_settings<'a, F>(&mut self, get: F)
    where
        F: Fn(&str) -> Option<&'a str>,
    {
        macro_rules! load {
            ($key:literal, $field:ident) => {
                if let Some(raw) = get($key) {
                    if let Some(b) = Bind::parse(raw) {
                        self.$field = b;
                    }
                }
            };
        }
        // Movement
        load!("bind_move_forward", move_forward);
        load!("bind_move_back", move_back);
        load!("bind_move_left", move_left);
        load!("bind_move_right", move_right);
        // On-Foot & Combat
        load!("bind_shoot", shoot);
        load!("bind_aim", aim);
        load!("bind_jump", jump);
        load!("bind_sprint", sprint);
        load!("bind_crouch", crouch);
        load!("bind_dive", dive);
        load!("bind_reload", reload);
        load!("bind_cover", cover);
        load!("bind_weapon_wheel", weapon_wheel);
        load!("bind_interact", interact);
        load!("bind_enter_vehicle", enter_vehicle);
        load!("bind_melee_attack", melee_attack);
        load!("bind_melee_block", melee_block);
        load!("bind_look_behind", look_behind);
        load!("bind_special", special);
        load!("bind_switch_shoulder", switch_shoulder);
        load!("bind_sniper_zoom_in", sniper_zoom_in);
        load!("bind_sniper_zoom_out", sniper_zoom_out);
        // Vehicle
        load!("bind_veh_accel", veh_accel);
        load!("bind_veh_brake", veh_brake);
        load!("bind_veh_steer_left", veh_steer_left);
        load!("bind_veh_steer_right", veh_steer_right);
        load!("bind_veh_handbrake", veh_handbrake);
        load!("bind_veh_shoot", veh_shoot);
        load!("bind_veh_aim", veh_aim);
        load!("bind_veh_weapon_cycle", veh_weapon_cycle);
        load!("bind_veh_melee", veh_melee);
        load!("bind_veh_horn", veh_horn);
        load!("bind_veh_headlights", veh_headlights);
        load!("bind_veh_look_behind", veh_look_behind);
        load!("bind_veh_radio_next", veh_radio_next);
        load!("bind_veh_radio_prev", veh_radio_prev);
        load!("bind_veh_cinematic", veh_cinematic);
        load!("bind_veh_indicator_left", veh_indicator_left);
        load!("bind_veh_indicator_right", veh_indicator_right);
        load!("bind_veh_lean_forward", veh_lean_forward);
        load!("bind_veh_lean_back", veh_lean_back);
        // Global & Phone
        load!("bind_pause", pause);
        load!("bind_map", map);
        load!("bind_camera_switch", camera_switch);
        load!("bind_phone_open", phone_open);
        load!("bind_phone_up", phone_up);
        load!("bind_phone_down", phone_down);
        load!("bind_phone_left", phone_left);
        load!("bind_phone_right", phone_right);
        load!("bind_phone_accept", phone_accept);
        load!("bind_phone_back", phone_back);
        load!("bind_menu_select", menu_select);
        load!("bind_menu_back", menu_back);
        load!("bind_menu_x", menu_x);
        load!("bind_menu_y", menu_y);
        load!("bind_menu_tab_left", menu_tab_left);
        load!("bind_menu_tab_right", menu_tab_right);
        load!("bind_menu_lstick", menu_lstick);
        load!("bind_menu_rstick", menu_rstick);
        load!("bind_character_wheel", character_wheel);
        load!("bind_veh_duck", veh_duck);
        // Flying. These were vehicle keys before aircraft had keys of their own: the old names count
        // unless there is a new one, and unless they only say what was the default.
        load!("bind_veh_nose_down", fly_nose_down);
        load!("bind_veh_nose_up", fly_nose_up);
        load!("bind_veh_roll_left", fly_roll_left);
        load!("bind_veh_roll_right", fly_roll_right);
        for (old, was, field) in [
            ("bind_veh_yaw_left", Bind::Numpad7, &mut self.fly_left),
            ("bind_veh_yaw_right", Bind::Numpad9, &mut self.fly_right),
        ] {
            if let Some(b) = get(old).and_then(Bind::parse).filter(|&b| b != was) {
                *field = b;
            }
        }
        load!("bind_fly_up", fly_up);
        load!("bind_fly_down", fly_down);
        load!("bind_fly_left", fly_left);
        load!("bind_fly_right", fly_right);
        load!("bind_fly_nose_down", fly_nose_down);
        load!("bind_fly_nose_up", fly_nose_up);
        load!("bind_fly_roll_left", fly_roll_left);
        load!("bind_fly_roll_right", fly_roll_right);
        load!("bind_fly_gear", fly_gear);
        load!("bind_fly_mouse", fly_mouse);
        load!("bind_detonate", detonate);
        load!("bind_partner_menu", partner_menu);
        load!("bind_objective", objective);
    }

    pub(crate) fn all_binds(&self) -> [Bind; 77] {
        [
            self.move_forward,
            self.move_back,
            self.move_left,
            self.move_right,
            self.shoot,
            self.aim,
            self.jump,
            self.sprint,
            self.crouch,
            self.dive,
            self.reload,
            self.cover,
            self.weapon_wheel,
            self.interact,
            self.enter_vehicle,
            self.melee_attack,
            self.melee_block,
            self.look_behind,
            self.special,
            self.switch_shoulder,
            self.sniper_zoom_in,
            self.sniper_zoom_out,
            self.veh_accel,
            self.veh_brake,
            self.veh_steer_left,
            self.veh_steer_right,
            self.veh_handbrake,
            self.veh_shoot,
            self.veh_aim,
            self.veh_weapon_cycle,
            self.veh_melee,
            self.veh_horn,
            self.veh_headlights,
            self.veh_look_behind,
            self.veh_radio_next,
            self.veh_radio_prev,
            self.veh_cinematic,
            self.veh_indicator_left,
            self.veh_indicator_right,
            self.veh_lean_forward,
            self.veh_lean_back,
            self.pause,
            self.map,
            self.camera_switch,
            self.phone_open,
            self.phone_up,
            self.phone_down,
            self.phone_left,
            self.phone_right,
            self.phone_accept,
            self.phone_back,
            self.menu_select,
            self.menu_back,
            self.menu_x,
            self.menu_y,
            self.menu_tab_left,
            self.menu_tab_right,
            self.menu_lstick,
            self.menu_rstick,
            self.veh_duck,
            self.fly_up,
            self.fly_down,
            self.fly_left,
            self.fly_right,
            self.fly_nose_down,
            self.fly_nose_up,
            self.fly_roll_left,
            self.fly_roll_right,
            self.fly_gear,
            self.fly_mouse,
            self.detonate,
            self.partner_menu,
            self.objective,
            self.character_wheel,
            // Fixed auxiliary keys (bicycle bell & LeftHanded parachute brakes).
            if self.layout == Layout::LeftHanded {
                Bind::RAlt
            } else {
                Bind::None
            },
            if self.layout == Layout::LeftHanded {
                Bind::Numpad4
            } else {
                Bind::None
            },
            if self.layout == Layout::LeftHanded {
                Bind::Numpad6
            } else {
                Bind::None
            },
        ]
    }
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self::for_layout(Layout::Default)
    }
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HandWeapon {
    Unarmed,
    Melee,
    Firearm,
    Unknown,
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn weapon_group(id: u32, group: u32) -> HandWeapon {
    if matches!(id, 0 | UNARMED) || group == GROUP_UNARMED {
        HandWeapon::Unarmed
    } else if group == GROUP_MELEE {
        HandWeapon::Melee
    } else if group != 0 {
        HandWeapon::Firearm
    } else {
        HandWeapon::Unknown
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PlayContext {
    Menu,
    OnFoot {
        armed: bool,
        scoped: bool,
    },
    /// `vehicle_kind` is the game's own number, a place in [`VEHICLE_KINDS`].
    Vehicle {
        is_driver: bool,
        vehicle_kind: u8,
    },
}

/// The game's kinds of vehicles (its `VehicleType`), for the log. 255: none.
const VEHICLE_KINDS: [&str; 15] = [
    "car",
    "plane",
    "quad bike",
    "draft",
    "?",
    "helicopter",
    "blimp",
    "motorbike",
    "bicycle",
    "boat",
    "canoe",
    "?",
    "train",
    "?",
    "train cart",
];
const PLANE: u8 = 1;
const QUAD_BIKE: u8 = 2;
const HELICOPTER: u8 = 5;
const BLIMP: u8 = 6;
const MOTORBIKE: u8 = 7;
const BICYCLE: u8 = 8;

impl PlayContext {
    /// At the controls of an aircraft. Its passengers have the keys of any other vehicle.
    pub(crate) const fn flies(self) -> bool {
        matches!(
            self,
            Self::Vehicle {
                is_driver: true,
                vehicle_kind: PLANE | HELICOPTER | BLIMP
            }
        )
    }

    /// Flying a helicopter: the throttle is up and down.
    pub(crate) const fn hovers(self) -> bool {
        matches!(
            self,
            Self::Vehicle {
                is_driver: true,
                vehicle_kind: HELICOPTER
            }
        )
    }

    /// Riding something that does wheelies.
    pub(crate) const fn rides(self) -> bool {
        matches!(
            self,
            Self::Vehicle {
                is_driver: true,
                vehicle_kind: QUAD_BIKE | MOTORBIKE | BICYCLE
            }
        )
    }
}

/// What the game is currently asking for, read from its own HUD prompt list each tick.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct PromptState {
    /// The phone is up (its `INPUT_CELLPHONE_CANCEL` "Exit" prompt is on screen).
    pub phone_open: bool,
    /// The phone is up by the game's own state, prompt or not (its passcode screen shows none).
    pub phone_up: bool,
    /// A weapon pickup prompt (`INPUT_PICKUP`, Xbox LB) is on screen.
    pub pickup_weapon: bool,
    /// A body / carriable pickup prompt (`INPUT_PICKUP_CARRIABLE*`, Xbox Y) is on screen.
    pub pickup_body: bool,
    /// The game's Control Scheme setting is on Classic: [`Buttons::CLASSIC`].
    pub classic: bool,
}

impl PromptState {
    fn encode(self) -> u8 {
        u8::from(self.phone_open)
            | (u8::from(self.pickup_weapon) << 1)
            | (u8::from(self.pickup_body) << 2)
            | (u8::from(self.phone_up) << 3)
            | (u8::from(self.classic) << 4)
    }

    fn decode(v: u8) -> Self {
        Self {
            phone_open: v & 1 != 0,
            pickup_weapon: v & 2 != 0,
            pickup_body: v & 4 != 0,
            phone_up: v & 8 != 0,
            classic: v & 16 != 0,
        }
    }

    fn buttons(self) -> &'static Buttons {
        if self.classic && !self.phone() {
            &Buttons::CLASSIC
        } else {
            &Buttons::DEFAULT
        }
    }

    /// Whether the phone is up by either signal: its exit prompt or the game's phone state.
    pub(crate) fn phone(self) -> bool {
        self.phone_open || self.phone_up
    }

    /// Folds one on-screen prompt action (by action id) into the state.
    pub(crate) fn note_action(&mut self, action_id: usize) {
        match action_id {
            ID_CELLPHONE_CANCEL => self.phone_open = true,
            ID_PICKUP => self.pickup_weapon = true,
            ID_PICKUP_CARRIABLE | ID_PICKUP_CARRIABLE2 | ID_PICKUP_CARRIABLE_FROM_PARENT => self.pickup_body = true,
            _ => {}
        }
    }
}

/// Snapshot of physical keyboard + mouse inputs for one tick (supports any Win32 VK + wheel).
#[derive(Clone, Copy, Debug, Default)]
struct InputState {
    vk_bits: [u64; 4],
    wheel: i32,
}

impl InputState {
    #[inline]
    fn set_vk(&mut self, vk: u8) {
        self.vk_bits[(vk >> 6) as usize] |= 1u64 << (vk & 63);
    }

    #[inline]
    fn vk_down(&self, vk: u8) -> bool {
        (self.vk_bits[(vk >> 6) as usize] & (1u64 << (vk & 63))) != 0
    }

    fn press(&mut self, bind: Bind) -> &mut Self {
        match bind {
            Bind::None => {}
            Bind::WheelUp => self.wheel = 1,
            Bind::WheelDown => self.wheel = -1,
            _ => {
                if let Some(&vk) = bind.vks().first() {
                    self.set_vk(vk);
                }
            }
        }
        self
    }

    #[cfg(test)]
    fn from_binds(binds: &[Bind]) -> Self {
        let mut s = Self::default();
        for &b in binds {
            s.press(b);
        }
        s
    }

    #[inline]
    fn is_down(&self, bind: Bind) -> bool {
        match bind {
            Bind::None => false,
            Bind::WheelUp => self.wheel > 0,
            Bind::WheelDown => self.wheel < 0,
            Bind::Shift => self.vk_down(0xA0) || self.vk_down(0xA1),
            Bind::Ctrl => self.vk_down(0xA2) || self.vk_down(0xA3),
            Bind::Alt => self.vk_down(0xA4) || self.vk_down(0xA5),
            _ => match bind.vks() {
                [vk] => self.vk_down(*vk),
                _ => false,
            },
        }
    }
}

/// Ctrl, Shift and Alt that closed the menu together with its key: nothing for the game until they are let go.
static SPENT: [core::sync::atomic::AtomicU64; 4] = [const { core::sync::atomic::AtomicU64::new(0) }; 4];

pub(crate) fn spend(mods: &[Bind]) {
    for &vk in mods.iter().flat_map(|b| b.vks()) {
        SPENT[usize::from(vk >> 6)].fetch_or(1 << (vk & 63), Ordering::AcqRel);
    }
}

/// `keys` without the spent ones. Those not down any more count again from now on.
fn unspent(keys: KeySet) -> KeySet {
    core::array::from_fn(|i| keys[i] & !(SPENT[i].fetch_and(keys[i], Ordering::AcqRel) & keys[i]))
}

// GameInput gamepad button bits (matching `victory_hle::modules::gameinput`).
const PAD_MENU: u32 = 0x1;
const PAD_VIEW: u32 = 0x2;
const PAD_A: u32 = 0x4;
const PAD_B: u32 = 0x8;
const PAD_X: u32 = 0x10;
const PAD_Y: u32 = 0x20;
const PAD_UP: u32 = 0x40;
const PAD_DOWN: u32 = 0x80;
const PAD_LEFT: u32 = 0x100;
const PAD_RIGHT: u32 = 0x200;
const PAD_LB: u32 = 0x400;
const PAD_RB: u32 = 0x800;
const PAD_LS: u32 = 0x1000;
const PAD_RS: u32 = 0x2000;

/// Output of one tick's K&M evaluation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct TickPlan {
    /// Bitmask of `SemAction`s active this tick.
    actions: u64,
    /// Context-aware GameInput pad button bits.
    pad_buttons: u32,
    /// Left stick X (-1..1): walking, steering, menus and the map.
    stick_x: f32,
    /// Left stick Y (-1..1, +1 forward); `None` in a vehicle, so W/S doesn't pitch.
    stick_y: Option<f32>,
    /// Right trigger (RT) override: `veh_accel` in vehicles, `shoot` when armed on foot.
    right_trigger: bool,
    /// Left trigger (LT) override: `veh_brake` in vehicles, `aim` on foot.
    left_trigger: bool,
    /// Buttons to press briefly however long the key is held: holding them does something else in
    /// the game (Xbox B: headlights, or hide in the car). [`Timing`] turns these into `pad_buttons`.
    tap: u32,
    /// Buttons to hold long enough for the game to count it as held, even if the key is tapped.
    hold: u32,
    combo: PadCombo,
    /// The key for the mouse in aircraft is held.
    fly_mouse: bool,
}

/// What the game has no single button for: hold one, then press the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PadCombo {
    #[default]
    None,
    /// Hold D-pad down, press X: the next camera distance.
    Camera,
    /// Hold D-pad down, press Menu: the cinematic camera.
    Cinematic,
    /// Hold D-pad right, press RB: play as the other character.
    SwitchCharacter,
}

impl TickPlan {
    const NOTHING: Self = Self {
        actions: 0,
        pad_buttons: 0,
        stick_x: 0.0,
        stick_y: None,
        right_trigger: false,
        left_trigger: false,
        tap: 0,
        hold: 0,
        combo: PadCombo::None,
        fly_mouse: false,
    };

    /// Adds the buttons and triggers of `other`, whose keys were pressed in another situation: its
    /// actions and stick belong to that.
    fn keep(&mut self, other: &Self) {
        self.pad_buttons |= other.pad_buttons;
        self.tap |= other.tap;
        self.hold |= other.hold;
        self.right_trigger |= other.right_trigger;
        self.left_trigger |= other.left_trigger;
        if self.combo == PadCombo::None {
            self.combo = other.combo;
        }
    }
}

impl PadCombo {
    /// `(held, pressed, kept up meanwhile)`: the last are what else the held button leads to.
    const fn buttons(self) -> (u32, u32, u32) {
        match self {
            Self::None => (0, 0, 0),
            Self::Camera => (PAD_DOWN, PAD_X, PAD_MENU | PAD_VIEW | PAD_B | PAD_UP | PAD_LEFT | PAD_RIGHT),
            Self::Cinematic => (PAD_DOWN, PAD_MENU, PAD_VIEW | PAD_X | PAD_B | PAD_UP | PAD_LEFT | PAD_RIGHT),
            Self::SwitchCharacter => (PAD_RIGHT, PAD_RB, PAD_MENU | PAD_VIEW | PAD_A | PAD_UP | PAD_LEFT | PAD_DOWN),
        }
    }
}

/// How long a tap lasts: a few frames at 30 fps, well under a hold.
const TAP_MS: u64 = 100;
/// How long a button must be down to count as held.
const HOLD_MS: u64 = 500;
/// How long the second button of a [`PadCombo`] is down, and up again before anything else.
const COMBO_PRESS_MS: u64 = 120;
const COMBO_REST_MS: u64 = 60;
/// How often a combo can be asked for again while it plays.
const MOST_REPEATS: u8 = 3;

/// The part of a [`PadCombo`] that is playing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Part {
    /// Only the first button.
    #[default]
    Hold,
    /// Both.
    Press,
    /// Only the first again.
    Rest,
    /// Neither, so that what comes next doesn't look like a part of it.
    End,
}

/// Plays the timed parts of a [`TickPlan`] over the ticks that follow.
struct Timing {
    /// How long a held button is held at least.
    hold_ms: u64,
    tap_until: [u64; 14],
    hold_until: [u64; 14],
    last: TickPlan,
    running: PadCombo,
    part: Part,
    since: u64,
    /// The same combo again after this one, and another one after that.
    again: u8,
    next: PadCombo,
    /// Buttons pressed during a combo that has to keep them up: they come right after it.
    late_tap: u32,
    late_hold: u32,
}

impl Timing {
    const fn new() -> Self {
        Self {
            hold_ms: HOLD_MS,
            tap_until: [0; 14],
            hold_until: [0; 14],
            last: TickPlan::NOTHING,
            running: PadCombo::None,
            part: Part::Hold,
            since: 0,
            again: 0,
            next: PadCombo::None,
            late_tap: 0,
            late_hold: 0,
        }
    }

    /// Stops everything: the game moved on to something else.
    fn cancel(&mut self) {
        *self = Self {
            hold_ms: self.hold_ms,
            last: self.last,
            ..Self::new()
        };
    }

    /// The buttons that are down at `now` (milliseconds).
    fn buttons(&mut self, plan: &TickPlan, now: u64) -> u32 {
        let last = core::mem::replace(&mut self.last, *plan);
        if plan.combo != last.combo && plan.combo != PadCombo::None {
            if self.running == PadCombo::None {
                self.begin(plan.combo, now);
            } else if self.running == plan.combo {
                self.again = (self.again + 1).min(MOST_REPEATS);
            } else {
                self.next = plan.combo;
            }
        }
        let (tap, hold, press) = (plan.tap & !last.tap, plan.hold & !last.hold, plan.pad_buttons & !last.pad_buttons);
        let (_, pressed, up) = self.running.buttons();
        let wait = pressed | up;
        self.late_tap |= (tap | press) & wait;
        self.late_hold |= hold & wait;
        self.start(tap & !wait, hold & !wait, now);
        // The pause menu and the map don't wait for a camera to change.
        if press & wait & (PAD_MENU | PAD_VIEW) != 0 && self.part != Part::End {
            (self.part, self.since, self.again, self.next) = (Part::End, now, 0, PadCombo::None);
        }
        self.step(now);
        let mut out = plan.pad_buttons | plan.hold;
        for i in 0..14 {
            if now < self.tap_until[i] || now < self.hold_until[i] {
                out |= 1 << i;
            }
        }
        let (held, pressed, up) = self.running.buttons();
        out & !(held | pressed | up)
            | match self.part {
                Part::Hold | Part::Rest => held,
                Part::Press => held | pressed,
                Part::End => 0,
            }
    }

    fn begin(&mut self, combo: PadCombo, now: u64) {
        (self.running, self.part, self.since) = (combo, Part::Hold, now);
    }

    /// Moves the running combo on.
    fn step(&mut self, now: u64) {
        let t = now.saturating_sub(self.since);
        let part = match self.part {
            _ if self.running == PadCombo::None => return,
            Part::Hold if t >= self.hold_ms => Part::Press,
            Part::Press if t >= COMBO_PRESS_MS => Part::Rest,
            Part::Rest if t >= COMBO_REST_MS && self.again > 0 => {
                self.again -= 1;
                Part::Press
            }
            Part::Rest if t >= COMBO_REST_MS => Part::End,
            Part::End if t >= COMBO_REST_MS => {
                let next = core::mem::take(&mut self.next);
                self.begin(next, now);
                if next == PadCombo::None {
                    // Over: what had to wait comes now.
                    let (tap, hold) = (core::mem::take(&mut self.late_tap), core::mem::take(&mut self.late_hold));
                    self.start(tap, hold, now);
                }
                return;
            }
            _ => return,
        };
        (self.part, self.since) = (part, now);
    }

    fn start(&mut self, tap: u32, hold: u32, now: u64) {
        for i in 0..14 {
            if tap >> i & 1 != 0 {
                self.tap_until[i] = now + TAP_MS;
            }
            if hold >> i & 1 != 0 {
                self.hold_until[i] = now + self.hold_ms;
            }
        }
    }
}

/// The buttons that the game's Control Scheme setting moves around. The others are the same in both, and so
/// are all of them in menus, on the phone and in aircraft.
#[derive(PartialEq)]
struct Buttons {
    jump: u32,
    sprint: u32,
    crouch: u32,
    /// Punches, reloads and, in a car, hits whoever is next to it.
    melee: u32,
    /// Another gun, while aiming.
    swap: u32,
    /// Tapped the headlights, held it ducks.
    lights: u32,
}

impl Buttons {
    const DEFAULT: Self = Self {
        jump: PAD_A,
        sprint: PAD_LS,
        crouch: PAD_B,
        melee: PAD_X,
        swap: PAD_Y,
        lights: PAD_B,
    };
    const CLASSIC: Self = Self {
        jump: PAD_X,
        sprint: PAD_A,
        crouch: PAD_LS,
        melee: PAD_B,
        swap: PAD_RB,
        lights: PAD_X,
    };
}

/// Finds out which Control Scheme the game is on, as nothing says it: by what the game does itself with a
/// button that is down, whoever pressed it.
struct SchemeWatch {
    /// The button that was down alone, and for how many ticks.
    button: u32,
    ticks: u8,
    jumping: bool,
    /// The game has done something with one of the buttons, so it can be told what it does with them.
    answers: bool,
    /// It has jumped with one, so there is no need to do it without.
    knows: bool,
}

impl SchemeWatch {
    /// What the game has bound to the four buttons that change places.
    const ACTIONS: [SemAction; 4] = [SemAction::Jump, SemAction::Sprint, SemAction::Duck, SemAction::MeleeAttack];
    const FOUR: u32 = PAD_A | PAD_B | PAD_X | PAD_LS;
    /// So many ticks, and what the game says is about this button and not about the last one.
    const TICKS: u8 = 3;

    const fn new() -> Self {
        Self {
            button: 0,
            ticks: 0,
            jumping: false,
            answers: false,
            knows: false,
        }
    }

    /// `pads` were down on foot, and of the [`Self::ACTIONS`] the game had `on` pressed, as bits. `None`: that
    /// doesn't tell.
    fn look(&mut self, pads: u32, on: u32) -> Option<bool> {
        let button = pads & Self::FOUR;
        self.answers |= button != 0 && on != 0;
        self.knows |= button & (PAD_A | PAD_X) != 0 && on & 1 != 0;
        // Both sticks in are something else again.
        if button.count_ones() != 1 || pads & PAD_RS != 0 {
            self.button = 0;
            return None;
        }
        if button != self.button {
            (self.button, self.ticks) = (button, 0);
        }
        self.ticks = (self.ticks + 1).min(Self::TICKS);
        if self.ticks < Self::TICKS {
            return None;
        }
        let is = |b: &Buttons| {
            [b.jump, b.sprint, b.crouch, b.melee]
                .iter()
                .enumerate()
                .any(|(i, &pad)| pad == button && on >> i & 1 != 0)
        };
        match (is(&Buttons::DEFAULT), is(&Buttons::CLASSIC)) {
            (true, false) => Some(false),
            (false, true) => Some(true),
            _ => None,
        }
    }

    /// Our jump button has been down for long enough, and the game looked, but none has ever made it jump,
    /// while others do something.
    fn is_ignored(&self, jump: u32, read: u32, on: u32) -> bool {
        self.answers && !self.knows && self.button == jump && self.ticks >= Self::TICKS && read & 1 != 0 && on & 1 == 0
    }
}

/// The button for an action the game doesn't have active, so its key still works.
fn stand_in(actions: u64, ctx: PlayContext, pad: &Buttons) -> u32 {
    let PlayContext::OnFoot { .. } = ctx else { return 0 };
    [
        (SemAction::Sprint, pad.sprint),
        (SemAction::MeleeAttack, pad.melee),
        (SemAction::QuickSwapWeapon, pad.swap),
        (SemAction::SniperZoomIn, PAD_UP),
        (SemAction::SniperZoomOut, PAD_DOWN),
    ]
    .into_iter()
    .filter(|(a, _)| actions & a.bit() != 0)
    .fold(0, |pads, (_, pad)| pads | pad)
}

/// What an Xbox prompt icon stands for on the pad, for [`bind_for_pad`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadSource {
    /// GameInput button bits (`PAD_*`).
    Button(u32),
    LeftTrigger,
    RightTrigger,
}

impl PadSource {
    pub const A: Self = Self::Button(PAD_A);
    pub const B: Self = Self::Button(PAD_B);
    pub const X: Self = Self::Button(PAD_X);
    pub const Y: Self = Self::Button(PAD_Y);
    pub const LB: Self = Self::Button(PAD_LB);
    pub const RB: Self = Self::Button(PAD_RB);
    pub const LS: Self = Self::Button(PAD_LS);
    pub const RS: Self = Self::Button(PAD_RS);
    pub const UP: Self = Self::Button(PAD_UP);
    pub const DOWN: Self = Self::Button(PAD_DOWN);
    pub const LEFT: Self = Self::Button(PAD_LEFT);
    pub const RIGHT: Self = Self::Button(PAD_RIGHT);
}

/// Whether pressing `bind` alone makes the input layer produce `src` in `ctx`: [`evaluate_with`]
/// run backwards, so a prompt can only name a key that really does what the prompt says.
pub fn bind_produces(b: &KeyBindings, ctx: PlayContext, prompts: PromptState, bind: Bind, src: PadSource) -> bool {
    if bind == Bind::None {
        return false;
    }
    let mut raw = InputState::default();
    raw.press(bind);
    // Some keys do another thing while aiming, and the game asks for it only then.
    [false, true].into_iter().any(|aiming| {
        let plan = evaluate_aiming(b, ctx, prompts, raw, aiming);
        // On Classic the button that sprints is for more than that, and another key really presses it.
        let sprint = sprint_button(&plan, prompts) & PAD_LS;
        match src {
            PadSource::Button(bits) => (plan.pad_buttons | plan.tap | plan.hold | sprint) & bits != 0,
            PadSource::LeftTrigger => plan.left_trigger,
            PadSource::RightTrigger => plan.right_trigger,
        }
    })
}

/// Sprinting presses no button, but there is one that the game shows for it.
fn sprint_button(plan: &TickPlan, prompts: PromptState) -> u32 {
    if plan.actions & SemAction::Sprint.bit() != 0 {
        prompts.buttons().sprint
    } else {
        0
    }
}

/// Stick deflection (of 32767) past which a physical controller's stick counts as used. Above
/// XInput's own dead zones (7849 left, 8689 right), so a resting or drifting stick never counts.
pub const PAD_STICK_ACTIVE: i16 = 12_000;
/// Trigger pull (of 255) past which a physical controller's trigger counts as used.
pub const PAD_TRIGGER_ACTIVE: u8 = 64;

/// Whether an XInput controller report shows the player using the pad: any button down, a trigger
/// pulled or a stick pushed. This is the physical controller, which keyboard input can't drive, so
/// it may switch prompts to Xbox glyphs on any screen, including the pause menu and Photo Studio,
/// where only buttons and the D-pad are used.
pub fn xinput_shows_pad(pad: &viper::host::XInputGamepad) -> bool {
    let stick = |v: i16| v.unsigned_abs() > PAD_STICK_ACTIVE as u16;
    pad.buttons != 0
        || pad.left_trigger > PAD_TRIGGER_ACTIVE
        || pad.right_trigger > PAD_TRIGGER_ACTIVE
        || stick(pad.thumb_lx)
        || stick(pad.thumb_ly)
        || stick(pad.thumb_rx)
        || stick(pad.thumb_ry)
}

/// Whether pressing `bind` alone drives some pad button or trigger in `ctx`, but not `src`: then a
/// prompt for `src` naming that key would be wrong. Keys that act only through semantic actions
/// (unarmed attack, block) don't contradict anything.
pub fn bind_contradicts(b: &KeyBindings, ctx: PlayContext, prompts: PromptState, bind: Bind, src: PadSource) -> bool {
    let mut raw = InputState::default();
    raw.press(bind);
    let plan = evaluate_with(b, ctx, prompts, raw);
    let buttons = plan.pad_buttons | plan.tap | plan.hold | sprint_button(&plan, prompts);
    let drives = buttons != 0 || plan.combo != PadCombo::None || plan.left_trigger || plan.right_trigger;
    drives && !bind_produces(b, ctx, prompts, bind, src)
}

/// A bound key that produces `src` in `ctx` (see [`bind_produces`]). Later bindings in
/// [`KeyBindings::all_binds`] win: they are the dedicated ones (menu, phone) where the earlier
/// ones (movement) also drive the same button.
pub fn bind_for_pad(b: &KeyBindings, ctx: PlayContext, prompts: PromptState, src: PadSource) -> Option<Bind> {
    b.all_binds()
        .into_iter()
        .rev()
        .find(|&bind| bind_produces(b, ctx, prompts, bind, src))
}

#[cfg(test)]
fn evaluate(b: &KeyBindings, ctx: PlayContext, raw: InputState) -> TickPlan {
    evaluate_with(b, ctx, PromptState::default(), raw)
}

/// As [`evaluate`], also given what the game's HUD prompts currently ask for:
/// * phone up: the pause key and the aim key close it (Xbox B) instead of pausing / aiming, a click
///   picks (Xbox A), the wheel goes up and down, and what is on the D-pad otherwise does nothing;
/// * weapon pickup prompt: the interact key picks up (Xbox LB) instead of interacting;
/// * body pickup prompt: the interact key picks up (Xbox Y) too.
fn evaluate_with(b: &KeyBindings, ctx: PlayContext, prompts: PromptState, raw: InputState) -> TickPlan {
    evaluate_aiming(b, ctx, prompts, raw, false)
}

/// As [`evaluate_with`], with `aiming` for keys pressed while the aim key was down.
fn evaluate_aiming(b: &KeyBindings, ctx: PlayContext, prompts: PromptState, raw: InputState, aiming: bool) -> TickPlan {
    use SemAction::*;
    let mut actions = 0u64;
    let mut set = |a: SemAction| actions |= a.bit();
    let down = |bind: Bind| raw.is_down(bind);
    let (mut tap, mut hold, mut combo) = (0u32, 0u32, PadCombo::None);
    let phone_open = prompts.phone();
    let pad = prompts.buttons();
    // The same on foot and in a vehicle. The phone has the D-pad while it is up.
    if ctx != PlayContext::Menu && !phone_open {
        if down(b.partner_menu) {
            hold |= PAD_RIGHT;
        }
        if down(b.camera_switch) && b.camera_switch != b.map {
            combo = PadCombo::Camera;
        }
        if down(b.character_wheel) {
            combo = PadCombo::SwitchCharacter;
        }
    }

    let mv_fwd = down(b.move_forward);
    let mv_back = down(b.move_back);
    let mv_left = down(b.move_left);
    let mv_right = down(b.move_right);
    let move_x = f32::from(u8::from(mv_right)) - f32::from(u8::from(mv_left));
    let move_y = f32::from(u8::from(mv_fwd)) - f32::from(u8::from(mv_back));

    match ctx {
        PlayContext::Menu => {
            let mut pad_buttons = 0u32;
            if down(b.menu_select) || down(b.jump) {
                set(FrontendAccept);
                pad_buttons |= PAD_A;
            }
            if down(b.menu_back) {
                set(FrontendCancel);
                pad_buttons |= PAD_B;
            }
            if down(b.pause) {
                set(FrontendCancel);
                pad_buttons |= PAD_MENU;
            }
            // The arrows are the D-pad and W A S D the left stick, as in GTA V: both go through
            // menus, and only the stick moves the map. Drive them purely through the controller;
            // RAGE9's `CControl` translates them into `INPUT_FRONTEND_*` and `INPUT_GAME_MENU_*`
            // natively — also injecting them via `ACTION_ROW_READ` causes double-stepping in
            // pause/settings/phone menus.
            if down(b.phone_up) {
                pad_buttons |= PAD_UP;
            }
            if down(b.phone_down) {
                pad_buttons |= PAD_DOWN;
            }
            if down(b.phone_left) {
                pad_buttons |= PAD_LEFT;
            }
            if down(b.phone_right) {
                pad_buttons |= PAD_RIGHT;
            }
            if down(b.map) {
                set(Map);
                pad_buttons |= PAD_VIEW;
            }
            // Front-end footer buttons (photo studio, add marker, account picker), tabs, sticks.
            if down(b.menu_x) {
                pad_buttons |= PAD_X;
            }
            if down(b.menu_y) {
                pad_buttons |= PAD_Y;
            }
            if down(b.menu_tab_left) {
                pad_buttons |= PAD_LB;
            }
            if down(b.menu_tab_right) {
                pad_buttons |= PAD_RB;
            }
            if down(b.menu_lstick) {
                pad_buttons |= PAD_LS;
            }
            if down(b.menu_rstick) {
                pad_buttons |= PAD_RS;
            }
            TickPlan {
                actions,
                pad_buttons,
                stick_x: move_x,
                stick_y: Some(move_y),
                // Scrolling zooms the map.
                right_trigger: down(Bind::WheelUp),
                left_trigger: down(Bind::WheelDown),
                ..Default::default()
            }
        }
        PlayContext::OnFoot { armed, scoped } => {
            let mut pad_buttons = 0u32;
            // While the phone is up, Esc and the aim key close it (Xbox B).
            let phone_close = phone_open && (down(b.pause) || down(b.aim));
            if phone_close {
                pad_buttons |= PAD_B;
            } else if down(b.pause) {
                pad_buttons |= PAD_MENU;
            }
            if down(b.map) {
                pad_buttons |= PAD_VIEW;
            }
            if down(b.phone_open) {
                pad_buttons |= PAD_UP;
            }
            // The radio key on foot, unless it does something else there (Q takes cover).
            let on_foot = [
                b.cover,
                b.interact,
                b.enter_vehicle,
                b.reload,
                b.melee_attack,
                b.melee_block,
                b.jump,
                b.sprint,
                b.crouch,
                b.dive,
                b.weapon_wheel,
                b.switch_shoulder,
                b.special,
                b.shoot,
                b.aim,
                b.look_behind,
                b.phone_open,
                b.character_wheel,
                b.map,
                b.camera_switch,
                b.pause,
                b.detonate,
                b.partner_menu,
                b.objective,
                b.move_forward,
                b.move_back,
                b.move_left,
                b.move_right,
            ];
            if !phone_open
                && [b.veh_radio_next, b.veh_radio_prev]
                    .into_iter()
                    .any(|r| down(r) && !on_foot.contains(&r))
            {
                hold |= PAD_LEFT;
            }
            if down(b.objective) && !phone_open {
                pad_buttons |= PAD_DOWN;
            }
            // Focus: a tap, as holding both sticks in opens mod menus.
            if down(b.special) {
                tap |= PAD_LS | PAD_RS;
            }

            // Phone controls (phone stays in gameplay context).
            if down(b.phone_up) {
                pad_buttons |= PAD_UP;
            }
            if down(b.phone_down) {
                pad_buttons |= PAD_DOWN;
            }
            if down(b.phone_left) {
                pad_buttons |= PAD_LEFT;
            }
            if down(b.phone_right) {
                pad_buttons |= PAD_RIGHT;
            }
            // Phone accept / back (Enter / Backspace by default) only while the phone is up:
            // otherwise Xbox A and B are jump / handbrake and crouch, and Enter would jump.
            // A click picks too, as in GTA V, and the wheel goes up and down the list.
            if phone_open && (down(b.phone_accept) || down(b.shoot)) {
                pad_buttons |= PAD_A;
            }
            if phone_open && down(b.sniper_zoom_in) {
                pad_buttons |= PAD_UP;
            }
            if phone_open && down(b.sniper_zoom_out) {
                pad_buttons |= PAD_DOWN;
            }
            if phone_open && down(b.phone_back) {
                pad_buttons |= PAD_B;
            }
            // On Classic nothing else presses A (it sprints), and the game may ask for it.
            if *pad == Buttons::CLASSIC
                && [b.phone_accept, b.menu_select]
                    .into_iter()
                    .any(|a| down(a) && !on_foot.contains(&a))
            {
                pad_buttons |= PAD_A;
            }

            // Shoot / Aim / Melee: distinct semantics for armed vs unarmed/melee!
            let mut right_trigger = false;
            let mut left_trigger = false;
            // The aim key only closes the phone while it is up: no aim, break-free or block.
            let aim_down = !phone_open && (aiming || down(b.aim));
            if !phone_open && down(b.aim) {
                // Unarmed this locks on, and talks to people: nothing here may throw a punch.
                left_trigger = true;
            }
            if !armed && down(b.melee_block) && !(phone_open && b.melee_block == b.aim) {
                set(MeleeBlock);
            }
            if down(b.shoot) && !phone_open {
                if armed {
                    right_trigger = true;
                } else if b.layout != Layout::Classic {
                    set(MeleeAttack);
                    pad_buttons |= pad.melee;
                }
            }
            if down(b.look_behind) {
                pad_buttons |= PAD_RS;
            }
            let (zin, zout) = (down(b.sniper_zoom_in), down(b.sniper_zoom_out));
            if (zin || zout) && !phone_open {
                set(match (scoped, zin) {
                    (true, true) => SniperZoomIn,
                    (true, false) => SniperZoomOut,
                    (false, true) => SelectNextWeapon,
                    (false, false) => SelectPrevWeapon,
                });
            }

            // On-foot / Aiming / Melee / Swimming / Parachute keys.
            if down(b.jump) {
                pad_buttons |= pad.jump;
                if pad.jump != PAD_A {
                    // That one opens the parachute on both.
                    set(ParachuteDeploy);
                }
            }
            if down(b.sprint) {
                set(Sprint);
            }
            let crouch_down = down(b.crouch);
            // Both sticks in would be the focus.
            if crouch_down && !(pad.crouch == PAD_LS && down(b.look_behind)) {
                pad_buttons |= pad.crouch;
            }
            // In water, cover's button dives.
            if down(b.dive) && !crouch_down {
                pad_buttons |= PAD_RB;
            }
            let shared_reload_melee = b.reload != Bind::None && b.reload == b.melee_attack;
            if down(b.reload) {
                pad_buttons |= pad.melee;
            }
            if down(b.melee_attack) && (!shared_reload_melee || !armed) {
                set(MeleeAttack);
            }
            if down(b.cover) {
                pad_buttons |= PAD_RB;
            }
            if down(b.weapon_wheel) {
                pad_buttons |= PAD_LB;
            }
            if down(b.interact) {
                // Weapon pickup prompt (Xbox LB): the interact key picks up instead.
                if !phone_open && prompts.pickup_weapon {
                    pad_buttons |= PAD_LB;
                    set(Pickup);
                } else {
                    if !phone_open && prompts.pickup_body {
                        set(Pickup);
                    }
                    // While aiming a gun this button swaps weapons.
                    if !(aim_down && armed) || prompts.pickup_body {
                        pad_buttons |= PAD_Y;
                    }
                }
            }
            let shoulder = down(b.switch_shoulder) && aim_down;
            if shoulder {
                pad_buttons |= PAD_LEFT;
            }
            // One key can do both: the other shoulder while aiming, the explosives otherwise.
            if down(b.detonate) && !phone_open && !(shoulder && b.detonate == b.switch_shoulder) {
                tap |= PAD_RIGHT;
            }

            // Enter vehicle: Quick weapon swap while aiming; otherwise Enter / Pickup / Grapple / Parachute detach.
            let grapple_down = if b.layout == Layout::LeftHanded {
                down(b.melee_attack)
            } else {
                down(b.enter_vehicle)
            };
            if down(b.enter_vehicle) {
                if aim_down && armed {
                    set(QuickSwapWeapon);
                } else {
                    pad_buttons |= PAD_Y;
                }
            }
            if grapple_down && !armed {
                set(MeleeGrapple);
                // The trigger only with someone locked on: next to a car, the key gets in.
                right_trigger |= aim_down;
            }

            // Parachute left/right brakes (only needed in LeftHanded where Num4/Num6 != RB/Right).
            if b.layout == Layout::LeftHanded {
                if down(Bind::Numpad4) {
                    set(ParachuteBrakeLeft);
                }
                if down(Bind::Numpad6) {
                    set(ParachuteBrakeRight);
                }
            }

            TickPlan {
                actions,
                pad_buttons,
                stick_x: move_x,
                stick_y: Some(move_y),
                right_trigger,
                left_trigger,
                tap,
                hold,
                combo,
                ..Default::default()
            }
        }
        PlayContext::Vehicle { is_driver, .. } => {
            let flies = ctx.flies();
            let mut pad_buttons = 0u32;
            // While the phone is up, Esc and the aim key close it (Xbox B).
            if phone_open && (down(b.pause) || down(b.veh_aim)) {
                pad_buttons |= PAD_B;
            } else if down(b.pause) {
                pad_buttons |= PAD_MENU;
            }
            if down(b.map) {
                pad_buttons |= PAD_VIEW;
            }
            if down(b.phone_open) {
                pad_buttons |= PAD_UP;
            }
            if (down(b.veh_radio_next) || down(b.veh_radio_prev)) && !phone_open {
                // Held, this is the radio and vehicle menu; tapped, a turn signal, or in aircraft
                // the next station.
                if flies {
                    pad_buttons |= PAD_LEFT;
                } else {
                    hold |= PAD_LEFT;
                }
            }
            if down(b.objective) && !phone_open {
                pad_buttons |= PAD_DOWN;
            }
            // Focus: a tap, as holding both sticks in opens mod menus. One of them is the landing gear.
            if down(b.special) && !flies {
                tap |= PAD_LS | PAD_RS;
            }

            // Phone controls while in a vehicle too.
            if down(b.phone_up) {
                pad_buttons |= PAD_UP;
            }
            if down(b.phone_down) {
                pad_buttons |= PAD_DOWN;
            }
            if down(b.phone_left) {
                pad_buttons |= PAD_LEFT;
            }
            if down(b.phone_right) {
                pad_buttons |= PAD_RIGHT;
            }
            // Phone accept / back (Enter / Backspace by default) only while the phone is up:
            // otherwise Xbox A and B are jump / handbrake and crouch, and Enter would jump.
            // A click picks too, as in GTA V, and the wheel goes up and down the list.
            if phone_open && (down(b.phone_accept) || down(b.veh_shoot)) {
                pad_buttons |= PAD_A;
            }
            if phone_open && down(b.sniper_zoom_in) {
                pad_buttons |= PAD_UP;
            }
            if phone_open && down(b.sniper_zoom_out) {
                pad_buttons |= PAD_DOWN;
            }
            if phone_open && down(b.phone_back) {
                pad_buttons |= PAD_B;
            }

            let axis = |plus: Bind, minus: Bind| f32::from(u8::from(down(plus))) - f32::from(u8::from(down(minus)));
            if flies {
                if down(b.veh_shoot) && !phone_open {
                    pad_buttons |= PAD_RB;
                }
                if down(b.veh_aim) && !phone_open {
                    tap |= PAD_LB;
                }
                if down(b.veh_weapon_cycle) {
                    hold |= PAD_LB;
                }
                if down(b.enter_vehicle) {
                    pad_buttons |= PAD_Y;
                }
                // Xbox A does nothing in the air, but the game may ask for it.
                if down(b.veh_handbrake) {
                    pad_buttons |= PAD_A;
                }
                // The rudder. The phone has these buttons while it is up: B would put it away.
                if down(b.fly_left) && !phone_open {
                    pad_buttons |= PAD_X;
                }
                if down(b.fly_right) && !phone_open {
                    pad_buttons |= PAD_B;
                }
                if down(b.fly_gear) {
                    tap |= PAD_LS;
                }
                if down(b.veh_look_behind) || down(b.look_behind) {
                    pad_buttons |= PAD_RS;
                }
                if down(b.veh_cinematic) {
                    combo = PadCombo::Cinematic;
                }
                return TickPlan {
                    actions,
                    pad_buttons,
                    stick_x: axis(b.fly_roll_right, b.fly_roll_left),
                    stick_y: Some(axis(b.fly_nose_down, b.fly_nose_up)),
                    right_trigger: down(b.fly_up),
                    left_trigger: down(b.fly_down),
                    tap,
                    hold,
                    combo,
                    fly_mouse: down(b.fly_mouse),
                };
            }

            // Vehicle throttle/brake and steering. Both pedals at once spin the wheels, as in GTA V.
            let mut left_trigger = is_driver && down(b.veh_brake);
            let mut right_trigger = is_driver && down(b.veh_accel);
            let steer_x = axis(b.veh_steer_right, b.veh_steer_left);
            // Wheelies and stoppies.
            let lean = axis(b.veh_lean_forward, b.veh_lean_back);

            // RB fires in vehicles: the triggers drive. A passenger's are free, and aim and fire.
            if down(b.veh_shoot) && !phone_open {
                pad_buttons |= PAD_RB;
                if !is_driver {
                    right_trigger = true;
                    set(VehPassengerAttack);
                }
            }
            if down(b.veh_aim) && !phone_open {
                if is_driver {
                    // GTA VI aims with the camera in vehicles: this draws the gun or puts it away.
                    // Held, the button would open the weapons instead.
                    tap |= PAD_LB;
                } else {
                    left_trigger = true;
                    set(VehPassengerAim);
                }
                if b.layout == Layout::Classic {
                    set(VehPushbikeFrontBrake);
                }
            }

            if down(b.veh_handbrake) {
                pad_buttons |= PAD_A;
            }
            if down(b.enter_vehicle) {
                pad_buttons |= PAD_Y;
            }
            if down(b.veh_weapon_cycle) {
                hold |= PAD_LB;
            }
            // A door in the face, or a kick from a bike.
            if down(b.veh_melee) {
                pad_buttons |= pad.melee;
            }
            if down(b.veh_duck) {
                hold |= pad.lights;
            }
            if down(b.veh_cinematic) {
                combo = PadCombo::Cinematic;
            }
            if down(b.sprint) {
                set(VehPushbikeSprint);
            }

            let bell_down = b.layout == Layout::LeftHanded && down(Bind::RAlt);
            if down(b.veh_horn) || bell_down {
                pad_buttons |= PAD_LS;
            }
            if down(b.veh_look_behind) || down(b.look_behind) {
                pad_buttons |= PAD_RS;
            }
            if down(b.veh_headlights) {
                tap |= pad.lights;
            }
            if down(b.veh_indicator_left) && !phone_open {
                tap |= PAD_LEFT;
            }
            if down(b.veh_indicator_right) && !phone_open {
                tap |= PAD_RIGHT;
            }

            TickPlan {
                actions,
                pad_buttons,
                stick_x: if is_driver { steer_x } else { 0.0 },
                stick_y: (is_driver && lean != 0.0).then_some(lean),
                right_trigger,
                left_trigger,
                tap,
                hold,
                combo,
                ..Default::default()
            }
        }
    }
}

impl PlayContext {
    fn place(self) -> Place {
        match self {
            Self::Menu => Place::Menu,
            Self::OnFoot { .. } => Place::Foot,
            _ if self.flies() => Place::Pilot,
            Self::Vehicle { is_driver: true, .. } => Place::Driver,
            Self::Vehicle { is_driver: false, .. } => Place::Passenger,
        }
    }
}

/// What a key's job depends on besides the place, for [`Home`].
const WITH_GUN_PROMPT: u8 = Home::WHILE_SHOWN;
const WITH_BODY_PROMPT: u8 = 2;
const WITH_PHONE: u8 = 4;
const WITH_AIM: u8 = 8;

/// How the key `vk` takes a change of place, and which of `now` (`WITH_*`) its job depends on.
fn job(b: &KeyBindings, place: Place, now: u8, vk: u8) -> (Kind, u8) {
    let on = |binds: &[Bind]| binds.iter().any(|bind| bind.vks().contains(&vk));
    let (moves, holds, mut with) = match place {
        Place::Elsewhere | Place::Menu => return (Kind::Press, 0),
        Place::Foot => (
            on(&[b.move_forward, b.move_back, b.move_left, b.move_right, b.sprint, b.look_behind]),
            on(&[b.aim, b.shoot]),
            WITH_PHONE,
        ),
        Place::Driver | Place::Passenger => (
            on(&[
                b.veh_accel,
                b.veh_brake,
                b.veh_steer_left,
                b.veh_steer_right,
                b.veh_lean_forward,
                b.veh_lean_back,
                b.veh_look_behind,
                b.look_behind,
                b.sprint,
            ]),
            on(&[b.veh_shoot]) || place == Place::Passenger && on(&[b.veh_aim]),
            WITH_PHONE,
        ),
        Place::Pilot => (
            on(&[
                b.fly_up,
                b.fly_down,
                b.fly_left,
                b.fly_right,
                b.fly_nose_down,
                b.fly_nose_up,
                b.fly_roll_left,
                b.fly_roll_right,
                b.fly_mouse,
                b.veh_look_behind,
                b.look_behind,
            ]),
            on(&[b.veh_shoot]),
            WITH_PHONE,
        ),
    };
    if place == Place::Foot {
        if on(&[b.interact]) {
            with |= WITH_GUN_PROMPT | WITH_BODY_PROMPT | WITH_AIM;
        }
        if on(&[b.enter_vehicle, b.switch_shoulder, b.detonate]) {
            with |= WITH_AIM;
        }
    }
    (
        if moves {
            Kind::Move
        } else if holds {
            Kind::Hold
        } else {
            Kind::Press
        },
        with & now,
    )
}

/// From the keys to what the controller does, over time.
struct Player {
    alt: AltTab,
    places: Places,
    scroll: Scroll,
    timing: Timing,
    /// Where the last tick was, and whether the phone was up.
    was: (Place, bool),
    /// The last [`PlayContext::OnFoot`].
    foot: PlayContext,
    /// The weapon wheel that scrolling opened is open until then.
    wheel_until: u64,
    /// The keys that act with what they mean here.
    acting: KeySet,
}

impl Player {
    const fn new() -> Self {
        Self {
            alt: AltTab::new(),
            places: Places::new(),
            scroll: Scroll::new(),
            timing: Timing::new(),
            was: (Place::Elsewhere, false),
            foot: PlayContext::OnFoot {
                armed: false,
                scoped: false,
            },
            wheel_until: 0,
            acting: [0; 4],
        }
    }

    /// The keys go to something else than the game now: everything is let go.
    fn away(&mut self) {
        if self.was.0 != Place::Elsewhere {
            *self = Self {
                timing: Timing {
                    hold_ms: self.timing.hold_ms,
                    ..Timing::new()
                },
                ..Self::new()
            };
        }
    }

    /// One tick. `down` are the keys that are down, `moved` is the wheel's movement since the last
    /// tick. `wheel_ms`: scrolling opens the weapon wheel for that long. `mouse`: the mouse moved.
    #[allow(clippy::too_many_arguments)]
    fn tick(
        &mut self,
        b: &KeyBindings,
        ctx: PlayContext,
        prompts: PromptState,
        keys: KeySet,
        moved: i32,
        wheel_ms: Option<u64>,
        mouse: bool,
        now: u64,
    ) -> TickPlan {
        let (place, phone) = (ctx.place(), prompts.phone());
        if place == Place::Foot {
            self.foot = ctx;
        }
        if (place == Place::Menu) != (self.was.0 == Place::Menu) || phone != self.was.1 {
            self.timing.cancel();
            self.scroll = Scroll::new();
            self.wheel_until = 0;
        }
        self.was = (place, phone);

        let mut down = keys;
        self.alt
            .settle(&mut down, place != Place::Menu && job(b, place, 0, 0xA4).0 == Kind::Press, now);
        let aiming = !phone && InputState { vk_bits: down, wheel: 0 }.is_down(b.aim);
        let with = (u8::from(prompts.pickup_weapon && !phone) * WITH_GUN_PROMPT)
            | (u8::from(prompts.pickup_body && !phone) * WITH_BODY_PROMPT)
            | (u8::from(phone) * WITH_PHONE)
            | (u8::from(aiming) * WITH_AIM);
        let act = self.places.settle(place, down, now, |vk| job(b, place, with, vk));
        self.acting = act.here;

        let zooms = matches!(ctx, PlayContext::Menu | PlayContext::OnFoot { scoped: true, .. });
        let mut raw = InputState {
            vk_bits: act.here,
            wheel: self.scroll.tick(moved, zooms, now),
        };
        let wheel_open = now < self.wheel_until;
        if let (Some(ms), Place::Foot, false, false) = (wheel_ms, place, zooms, phone) {
            // The first notch opens the wheel (LB) and the mouse picks the slot (the right stick); it
            // closes, taking the gun picked, a moment after the last movement.
            if raw.wheel != 0 || wheel_open && mouse {
                self.wheel_until = now + ms;
            }
            raw.wheel = 0;
        }
        let mut plan = evaluate_with(b, ctx, prompts, raw);
        for (home, keys) in act.kept {
            plan.keep(&self.kept(b, home, keys, prompts.classic));
        }
        if now < self.wheel_until {
            plan.pad_buttons |= PAD_LB;
        }
        plan.pad_buttons = self.timing.buttons(&plan, now);
        plan
    }

    /// What keys pressed in another situation still hold down.
    fn kept(&self, b: &KeyBindings, home: Home, keys: KeySet, classic: bool) -> TickPlan {
        let ctx = match home.place() {
            Place::Elsewhere => return TickPlan::NOTHING,
            Place::Menu => PlayContext::Menu,
            Place::Foot => self.foot,
            place => PlayContext::Vehicle {
                is_driver: place != Place::Passenger,
                vehicle_kind: if place == Place::Pilot { PLANE } else { 0 },
            },
        };
        let with = |bit: u8| home.more() & bit != 0;
        let prompts = PromptState {
            phone_open: with(WITH_PHONE),
            pickup_weapon: with(WITH_GUN_PROMPT),
            pickup_body: with(WITH_BODY_PROMPT),
            classic,
            ..PromptState::default()
        };
        evaluate_aiming(b, ctx, prompts, InputState { vk_bits: keys, wheel: 0 }, with(WITH_AIM))
    }
}

fn with_injected_row(mut row: ActionRow, cur: bool, prev: bool) -> ActionRow {
    if cur {
        row[1] = 1.0_f32.to_bits();
    }
    if prev {
        row[3] = 1.0_f32.to_bits();
    }
    row
}

// --- Shared state (also readable by kbm_prompts) ------------------------------------------------

/// Two copies: the in-game menu writes the one not in use, then switches `BINDINGS_SLOT` over, so
/// the input hook never reads a half-written set.
struct SyncBindings(UnsafeCell<[KeyBindings; 2]>);
unsafe impl Sync for SyncBindings {}

static ACTIVE_BINDINGS: SyncBindings = SyncBindings(UnsafeCell::new([KeyBindings::for_layout(Layout::Default); 2]));
static BINDINGS_SLOT: AtomicU8 = AtomicU8::new(0);
/// Our own menu is open: keys go to it, not to the game.
static OWN_MENU: AtomicBool = AtomicBool::new(false);
/// Scroll wheel movement for the menu.
static MENU_WHEEL: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(0);

/// Mouse movement for the menu's pointer.
static MENU_DX: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(0);
static MENU_DY: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(0);

pub(crate) fn take_menu_mouse() -> (i32, i32) {
    (MENU_DX.swap(0, Ordering::Relaxed), MENU_DY.swap(0, Ordering::Relaxed))
}

/// How many more times to try to make the framework read its keys again (0: nothing to do).
static RELOAD_KEYS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// The menu's key changed in the settings file: have the framework read it. Not from the menu
/// itself, which the framework is running at that moment, but from the next controller update.
pub(crate) fn reload_keys_soon() {
    RELOAD_KEYS.store(5, Ordering::Release);
}

fn reload_keys() {
    let left = RELOAD_KEYS.swap(0, Ordering::AcqRel);
    // Busy (-1): try again next time, but not for ever.
    if left > 0 && viper::__private::reload_config() == -1 {
        RELOAD_KEYS.store(left - 1, Ordering::Release);
    }
}

pub(crate) fn set_own_menu(open: bool) {
    take_menu_mouse();
    MENU_WHEEL.store(0, Ordering::Relaxed);
    OWN_MENU.store(open, Ordering::Release);
}

/// The keys that are down in the game, as last read there (a launcher may hide some from others who ask
/// Windows), and those that went down since the overlay last looked: a quick tap may be over by then.
static KEYS_SEEN: [core::sync::atomic::AtomicU64; 4] = [const { core::sync::atomic::AtomicU64::new(0) }; 4];
static KEYS_TAPPED: [core::sync::atomic::AtomicU64; 4] = [const { core::sync::atomic::AtomicU64::new(0) }; 4];
/// Goes on as long as the game reads its input.
static LOOKS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// The keys for the keystrokes overlay, and a number that stands still while the game does.
pub(crate) fn take_keys_seen() -> ([u64; 4], u32) {
    let keys = [0, 1, 2, 3].map(|i| KEYS_SEEN[i].load(Ordering::Relaxed) | KEYS_TAPPED[i].swap(0, Ordering::Relaxed));
    (keys, LOOKS.load(Ordering::Relaxed))
}

pub(crate) fn has_key(keys: &[u64; 4], b: Bind) -> bool {
    b.vks().iter().any(|&vk| keys[usize::from(vk >> 6)] >> (vk & 63) & 1 != 0)
}

fn see_keys(keys: [u64; 4]) {
    for i in 0..4 {
        let new = keys[i] & !KEYS_SEEN[i].swap(keys[i], Ordering::Relaxed);
        if new != 0 {
            KEYS_TAPPED[i].fetch_or(new, Ordering::Relaxed);
        }
    }
    LOOKS.fetch_add(1, Ordering::Relaxed);
}

/// Logs each kind of vehicle once.
fn note_vehicle(kind: u8) {
    static SEEN: [core::sync::atomic::AtomicU64; 4] = [const { core::sync::atomic::AtomicU64::new(0) }; 4];
    let bit = 1 << (kind & 63);
    if SEEN[usize::from(kind >> 6)].fetch_or(bit, Ordering::Relaxed) & bit == 0 {
        let name = VEHICLE_KINDS.get(usize::from(kind)).unwrap_or(&"?");
        viper::log!("kbm            vehicle type {kind} ({name})");
    }
}

/// Counts the wheel's turns in the game, in steps of two; odd: the last one was up.
static WHEEL_SEEN: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// Differs from the last time if the wheel was turned since.
pub(crate) fn wheel_seen() -> u32 {
    WHEEL_SEEN.load(Ordering::Relaxed)
}

pub(crate) fn take_menu_wheel() -> i32 {
    MENU_WHEEL.swap(0, Ordering::Relaxed)
}

/// Applies mouse settings while the game runs (turning mouse look on or off needs a restart).
pub(crate) fn apply_mouse(mouse: &MouseConfig) {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    runtime::apply_mouse(mouse);
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
    let _ = mouse;
}

/// Applies the settings for flying.
pub(crate) fn apply_flight(set: &crate::fly::Flight) {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    runtime::apply_flight(set);
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
    let _ = set;
}

/// How long the game wants a button held before it counts as held (the `hold_ms` setting).
static HOLD_SETTING: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(HOLD_MS as u32);

pub(crate) fn set_hold_ms(ms: u32) {
    HOLD_SETTING.store(ms.clamp(200, 2000), Ordering::Relaxed);
}

/// The game's Control Scheme setting is on Classic, as far as is known, and that is new.
static CLASSIC: AtomicBool = AtomicBool::new(false);
static NEW_SCHEME: AtomicBool = AtomicBool::new(false);

/// As it was the last time.
pub(crate) fn set_classic(classic: bool) {
    CLASSIC.store(classic, Ordering::Relaxed);
}

/// The Control Scheme, if it turned out to be another one: whether it is Classic.
pub(crate) fn new_scheme() -> Option<bool> {
    NEW_SCHEME.swap(false, Ordering::Relaxed).then(|| CLASSIC.load(Ordering::Relaxed))
}

static BINDINGS_READY: AtomicBool = AtomicBool::new(false);
static LAYOUT: AtomicU8 = AtomicU8::new(1);
static TRACE: AtomicBool = AtomicBool::new(false);
/// Actions the log already said the game doesn't have active.
static DEAD_LOGGED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static KBM_ACTIVE: AtomicBool = AtomicBool::new(false);
static CURRENT_CTX: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static CURRENT_PROMPTS: AtomicU8 = AtomicU8::new(0);

pub(crate) fn set_active_bindings(bindings: KeyBindings) {
    let slot = BINDINGS_SLOT.load(Ordering::Acquire) ^ 1;
    // SAFETY: only mod initialization and then the menu (one thread) write, always to the copy
    // readers aren't using; a reader is done long before a player can change two keys.
    unsafe {
        (*ACTIVE_BINDINGS.0.get())[usize::from(slot & 1)] = bindings;
    }
    BINDINGS_SLOT.store(slot, Ordering::Release);
    LAYOUT.store(bindings.layout.encode(), Ordering::Relaxed);
    BINDINGS_READY.store(true, Ordering::Release);
}

pub(crate) fn active_bindings() -> KeyBindings {
    if BINDINGS_READY.load(Ordering::Acquire) {
        // SAFETY: the copy in `BINDINGS_SLOT` isn't written while it is current.
        unsafe { (*ACTIVE_BINDINGS.0.get())[usize::from(BINDINGS_SLOT.load(Ordering::Acquire) & 1)] }
    } else {
        KeyBindings::for_layout(Layout::decode(LAYOUT.load(Ordering::Relaxed)))
    }
}

/// The context in one number: what it is, and above that the kind of vehicle.
#[cfg(any(test, all(target_os = "windows", target_arch = "x86_64")))]
fn encode_ctx(ctx: PlayContext) -> u32 {
    match ctx {
        PlayContext::Menu => 0,
        PlayContext::OnFoot { armed: false, .. } => 1,
        PlayContext::OnFoot {
            armed: true,
            scoped: false,
        } => 2,
        PlayContext::OnFoot { armed: true, scoped: true } => 3,
        PlayContext::Vehicle { is_driver, vehicle_kind } => (4 + u32::from(is_driver)) | (u32::from(vehicle_kind) << 8),
    }
}

fn decode_ctx(v: u32) -> PlayContext {
    match v & 0xFF {
        1 => PlayContext::OnFoot {
            armed: false,
            scoped: false,
        },
        2 => PlayContext::OnFoot {
            armed: true,
            scoped: false,
        },
        3 => PlayContext::OnFoot { armed: true, scoped: true },
        is @ (4 | 5) => PlayContext::Vehicle {
            is_driver: is == 5,
            vehicle_kind: (v >> 8) as u8,
        },
        _ => PlayContext::Menu,
    }
}

pub(crate) fn is_kbm_active() -> bool {
    KBM_ACTIVE.load(Ordering::Relaxed)
}

pub(crate) fn current_context() -> PlayContext {
    decode_ctx(CURRENT_CTX.load(Ordering::Relaxed))
}

/// What the game's HUD prompts asked for on the last input tick (phone up, pickup prompts).
pub(crate) fn current_prompts() -> PromptState {
    PromptState::decode(CURRENT_PROMPTS.load(Ordering::Relaxed))
}

pub(crate) fn trace_enabled() -> bool {
    TRACE.load(Ordering::Relaxed)
}

// --- Windows x86_64 runtime hooks ---------------------------------------------------------------

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub(crate) mod runtime {
    use super::*;
    use crate::input::{gate, has, put, Around, Clock, Gate, Keys, Messages};
    use crate::key_check::{self, Watch};
    use crate::others::{self, Beside, Hotkeys, Menu};
    use crate::{fly, free_move};
    use viper::hooks::{redirect_with_tail_jumps, CallSite, HookStatus, TailJumpSite};
    use viper::host::{self, Hwnd, GWLP_WNDPROC, WM_MOUSEWHEEL};

    struct SyncActionIds(UnsafeCell<[Option<usize>; ACTION_COUNT]>);
    unsafe impl Sync for SyncActionIds {}

    static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
    static DEVICE_OWNER: AtomicUsize = AtomicUsize::new(0);
    static ACTION_IDS_READY: AtomicBool = AtomicBool::new(false);
    static ACTION_IDS: SyncActionIds = SyncActionIds(UnsafeCell::new([None; ACTION_COUNT]));

    /// Current and previous tick bitmasks of active `SemAction`s.
    static CUR_MASK: AtomicU64 = AtomicU64::new(0);
    static PREV_MASK: AtomicU64 = AtomicU64::new(0);
    /// Cached live `action + 0xD0` state pointers for each `SemAction` (0 when inactive).
    static STATE_PTRS: [AtomicUsize; ACTION_COUNT] = [const { AtomicUsize::new(0) }; ACTION_COUNT];
    /// The mouse moves the camera, and the player aims with it.
    static PLAYING: AtomicBool = AtomicBool::new(false);
    static AIMING: AtomicBool = AtomicBool::new(false);
    static TICK_PAD_BUTTONS: AtomicU32 = AtomicU32::new(0);
    /// Button writes since the last K&M tick. The tick does not run on every screen (e.g. the
    /// title / profile screen), and then the keyboard fallback's buttons must pass through, or
    /// Enter could never press A there.
    static WRITES_SINCE_TICK: AtomicU32 = AtomicU32::new(0);
    const STALE_WRITES: u32 = 16 * 30;
    static TICK_STICK_X: AtomicU32 = AtomicU32::new(0);
    static TICK_STICK_Y: AtomicU32 = AtomicU32::new(0);
    static TICK_LEFT_TRIGGER: AtomicU32 = AtomicU32::new(0);
    static TICK_RIGHT_TRIGGER: AtomicU32 = AtomicU32::new(0);

    // Chained WndProc to capture WM_MOUSEWHEEL detents.
    static WHEEL_ACCUM: AtomicI32 = AtomicI32::new(0);
    /// How long the weapon wheel stays open after scrolling (0: scrolling doesn't open it).
    static WHEEL_POPUP_MS: AtomicU32 = AtomicU32::new(0);
    /// The game's window: the last one of its process that was in front.
    static HOOKED_HWND: AtomicIsize = AtomicIsize::new(0);
    /// Windows whose messages we see, each with the procedure it had before. More than one: the
    /// first may be a splash screen, and the game can make its window anew.
    static WINDOWS: [(AtomicIsize, AtomicIsize); 8] = [const { (AtomicIsize::new(0), AtomicIsize::new(0)) }; 8];
    static MESSAGES: Messages = Messages::new();
    /// What the input tick keeps from one time to the next.
    struct Tick {
        clock: Clock,
        keys: Keys,
        player: Player,
        /// For our own menu.
        menu_scroll: Scroll,
        /// The keyboard was last used then, plus a moment.
        busy_until: u64,
        check: Watch,
        hotkeys: Hotkeys,
        beside: Beside,
        pilot: fly::Pilot,
        scheme: SchemeWatch,
    }
    struct SyncTick(UnsafeCell<Tick>);
    unsafe impl Sync for SyncTick {}
    static TICK: SyncTick = SyncTick(UnsafeCell::new(Tick {
        clock: Clock::new(),
        keys: Keys::new(),
        player: Player::new(),
        menu_scroll: Scroll::new(),
        busy_until: 0,
        check: Watch::new(),
        hotkeys: Hotkeys::new(),
        beside: Beside::new(),
        pilot: fly::Pilot::new(),
        scheme: SchemeWatch::new(),
    }));
    /// Where the game has the [`SchemeWatch::ACTIONS`] while the player is on foot, and what it made of them
    /// itself since the last tick: the lowest bits which it looked at, those above [`ON`] which were pressed.
    static WATCHED: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
    static GAME_SAW: AtomicU32 = AtomicU32::new(0);
    const ON: u32 = 8;
    /// The buttons that the game got last, from whoever, and whether the left stick was used.
    static WRITTEN: AtomicU32 = AtomicU32::new(0);
    static STICK_MOVED: AtomicBool = AtomicBool::new(false);
    /// The settings for flying, as one number.
    static FLIGHT: AtomicU32 = AtomicU32::new(0);

    /// A launcher's copy of a key may come this much later than the key.
    const COPY_LATE_MS: u64 = 200;
    const COPY_LATE_MENU_MS: u64 = 100;
    /// [`Around`] for the writes of this tick, as bits.
    static AROUND: AtomicU8 = AtomicU8::new(0);
    /// A [`Gate`] for each button (by its bit), trigger and stick of the reported controller.
    static GATES: [AtomicU8; 18] = [const { AtomicU8::new(0) }; 18];
    const LEFT_TRIGGER: usize = 14;
    const RIGHT_TRIGGER: usize = 15;
    const LEFT_STICK: usize = 16;
    const RIGHT_STICK: usize = 17;
    /// The mouse last moved then, and whether it moved since the last tick.
    static MOUSE_MOVED_MS: AtomicU64 = AtomicU64::new(0);
    static MOUSE_MOVED: AtomicBool = AtomicBool::new(false);

    // ---- Mouse look: raw mouse deltas -> right stick -------------------------------------------
    /// Time constant (seconds) of the easing applied to mouse look.
    static MOUSE_SMOOTH_TAU: AtomicU32 = AtomicU32::new(0);
    static SMOOTH_X: AtomicU32 = AtomicU32::new(0);
    static SMOOTH_Y: AtomicU32 = AtomicU32::new(0);
    /// Counts per second of mouse movement that equal a full stick push at sensitivity 1.0.
    const MOUSE_FULL_SPEED: f32 = 1200.0;
    /// Extra gain at high speed: slow movement stays precise, fast sweeps turn further.
    static MOUSE_ACCEL: AtomicU32 = AtomicU32::new(0);
    /// Vertical looks need more gain than horizontal ones (smaller range of motion, and the
    /// game's vertical turn rate is slower).
    static MOUSE_Y_GAIN: AtomicU32 = AtomicU32::new(0);
    /// Stronger acceleration while aiming (left trigger held): the game scales the turn rate down
    /// there, so fast movement needs more gain, but slow movement stays as precise.
    static MOUSE_AIM_ACCEL: AtomicU32 = AtomicU32::new(0);
    /// While aiming the stick may go past 1.0 (if the game honours it) for a faster turn.
    static MOUSE_AIM_OVERDRIVE: AtomicU32 = AtomicU32::new(0);
    const WM_INPUT: u32 = 0x00FF;
    const WM_SETCURSOR: u32 = 0x0020;
    const RID_INPUT: u32 = 0x1000_0003;
    const HTCLIENT: usize = 1;

    static MOUSE_ENABLED: AtomicBool = AtomicBool::new(false);
    static MOUSE_INVERT: AtomicBool = AtomicBool::new(false);
    #[inline]
    fn mf(a: &AtomicU32) -> f32 {
        f32::from_bits(a.load(Ordering::Relaxed))
    }
    static MOUSE_SENS: AtomicU32 = AtomicU32::new(0);
    static MOUSE_DEADZONE: AtomicU32 = AtomicU32::new(0);
    /// Raw mouse movement since the last right-stick write (gameplay only).
    /// The mouse is an aircraft's stick now, so its movement isn't for the camera.
    static MOUSE_FLIES: AtomicBool = AtomicBool::new(false);
    static MOUSE_DX: AtomicI32 = AtomicI32::new(0);
    static MOUSE_DY: AtomicI32 = AtomicI32::new(0);
    /// The cursor is clipped to the game window and hidden.
    static MOUSE_CAPTURING: AtomicBool = AtomicBool::new(false);
    /// When [`frame_dt`] was asked last, for the mouse and for flying.
    static LOOKED_AT: AtomicU64 = AtomicU64::new(0);
    static FLOWN_AT: AtomicU64 = AtomicU64::new(0);

    // Diagnostics for `trace = true`: where mouse movement ends up, summed over ~2 s.
    static STAT_SUMX: AtomicI32 = AtomicI32::new(0);
    static STAT_SUMY: AtomicI32 = AtomicI32::new(0);
    static STAT_MAXD: AtomicU32 = AtomicU32::new(0);
    static STAT_RAW: AtomicU32 = AtomicU32::new(0);
    static STAT_GATED: AtomicU32 = AtomicU32::new(0);
    static STAT_APPLIED: AtomicU32 = AtomicU32::new(0);
    static STAT_DROPPED: AtomicU32 = AtomicU32::new(0);
    static STAT_WINDOW_US: AtomicU64 = AtomicU64::new(0);
    static LAST_STICK_X: AtomicU32 = AtomicU32::new(0);
    static LAST_STICK_Y: AtomicU32 = AtomicU32::new(0);
    static SEEN_RAW: AtomicBool = AtomicBool::new(false);
    static SEEN_APPLIED: AtomicBool = AtomicBool::new(false);
    static QPC_FREQ: AtomicU64 = AtomicU64::new(0);

    // Win32 entry points, resolved from the host process (0 = not found).
    static P_GET_CURSOR_POS: AtomicUsize = AtomicUsize::new(0);
    static P_SET_CURSOR_POS: AtomicUsize = AtomicUsize::new(0);
    static POLL_INIT: AtomicBool = AtomicBool::new(false);
    static POLL_LAST_X: AtomicI32 = AtomicI32::new(0);
    static POLL_LAST_Y: AtomicI32 = AtomicI32::new(0);
    static SEEN_POLL: AtomicBool = AtomicBool::new(false);
    static SEEN_REG: AtomicBool = AtomicBool::new(false);
    static REREG_TICKS: AtomicU32 = AtomicU32::new(0);
    const REREG_EVERY: u32 = 60;
    static P_REGISTER_RAW: AtomicUsize = AtomicUsize::new(0);
    static P_GET_RAW: AtomicUsize = AtomicUsize::new(0);
    static P_CLIP_CURSOR: AtomicUsize = AtomicUsize::new(0);
    static P_SET_CURSOR: AtomicUsize = AtomicUsize::new(0);
    static P_GET_CLIENT_RECT: AtomicUsize = AtomicUsize::new(0);
    static P_CLIENT_TO_SCREEN: AtomicUsize = AtomicUsize::new(0);
    static P_QPC: AtomicUsize = AtomicUsize::new(0);
    static P_QPF: AtomicUsize = AtomicUsize::new(0);

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct RawInputDevice {
        usage_page: u16,
        usage: u16,
        flags: u32,
        target: Hwnd,
    }

    unsafe fn resolve_mouse_apis() {
        fn store(slot: &AtomicUsize, module: &str, name: &str) {
            // SAFETY: only reads the host's export tables.
            let p = unsafe { host::resolve_proc(module, name).or_else(|| host::resolve_proc("kernelbase.dll", name)) };
            if let Some(p) = p {
                slot.store(p as usize, Ordering::Release);
            }
        }
        store(&P_REGISTER_RAW, "user32.dll", "RegisterRawInputDevices");
        store(&P_GET_RAW, "user32.dll", "GetRawInputData");
        store(&P_CLIP_CURSOR, "user32.dll", "ClipCursor");
        store(&P_SET_CURSOR, "user32.dll", "SetCursor");
        store(&P_GET_CURSOR_POS, "user32.dll", "GetCursorPos");
        store(&P_SET_CURSOR_POS, "user32.dll", "SetCursorPos");
        store(&P_GET_CLIENT_RECT, "user32.dll", "GetClientRect");
        store(&P_CLIENT_TO_SCREEN, "user32.dll", "ClientToScreen");
        store(&P_QPC, "kernel32.dll", "QueryPerformanceCounter");
        store(&P_QPF, "kernel32.dll", "QueryPerformanceFrequency");
        let qpf = P_QPF.load(Ordering::Acquire);
        if qpf != 0 {
            let f: unsafe extern "system" fn(*mut i64) -> i32 = core::mem::transmute(qpf);
            let mut freq = 0i64;
            f(&mut freq);
            if freq > 0 {
                QPC_FREQ.store(freq as u64, Ordering::Release);
            }
        }
    }

    static SEEN_MSG: AtomicBool = AtomicBool::new(false);
    static ABS_LAST_X: AtomicI32 = AtomicI32::new(i32::MIN);
    static ABS_LAST_Y: AtomicI32 = AtomicI32::new(0);
    static RAW_WND: AtomicIsize = AtomicIsize::new(0);
    static RAW_THREAD_STARTED: AtomicBool = AtomicBool::new(false);
    /// Set to true to also poll the cursor when raw input is silent (the game warps the cursor
    /// itself, so that fallback is jerky; the private raw-input window below replaces it).
    const POLL_FALLBACK: bool = false;

    #[repr(C)]
    struct WndClassExW {
        size: u32,
        style: u32,
        wndproc: isize,
        cls_extra: i32,
        wnd_extra: i32,
        instance: isize,
        icon: isize,
        cursor: isize,
        background: isize,
        menu: *const u16,
        class_name: *const u16,
        icon_sm: isize,
    }

    static RAW_CLASS: [u16; 9] = [
        b'V' as u16,
        b'K' as u16,
        b'b' as u16,
        b'm' as u16,
        b'R' as u16,
        b'a' as u16,
        b'w' as u16,
        b'M' as u16,
        0,
    ];

    unsafe extern "system" fn raw_wndproc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
        if msg == WM_INPUT && MOUSE_ENABLED.load(Ordering::Relaxed) {
            handle_raw_input(lparam);
        }
        let p = host::resolve_proc("user32.dll", "DefWindowProcW");
        match p {
            Some(p) => {
                let def: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize = core::mem::transmute(p);
                def(hwnd, msg, wparam, lparam)
            }
            None => 0,
        }
    }

    /// Own thread with a hidden message-only window that receives raw mouse input, so the
    /// game's message loop (which never delivered `WM_INPUT` to its window) is not involved.
    unsafe extern "system" fn raw_thread(_arg: *mut c_void) -> u32 {
        let r = |m: &str, n: &str| host::resolve_proc(m, n).or_else(|| host::resolve_proc("kernelbase.dll", n));
        let (Some(reg), Some(create), Some(getmsg), Some(disp), Some(modh)) = (
            r("user32.dll", "RegisterClassExW"),
            r("user32.dll", "CreateWindowExW"),
            r("user32.dll", "GetMessageW"),
            r("user32.dll", "DispatchMessageW"),
            r("kernel32.dll", "GetModuleHandleW"),
        ) else {
            viper::log!("kbm mouse      raw window: user32 exports missing");
            return 0;
        };
        let get_module: unsafe extern "system" fn(*const u16) -> isize = core::mem::transmute(modh);
        let register_class: unsafe extern "system" fn(*const WndClassExW) -> u16 = core::mem::transmute(reg);
        let create_window: unsafe extern "system" fn(
            u32,
            *const u16,
            *const u16,
            u32,
            i32,
            i32,
            i32,
            i32,
            isize,
            isize,
            isize,
            *mut c_void,
        ) -> Hwnd = core::mem::transmute(create);
        let get_message: unsafe extern "system" fn(*mut u64, Hwnd, u32, u32) -> i32 = core::mem::transmute(getmsg);
        let dispatch: unsafe extern "system" fn(*const u64) -> isize = core::mem::transmute(disp);
        let inst = get_module(core::ptr::null());
        let class = WndClassExW {
            size: core::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            wndproc: raw_wndproc as *const () as usize as isize,
            cls_extra: 0,
            wnd_extra: 0,
            instance: inst,
            icon: 0,
            cursor: 0,
            background: 0,
            menu: core::ptr::null(),
            class_name: RAW_CLASS.as_ptr(),
            icon_sm: 0,
        };
        register_class(&class);
        // HWND_MESSAGE = -3
        let hwnd = create_window(
            0,
            RAW_CLASS.as_ptr(),
            RAW_CLASS.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            -3,
            0,
            inst,
            core::ptr::null_mut(),
        );
        if hwnd.is_null() {
            viper::log!("kbm mouse      raw window creation failed");
            return 0;
        }
        RAW_WND.store(hwnd as isize, Ordering::Release);
        register_raw_mouse(core::ptr::null_mut());
        let mut msg = [0u64; 6];
        while get_message(msg.as_mut_ptr(), core::ptr::null_mut(), 0, 0) > 0 {
            dispatch(msg.as_ptr());
        }
        0
    }

    /// Makes sure raw mouse input goes to our private window (starting it the first time).
    /// Registration is per process, so it is repeated now and then in case the game replaces it.
    unsafe fn register_raw_mouse(_game_hwnd: Hwnd) {
        resolve_mouse_apis();
        let wnd = RAW_WND.load(Ordering::Acquire);
        if wnd == 0 {
            if !RAW_THREAD_STARTED.swap(true, Ordering::AcqRel) {
                if let Some(ct) = host::resolve_proc("kernel32.dll", "CreateThread") {
                    let create: unsafe extern "system" fn(
                        *mut c_void,
                        usize,
                        unsafe extern "system" fn(*mut c_void) -> u32,
                        *mut c_void,
                        u32,
                        *mut u32,
                    ) -> *mut c_void = core::mem::transmute(ct);
                    create(
                        core::ptr::null_mut(),
                        0,
                        raw_thread,
                        core::ptr::null_mut(),
                        0,
                        core::ptr::null_mut(),
                    );
                }
            }
            return;
        }
        let p = P_REGISTER_RAW.load(Ordering::Acquire);
        if p == 0 {
            viper::log!("kbm mouse      RegisterRawInputDevices not found; mouse look off");
            return;
        }
        let register: unsafe extern "system" fn(*const RawInputDevice, u32, u32) -> i32 = core::mem::transmute(p);
        let device = RawInputDevice {
            usage_page: 0x01, // generic desktop
            usage: 0x02,      // mouse
            flags: 0x100,     // RIDEV_INPUTSINK: deliver even when not the foreground window
            target: wnd as Hwnd,
        };
        let ok = register(&device, 1, core::mem::size_of::<RawInputDevice>() as u32);
        if !SEEN_REG.swap(true, Ordering::Relaxed) {
            viper::log!("kbm mouse      raw input registered to private window: {} (diag build 19)", ok != 0);
        }
    }

    /// Mouse movement goes to our menu's pointer while it is open, else to the camera.
    fn add_mouse(dx: i32, dy: i32) {
        let (x, y) = if OWN_MENU.load(Ordering::Relaxed) {
            (&MENU_DX, &MENU_DY)
        } else {
            (&MOUSE_DX, &MOUSE_DY)
        };
        x.fetch_add(dx, Ordering::Relaxed);
        y.fetch_add(dy, Ordering::Relaxed);
    }

    /// Adds the movement of one `WM_INPUT` mouse message to the pending look delta.
    unsafe fn handle_raw_input(lparam: isize) {
        let p = P_GET_RAW.load(Ordering::Acquire);
        if p == 0 {
            return;
        }
        let get: unsafe extern "system" fn(isize, u32, *mut u8, *mut u32, u32) -> u32 = core::mem::transmute(p);
        // RAWINPUT on x64: 24-byte header, then RAWMOUSE (flags u16 @24, lLastX @36, lLastY @40).
        let mut buf = [0u8; 64];
        let mut size = buf.len() as u32;
        let n = get(lparam, RID_INPUT, buf.as_mut_ptr(), &mut size, 24);
        if n == u32::MAX || n < 44 {
            if !SEEN_MSG.swap(true, Ordering::Relaxed) {
                viper::log!("kbm mouse      WM_INPUT arrived but GetRawInputData returned {n}");
            }
            return;
        }
        let kind = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        let flags = u16::from_le_bytes([buf[24], buf[25]]);
        let rx = i32::from_le_bytes([buf[36], buf[37], buf[38], buf[39]]);
        let ry = i32::from_le_bytes([buf[40], buf[41], buf[42], buf[43]]);
        if !SEEN_MSG.swap(true, Ordering::Relaxed) {
            viper::log!("kbm mouse      first WM_INPUT: type={kind} flags={flags:#x} x={rx} y={ry}");
        }
        if kind != 0 {
            return; // not RIM_TYPEMOUSE
        }
        let (dx, dy) = if flags & 1 != 0 {
            // MOUSE_MOVE_ABSOLUTE (remote desktop, VMs, some streaming tools): 0..65535 over
            // the screen, so use the change since the last event, scaled to roughly pixels.
            let (lx, ly) = (ABS_LAST_X.swap(rx, Ordering::Relaxed), ABS_LAST_Y.swap(ry, Ordering::Relaxed));
            if lx == i32::MIN {
                (0, 0)
            } else {
                (((rx - lx) as i64 * 3 / 100) as i32, ((ry - ly) as i64 * 3 / 100) as i32)
            }
        } else {
            (rx, ry)
        };
        if dx == 0 && dy == 0 {
            return;
        }
        STAT_RAW.fetch_add(1, Ordering::Relaxed);
        if !SEEN_RAW.swap(true, Ordering::Relaxed) {
            viper::log!("kbm mouse      first raw mouse movement received ({dx},{dy})");
        }
        if PLAYING.load(Ordering::Relaxed) || OWN_MENU.load(Ordering::Relaxed) {
            add_mouse(dx, dy);
            note_kbm_active();
        } else {
            STAT_GATED.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Seconds since the previous call with this `last` (the frame time).
    fn frame_dt(last: &AtomicU64) -> f32 {
        const FALLBACK: f32 = 1.0 / 60.0;
        let (qpc, freq) = (P_QPC.load(Ordering::Acquire), QPC_FREQ.load(Ordering::Acquire));
        if qpc == 0 || freq == 0 {
            return FALLBACK;
        }
        let mut now = 0i64;
        // SAFETY: `qpc` is the resolved `QueryPerformanceCounter`.
        unsafe {
            let f: unsafe extern "system" fn(*mut i64) -> i32 = core::mem::transmute(qpc);
            f(&mut now);
        }
        let last = last.swap(now as u64, Ordering::Relaxed);
        if last == 0 || now as u64 <= last {
            return FALLBACK;
        }
        (now as u64 - last) as f32 / freq as f32
    }

    /// How far the mouse moved since the last time.
    fn take_mouse() -> [i32; 2] {
        let by = [&MOUSE_DX, &MOUSE_DY].map(|v| v.swap(0, Ordering::Relaxed));
        if by[0].unsigned_abs() + by[1].unsigned_abs() >= 3 {
            MOUSE_MOVED_MS.store(viper::__private::rt::sys::now_ms(), Ordering::Relaxed);
        }
        by
    }

    /// Turns one frame of mouse movement into right-stick values (`-1.0..=1.0`). The stick sets a
    /// turn *speed*, so the movement is divided by the frame time: the same mouse motion turns the
    /// camera the same amount at 20 fps and at 120 fps.
    fn mouse_to_stick(dx: i32, dy: i32, dt: f32) -> (f32, f32) {
        let sens = f32::from_bits(MOUSE_SENS.load(Ordering::Relaxed));
        let dz = f32::from_bits(MOUSE_DEADZONE.load(Ordering::Relaxed));
        let k = sens / (MOUSE_FULL_SPEED * dt);
        STAT_SUMX.fetch_add(dx, Ordering::Relaxed);
        STAT_SUMY.fetch_add(dy, Ordering::Relaxed);
        STAT_MAXD.fetch_max(dx.unsigned_abs().max(dy.unsigned_abs()), Ordering::Relaxed);
        let aiming = AIMING.load(Ordering::Relaxed);
        let cap = if aiming { mf(&MOUSE_AIM_OVERDRIVE) } else { 1.0 };
        let shape = |v: f32| {
            let m = fabs(v);
            if m == 0.0 {
                return 0.0;
            }
            let m = if m > cap { cap } else { m };
            let m = dz + (1.0 - dz) * m;
            if v < 0.0 {
                -m
            } else {
                m
            }
        };
        let accel = if aiming { mf(&MOUSE_AIM_ACCEL) } else { mf(&MOUSE_ACCEL) };
        let acc = |v: f32| v * (1.0 + accel * fabs(v));
        let sx = shape(acc(dx as f32 * k));
        // The title's stick Y has up = -1 (as the left stick does), and a mouse moved up has dy < 0.
        let sy = shape(acc(dy as f32 * k * mf(&MOUSE_Y_GAIN)));
        (sx, if MOUSE_INVERT.load(Ordering::Relaxed) { -sy } else { sy })
    }

    /// Keeps the cursor inside the game window (and hidden) while playing; frees it otherwise.
    fn update_mouse_capture(want: bool) {
        if !MOUSE_ENABLED.load(Ordering::Relaxed) {
            return;
        }
        let clip = P_CLIP_CURSOR.load(Ordering::Acquire);
        if clip == 0 {
            return;
        }
        // SAFETY: the pointers are the resolved user32 exports; `hwnd` is the window we subclassed.
        unsafe {
            let clip: unsafe extern "system" fn(*const Rect) -> i32 = core::mem::transmute(clip);
            let hwnd = HOOKED_HWND.load(Ordering::Relaxed) as Hwnd;
            let get_rect = P_GET_CLIENT_RECT.load(Ordering::Acquire);
            let to_screen = P_CLIENT_TO_SCREEN.load(Ordering::Acquire);
            if want && !hwnd.is_null() && get_rect != 0 && to_screen != 0 {
                let get_rect: unsafe extern "system" fn(Hwnd, *mut Rect) -> i32 = core::mem::transmute(get_rect);
                let to_screen: unsafe extern "system" fn(Hwnd, *mut Point) -> i32 = core::mem::transmute(to_screen);
                let mut rc = Rect {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                if get_rect(hwnd, &mut rc) != 0 && rc.right > rc.left && rc.bottom > rc.top {
                    let mut tl = Point { x: rc.left, y: rc.top };
                    let mut br = Point { x: rc.right, y: rc.bottom };
                    to_screen(hwnd, &mut tl);
                    to_screen(hwnd, &mut br);
                    let screen = Rect {
                        left: tl.x,
                        top: tl.y,
                        right: br.x,
                        bottom: br.y,
                    };
                    clip(&screen);
                    MOUSE_CAPTURING.store(true, Ordering::Relaxed);
                    // Fallback for when WM_INPUT never reaches us: read how far the cursor
                    // moved from the window centre, then put it back (classic mouse-look).
                    let (g, s) = (P_GET_CURSOR_POS.load(Ordering::Acquire), P_SET_CURSOR_POS.load(Ordering::Acquire));
                    if POLL_FALLBACK && g != 0 && s != 0 && (PLAYING.load(Ordering::Relaxed) || OWN_MENU.load(Ordering::Relaxed)) {
                        let get: unsafe extern "system" fn(*mut Point) -> i32 = core::mem::transmute(g);
                        let set: unsafe extern "system" fn(i32, i32) -> i32 = core::mem::transmute(s);
                        let (cx, cy) = ((screen.left + screen.right) / 2, (screen.top + screen.bottom) / 2);
                        let mut p = Point { x: cx, y: cy };
                        if get(&mut p) != 0 && !SEEN_RAW.load(Ordering::Relaxed) {
                            if POLL_INIT.swap(true, Ordering::Relaxed) {
                                // Movement since the previous reading. Jumps over 600 counts in
                                // one tick are the game or an edge re-centre warping the cursor,
                                // not the mouse, so they are ignored.
                                let dx = p.x - POLL_LAST_X.load(Ordering::Relaxed);
                                let dy = p.y - POLL_LAST_Y.load(Ordering::Relaxed);
                                if (dx != 0 || dy != 0) && dx.abs() <= 600 && dy.abs() <= 600 {
                                    STAT_RAW.fetch_add(1, Ordering::Relaxed);
                                    if !SEEN_POLL.swap(true, Ordering::Relaxed) {
                                        viper::log!("kbm mouse      first polled cursor movement ({dx},{dy}); raw input silent");
                                    }
                                    add_mouse(dx, dy);
                                }
                            }
                            POLL_LAST_X.store(p.x, Ordering::Relaxed);
                            POLL_LAST_Y.store(p.y, Ordering::Relaxed);
                            // Keep the cursor away from the clip edge (where it would stop
                            // producing movement) by moving it back to the centre.
                            const M: i32 = 150;
                            if p.x < screen.left + M || p.x > screen.right - M || p.y < screen.top + M || p.y > screen.bottom - M {
                                set(cx, cy);
                                let mut q = Point { x: cx, y: cy };
                                if get(&mut q) == 0 {
                                    q = Point { x: cx, y: cy };
                                }
                                POLL_LAST_X.store(q.x, Ordering::Relaxed);
                                POLL_LAST_Y.store(q.y, Ordering::Relaxed);
                            }
                        }
                    }
                    return;
                }
            }
            POLL_INIT.store(false, Ordering::Relaxed);
            if MOUSE_CAPTURING.swap(false, Ordering::Relaxed) {
                clip(core::ptr::null());
            }
        }
    }

    // Lock-free ring of ActionRows for `select_row_for_state` (no_std replacement for thread_local!).
    const ROW_RING_SLOTS: usize = 64;
    struct SyncRow(UnsafeCell<ActionRow>);
    unsafe impl Sync for SyncRow {}
    static ROW_RING: [SyncRow; ROW_RING_SLOTS] = [const { SyncRow(UnsafeCell::new([0; 12])) }; ROW_RING_SLOTS];
    static ROW_NEXT: AtomicUsize = AtomicUsize::new(0);

    #[inline]
    fn fabs(x: f32) -> f32 {
        f32::from_bits(x.to_bits() & 0x7FFF_FFFF)
    }

    #[inline]
    fn further(a: f32, b: f32) -> f32 {
        if fabs(b) > fabs(a) {
            b
        } else {
            a
        }
    }

    /// Whether what the reported controller does with one of [`GATES`] is a controller's, not the
    /// launcher's copy of a key or of the mouse. Once per tick for each.
    fn admit(slot: usize, down: bool, mouse: bool, stale: bool, what: &str) -> Gate {
        let bits = if stale { 0 } else { AROUND.load(Ordering::Relaxed) };
        let around = Around {
            busy: bits & 1 != 0 || mouse,
            shut: bits & 2 != 0,
            typing: bits & 4 != 0,
        };
        let was = Gate::from(GATES[slot].load(Ordering::Relaxed));
        let now = gate(was, down, around);
        GATES[slot].store(now as u8, Ordering::Relaxed);
        // A key the mod has no use for may have done it.
        if now.passes() && !was.passes() && !MESSAGES.any() {
            note_pad_active(what);
        }
        now
    }

    /// The part of a trigger or stick position that is a controller's.
    fn admit_value(slot: usize, value: f32, down: bool, mouse: bool, what: &str) -> f32 {
        match admit(slot, down, mouse, false, what) {
            Gate::Real => value,
            // Not far enough to count as used: only while no key can be behind it.
            Gate::Up if AROUND.load(Ordering::Relaxed) & 3 == 0 && !mouse => value,
            _ => 0.0,
        }
    }

    /// Switches prompts to controller glyphs; logs why when it changes.
    fn note_pad_active(why: &str) {
        if KBM_ACTIVE.swap(false, Ordering::Relaxed) {
            viper::log!("kbm glyphs -> controller ({why})");
        }
    }

    fn note_kbm_active() {
        if !KBM_ACTIVE.load(Ordering::Relaxed) {
            viper::log!("kbm glyphs -> keyboard");
        }
        KBM_ACTIVE.store(true, Ordering::Relaxed);
    }

    /// XInput slots seen connected (bit per user index), the last packet number of each, and when
    /// the disconnected slots were last probed (`XInputGetState` on an empty slot is slow, so those
    /// are probed every `XINPUT_RESCAN_MS` only).
    static XINPUT_CONNECTED: AtomicU32 = AtomicU32::new(0);
    static XINPUT_PACKETS: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
    static XINPUT_SCANNED_MS: AtomicU64 = AtomicU64::new(0);
    const XINPUT_RESCAN_MS: u64 = 2000;

    /// Switches prompts to Xbox glyphs when a physical XInput controller reports new input. The
    /// game-side button writes can't tell a pad's A from VIctory's keyboard fallback pressing it, and
    /// the pause menu and Photo Studio are driven by buttons and the D-pad only, so without this the
    /// keycaps stayed there for a controller player.
    fn poll_xinput_activity() {
        let now = viper::__private::rt::sys::now_ms();
        let rescan = now.saturating_sub(XINPUT_SCANNED_MS.load(Ordering::Relaxed)) >= XINPUT_RESCAN_MS;
        if rescan {
            XINPUT_SCANNED_MS.store(now, Ordering::Relaxed);
        }
        let mut connected = XINPUT_CONNECTED.load(Ordering::Relaxed);
        for slot in 0..4u32 {
            let bit = 1u32 << slot;
            if connected & bit == 0 && !rescan {
                continue;
            }
            let Some(st) = host::xinput_get_state(slot) else {
                connected &= !bit;
                continue;
            };
            connected |= bit;
            let last = XINPUT_PACKETS[slot as usize].swap(st.packet_number, Ordering::Relaxed);
            if last != st.packet_number && crate::kbm::xinput_shows_pad(&st.gamepad) {
                note_pad_active("controller input");
            }
        }
        XINPUT_CONNECTED.store(connected, Ordering::Relaxed);
    }

    unsafe fn resolve_action_ids(base: usize) -> [Option<usize>; ACTION_COUNT] {
        let mut resolved = [None; ACTION_COUNT];
        for a in SemAction::all() {
            resolved[a as usize] = a.known_id();
        }

        let table = (base + ACTION_HASH_TABLE) as *const u8;
        let h_enter = viper::hash::joaat("INPUT_ENTER");
        let h_attack = viper::hash::joaat("INPUT_ATTACK");
        let h_aim = viper::hash::joaat("INPUT_AIM");
        let h_melee = viper::hash::joaat("INPUT_MELEE_ATTACK");
        let h_map = viper::hash::joaat("INPUT_MAP");

        let mut found_layout = None;
        'outer: for stride in [4usize, 8, 12, 16, 20, 24, 32, 40, 48] {
            for field_off in (0..stride).step_by(4) {
                let read_at = |id: usize| -> u32 { table.add(id * stride + field_off).cast::<u32>().read_unaligned() };
                if read_at(ID_ENTER) == h_enter
                    && read_at(ID_ATTACK) == h_attack
                    && read_at(ID_AIM) == h_aim
                    && read_at(ID_MELEE_ATTACK) == h_melee
                    && read_at(ID_MAP) == h_map
                {
                    found_layout = Some((stride, field_off));
                    break 'outer;
                }
            }
        }

        let Some((stride, field_off)) = found_layout else {
            viper::log!("kbm            action hash table layout not matched; using verified baseline IDs only");
            return resolved;
        };

        const MAX_SCAN: usize = 0x300;
        let mut table_hashes = Vec::with_capacity(MAX_SCAN);
        for id in 0..MAX_SCAN {
            let h = table.add(id * stride + field_off).cast::<u32>().read_unaligned();
            table_hashes.push(h);
        }

        let mut count = 0usize;
        for a in SemAction::all() {
            if resolved[a as usize].is_none() {
                'names: for name in a.names() {
                    let target = viper::hash::joaat(name);
                    if let Some(id) = table_hashes.iter().position(|&h| h == target) {
                        resolved[a as usize] = Some(id);
                        break 'names;
                    }
                }
            }
            if resolved[a as usize].is_some() {
                count += 1;
            } else if trace_enabled() {
                viper::log!("kbm trace      unresolved action {:?} ({:?})", a, a.names());
            }
        }
        viper::log!("kbm            resolved {count}/{ACTION_COUNT} semantic CControl actions (table stride {stride}, off {field_off})");
        resolved
    }

    unsafe extern "system" fn wheel_wndproc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
        let high = (wparam >> 16) as u16;
        match msg {
            WM_MOUSEWHEEL => {
                WHEEL_ACCUM.fetch_add(i32::from(high as i16), Ordering::Relaxed);
                note_kbm_active();
            }
            WM_KILLFOCUS => MESSAGES.clear(),
            // Down and up, and the same with Alt held.
            0x100 | 0x101 | 0x104 | 0x105 => MESSAGES.key(wparam, lparam, msg & 1 == 0),
            // Left, right, middle: down, up, down for the second time. Then the side buttons.
            0x201..=0x209 => {
                let button = [0x01, 0x02, 0x04][(msg as usize - 0x201) / 3];
                MESSAGES.button(button, (msg - 0x201) % 3 != 1);
            }
            0x20B..=0x20D => MESSAGES.button(if high == 1 { 0x05 } else { 0x06 }, msg != 0x20C),
            // Alt alone would open the window's own menu, and the game would stand still.
            WM_SYSCOMMAND if wparam & 0xFFF0 == SC_KEYMENU => return 0,
            _ => {}
        }
        if MOUSE_ENABLED.load(Ordering::Relaxed) {
            if msg == WM_INPUT {
                handle_raw_input(lparam);
            } else if msg == WM_SETCURSOR && MOUSE_CAPTURING.load(Ordering::Relaxed) && (lparam as usize & 0xFFFF) == HTCLIENT {
                // Hide the cursor over the client area while the mouse is steering the camera.
                let p = P_SET_CURSOR.load(Ordering::Acquire);
                if p != 0 {
                    let set: unsafe extern "system" fn(*mut c_void) -> *mut c_void = core::mem::transmute(p);
                    set(core::ptr::null_mut());
                    return 1;
                }
            }
        }
        let window = WINDOWS.iter().find(|w| w.0.load(Ordering::Acquire) == hwnd as isize);
        let prev = window.map_or(0, |w| w.1.load(Ordering::Acquire));
        let result = host::call_window_proc(prev, hwnd, msg, wparam, lparam);
        if let (WM_NCDESTROY, Some(w)) = (msg, window) {
            // The last message: Windows may give this handle to another window.
            w.0.store(0, Ordering::Release);
        }
        result
    }

    const WM_KILLFOCUS: u32 = 0x0008;
    const WM_NCDESTROY: u32 = 0x0082;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_KEYMENU: usize = 0xF100;

    /// Sees the messages of the window that is in front, from now on.
    fn hook_window(hwnd: Hwnd) {
        let h = hwnd as isize;
        HOOKED_HWND.store(h, Ordering::Relaxed);
        if WINDOWS.iter().any(|w| w.0.load(Ordering::Acquire) == h) {
            return;
        }
        // SAFETY: subclassing our own foreground window, chaining to its previous WNDPROC.
        unsafe {
            let prev = host::get_window_long_ptr(hwnd, GWLP_WNDPROC);
            let Some(w) = WINDOWS.iter().find(|w| w.0.load(Ordering::Acquire) == 0).filter(|_| prev != 0) else {
                return;
            };
            w.1.store(prev, Ordering::Release);
            w.0.store(h, Ordering::Release);
            host::set_window_long_ptr(hwnd, GWLP_WNDPROC, wheel_wndproc as *const () as usize as isize);
            if MOUSE_ENABLED.load(Ordering::Relaxed) {
                register_raw_mouse(hwnd);
            }
        }
    }

    // --- Test-only injected input (`test_input.rs`; off unless VIPER_KBM_TEST_INPUT=1) ---------
    static TEST_ON: AtomicBool = AtomicBool::new(false);
    static TEST_BLOCK: crate::test_input::Block = crate::test_input::Block::new();
    /// The last post taken, the keys it holds and until when (this mod's clock). Only the pad
    /// update thread touches these.
    static TEST_SEQ: AtomicU32 = AtomicU32::new(0);
    static TEST_KEYS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    static TEST_UNTIL: AtomicU64 = AtomicU64::new(0);
    static TEST_INJECTED: AtomicBool = AtomicBool::new(false);

    /// Turns the injected-input hook on and publishes its block. Returns whether a driver can find it.
    pub(crate) fn enable_test_input() -> bool {
        TEST_SEQ.store(TEST_BLOCK.seq.load(Ordering::Acquire), Ordering::Relaxed);
        TEST_ON.store(true, Ordering::Release);
        crate::test_input::publish(&TEST_BLOCK)
    }

    /// The injected keys held now, and the wheel detents of a post taken this tick.
    fn test_injected() -> ([u64; 4], i32) {
        let now = viper::__private::rt::sys::now_ms();
        let mut wheel = 0;
        if let Some((seq, keys, hold, w)) = TEST_BLOCK.take(TEST_SEQ.load(Ordering::Relaxed)) {
            TEST_SEQ.store(seq, Ordering::Relaxed);
            for (slot, k) in TEST_KEYS.iter().zip(keys) {
                slot.store(k, Ordering::Relaxed);
            }
            TEST_UNTIL.store(now + u64::from(hold), Ordering::Relaxed);
            wheel = w;
        }
        if now >= TEST_UNTIL.load(Ordering::Relaxed) {
            return ([0; 4], wheel);
        }
        ([0, 1, 2, 3].map(|i| TEST_KEYS[i].load(Ordering::Relaxed)), wheel)
    }

    /// Reports one tick's decision to the test block (only with the hook on).
    fn test_report(ctx: PlayContext, raw: &InputState, plan: &TickPlan, focused: bool) {
        let b = &TEST_BLOCK;
        b.ctx.store(encode_ctx(ctx), Ordering::Relaxed);
        b.actions.store(plan.actions, Ordering::Relaxed);
        b.pad_buttons.store(plan.pad_buttons, Ordering::Relaxed);
        use crate::test_input::*;
        let flags = if plan.right_trigger { F_RIGHT_TRIGGER } else { 0 }
            | if plan.left_trigger { F_LEFT_TRIGGER } else { 0 }
            | if plan.stick_y.is_some() { F_STICK_Y } else { 0 }
            | if ctx != PlayContext::Menu { F_GAMEPLAY } else { 0 }
            | if focused { F_FOCUSED } else { 0 }
            | if TEST_INJECTED.load(Ordering::Relaxed) { F_INJECTED } else { 0 };
        b.flags.store(flags, Ordering::Relaxed);
        b.stick_x.store(plan.stick_x.to_bits(), Ordering::Relaxed);
        b.stick_y.store(plan.stick_y.unwrap_or(0.0).to_bits(), Ordering::Relaxed);
        for (slot, k) in b.seen_keys.iter().zip(raw.vk_bits) {
            slot.store(k, Ordering::Relaxed);
        }
        b.ticks.fetch_add(1, Ordering::Release);
    }

    /// The keys and mouse buttons that are down, and how far the wheel moved since the last tick.
    /// `None`: the game isn't in front.
    fn sample_inputs(bindings: &KeyBindings, keys: &mut Keys, now: u64) -> Option<(KeySet, i32)> {
        let test = TEST_ON.load(Ordering::Relaxed);
        // The menu's own window isn't the game: no keys for the game while it is in front.
        let focused = host::focused_window().filter(|&h| !crate::window::is_ours(h));
        if focused.is_none() && !test {
            WHEEL_ACCUM.store(0, Ordering::Relaxed);
            return None;
        }
        let (mut down, mut moved) = ([0u64; 4], 0);
        if let Some(hwnd) = focused {
            hook_window(hwnd);
            // The game or another mod may register its own raw-mouse target later, which silently replaces
            // ours; claim it again about once a second (WM_INPUT still chains to the game's wndproc).
            if MOUSE_ENABLED.load(Ordering::Relaxed)
                && !THEIR_MOUSE.load(Ordering::Relaxed)
                && REREG_TICKS.fetch_add(1, Ordering::Relaxed) % REREG_EVERY == REREG_EVERY - 1
            {
                // SAFETY: same call as the initial registration, on the hooked window.
                unsafe { register_raw_mouse(hwnd) };
            }
            moved = WHEEL_ACCUM.swap(0, Ordering::Relaxed);
            let swapped = buttons_swapped();
            let mut seen = [0u64; 4];
            for &vk in bindings.all_binds().iter().flat_map(|bind| bind.vks()) {
                if has(&seen, vk) {
                    continue;
                }
                put(&mut seen, vk, true);
                // Windows tells of the left button itself here, not of the one that clicks.
                let button = if swapped && matches!(vk, 1 | 2) { 3 - vk } else { vk };
                if keys.key(vk, host::async_key_down(i32::from(button)), &MESSAGES, now) {
                    put(&mut down, vk, true);
                }
            }
        }
        if test {
            // Test hook: the driver's keys go in as if they were down on the keyboard.
            let (injected, wheel) = test_injected();
            for (w, k) in down.iter_mut().zip(injected) {
                *w |= k;
            }
            moved += 120 * wheel;
            TEST_INJECTED.store(injected != [0; 4] || wheel != 0, Ordering::Relaxed);
        }
        Some((down, moved))
    }

    /// Whether the player has the mouse buttons the other way round in Windows.
    fn buttons_swapped() -> bool {
        const SM_SWAPBUTTON: i32 = 23;
        static METRICS: AtomicUsize = AtomicUsize::new(0);
        // SAFETY: only reads the host's export tables, then calls `GetSystemMetrics`.
        unsafe {
            if METRICS.load(Ordering::Relaxed) == 0 {
                let Some(p) = host::resolve_proc("user32.dll", "GetSystemMetrics") else {
                    return false;
                };
                METRICS.store(p as usize, Ordering::Relaxed);
            }
            let f: unsafe extern "system" fn(i32) -> i32 = core::mem::transmute(METRICS.load(Ordering::Relaxed));
            f(SM_SWAPBUTTON) != 0
        }
    }

    unsafe fn active_action_state(base: usize, action_id: usize) -> Option<*const u8> {
        let pad = (base + PAD_ONE) as *const u8;
        let binding_offset = 0x2A50 + 4 * action_id;
        let (actions, scheme, index, binding_scheme) = (
            pad.add(0x308).cast::<*const u8>().read_unaligned(),
            pad.add(0x2A45).read(),
            pad.add(binding_offset).cast::<u16>().read_unaligned(),
            pad.add(binding_offset + 2).read(),
        );
        if actions.is_null() || index == 0 || binding_scheme == 0 {
            return None;
        }
        let resolve: unsafe extern "system" fn(*const u8, u8, u16, u8) -> *const u8 = core::mem::transmute(base + RESOLVE_ACTION);
        let action = resolve(actions, scheme, index, binding_scheme);
        (!action.is_null() && action.add(0x158).read() & 2 != 0).then(|| action.wrapping_add(0xD0))
    }

    unsafe fn scope_active(base: usize) -> bool {
        let index = (base + RENDER_SNAPSHOT_INDEX) as *const u32;
        let snapshots = (base + RENDER_SNAPSHOTS) as *const u8;
        let slot = index.read_volatile();
        if slot > 1 {
            return false;
        }
        let offset = slot as usize * SNAPSHOT_STRIDE + SIGHT_FLAGS;
        let flags = snapshots.add(offset).read_volatile();
        flags & 1 != 0 && index.read_volatile() == slot
    }

    unsafe fn ped_is_armed(base: usize, player: *const u8) -> bool {
        let get_weapons: unsafe extern "system" fn(u32) -> *const u8 = core::mem::transmute(base + PED_WEAPONS);
        let weapon_in_hand: unsafe extern "system" fn(*const u8, u32) -> *const u8 = core::mem::transmute(base + READ_HAND_WEAPON);
        let player_id = player.add(0x9C).cast::<u32>().read_unaligned();
        let weapons = get_weapons(player_id);
        if weapons.is_null() {
            return false;
        }
        let hands = weapons.add(0x1410);
        for slot in [0u32, 1u32] {
            let item = weapon_in_hand(hands, slot);
            if item.is_null() {
                continue;
            }
            let id = item.add(0x20).cast::<u32>().read_unaligned();
            let def = item.add(0x10).cast::<*const u8>().read_unaligned();
            let group = if def.is_null() {
                0
            } else {
                def.add(0x2C).cast::<u32>().read_unaligned()
            };
            if weapon_group(id, group) == HandWeapon::Firearm {
                return true;
            }
        }
        false
    }

    fn plausible_ptr(p: usize) -> bool {
        (0x1_0000..0x7FFF_FFFF_0000).contains(&p) && p & 7 == 0
    }

    /// `(index, scheme)` the pad's binding table holds for `action_id` (the form HUD prompts store).
    unsafe fn binding_of(base: usize, action_id: usize) -> (u16, u8) {
        let p = (base + PAD_ONE + 0x2A50 + 4 * action_id) as *const u8;
        (p.cast::<u16>().read_unaligned(), p.add(2).read())
    }

    /// The action id whose binding is `(index, scheme)`, if any.
    pub(crate) unsafe fn action_id_for(base: usize, index: u16, scheme: u8) -> Option<usize> {
        if index == 0 || scheme == 0 {
            return None;
        }
        (0..ACTION_TABLE_LEN).find(|&id| binding_of(base, id) == (index, scheme))
    }

    /// `joaat("INPUT_...")` of `action_id`, from the game's static action-name table.
    pub(crate) unsafe fn action_name_hash(base: usize, action_id: usize) -> u32 {
        if action_id >= ACTION_TABLE_LEN {
            return 0;
        }
        ((base + ACTION_HASH_TABLE + 4 * action_id) as *const u32).read_unaligned()
    }

    /// Calls `f(entry)` for every HUD prompt entry the game is showing this frame.
    pub(crate) unsafe fn for_each_live_prompt(base: usize, mut f: impl FnMut(*mut u8)) {
        let hud = ((base + hud::PROMPT_HUD) as *const usize).read_volatile();
        if !plausible_ptr(hud) {
            return;
        }
        let count = ((hud + hud::LIST_COUNT) as *const u32).read_volatile();
        let data = ((hud + hud::LIST_DATA) as *const usize).read_volatile();
        if count == 0 || count > hud::MAX_ENTRIES || !plausible_ptr(data) {
            return;
        }
        for i in 0..count as usize {
            let e = (data + i * hud::ENTRY_SIZE) as *mut u8;
            let owner = e.add(hud::ENTRY_OWNER).cast::<i32>().read_volatile();
            let submitted = e.add(hud::ENTRY_SUBMITTED).read_volatile();
            if owner != -1 && submitted & 1 != 0 {
                f(e);
            }
        }
    }

    /// The `(index, scheme)` actions of one HUD prompt entry.
    pub(crate) unsafe fn prompt_actions(e: *const u8) -> impl Iterator<Item = (u16, u8)> {
        let n = e
            .add(hud::ENTRY_ACTION_COUNT)
            .cast::<i32>()
            .read_volatile()
            .clamp(0, hud::MAX_ACTIONS);
        let list = e.add(hud::ENTRY_ACTIONS);
        (0..n as usize).map(move |i| {
            let a = list.add(4 * i);
            (a.cast::<u16>().read_unaligned(), a.add(2).read())
        })
    }

    /// Reads which of the actions we care about have a prompt on screen right now.
    unsafe fn read_prompt_state(base: usize) -> PromptState {
        let watched = [
            ID_CELLPHONE_CANCEL,
            ID_PICKUP,
            ID_PICKUP_CARRIABLE,
            ID_PICKUP_CARRIABLE2,
            ID_PICKUP_CARRIABLE_FROM_PARENT,
        ];
        let bindings = watched.map(|id| (id, binding_of(base, id)));
        let mut state = PromptState::default();
        let mut trace_sig = 0u64;
        for_each_live_prompt(base, |e| {
            for (index, scheme) in prompt_actions(e) {
                if index == 0 || scheme == 0 {
                    continue;
                }
                trace_sig = trace_sig.rotate_left(13) ^ (u64::from(index) << 8 | u64::from(scheme));
                for &(id, bound) in &bindings {
                    if bound == (index, scheme) {
                        state.note_action(id);
                    }
                }
            }
        });
        if trace_enabled() {
            static LAST: AtomicU64 = AtomicU64::new(0);
            if LAST.swap(trace_sig, Ordering::Relaxed) != trace_sig {
                let mut ids: Vec<(usize, u32)> = Vec::new();
                for_each_live_prompt(base, |e| {
                    for (index, scheme) in prompt_actions(e) {
                        if let Some(id) = action_id_for(base, index, scheme) {
                            ids.push((id, action_name_hash(base, id)));
                        }
                    }
                });
                viper::log!("kbm trace      hud prompts {state:?} actions(id, name hash)={ids:x?}");
            }
        }
        state
    }

    /// What the player is doing, and where the aircraft is if that is flying one.
    unsafe fn read_play_context(base: usize) -> (PlayContext, Option<fly::Pose>) {
        let player = ((base + LOCAL_PLAYER) as *const *const u8).read();
        if player.is_null() {
            return (PlayContext::Menu, None);
        }
        let gameplay_pad: unsafe extern "system" fn(*const u8, u8) -> *const u8 = core::mem::transmute(base + GAMEPLAY_PAD_OF_PED);
        if gameplay_pad(player, 1) as usize != base + PAD_ONE {
            return (PlayContext::Menu, None);
        }
        let vehicle_of: unsafe extern "system" fn(u32) -> *const u8 = core::mem::transmute(base + VEHICLE_OF_PED);
        let player_id = player.add(0x9C).cast::<u32>().read_unaligned();
        let vehicle = vehicle_of(player_id);
        if !vehicle.is_null() {
            let driver_of: unsafe extern "system" fn(u32) -> *const u8 = core::mem::transmute(base + DRIVER_OF_VEHICLE);
            let veh_id = vehicle.add(0x9C).cast::<u32>().read_unaligned();
            let is_driver = driver_of(veh_id) == player;
            let vehicle_kind = vehicle.add(0xFA).read();
            let ctx = PlayContext::Vehicle { is_driver, vehicle_kind };
            return (ctx, ctx.flies().then(|| pose_of(vehicle, veh_id, vehicle_kind)));
        }
        let armed = ped_is_armed(base, player);
        let scoped = scope_active(base);
        (PlayContext::OnFoot { armed, scoped }, None)
    }

    unsafe fn pose_of(aircraft: *const u8, id: u32, kind: u8) -> fly::Pose {
        use viper::__private::rt::engine;
        let [right, forward, up] = engine::basis(aircraft as usize);
        let at = engine::position(aircraft as usize);
        fly::Pose {
            id,
            craft: match kind {
                HELICOPTER => fly::Craft::Helicopter,
                BLIMP => fly::Craft::Blimp,
                _ => fly::Craft::Plane,
            },
            wing: right.z,
            nose: forward.z,
            roof: up.z,
            at: [at.x, at.y, at.z],
        }
    }

    /// The device we act as, because the launcher reports no controller at all (0: it does).
    static STAND_IN: AtomicUsize = AtomicUsize::new(0);
    static FIRST_DEVICE: AtomicUsize = AtomicUsize::new(0);
    static NO_PAD_SINCE: AtomicU64 = AtomicU64::new(0);
    const NO_PAD_MS: u64 = 5000;

    /// Whether there has been no controller for a while: keys need one to go through, so the first
    /// device becomes one.
    fn act_as_controller(id: usize, connected: bool) -> bool {
        if connected {
            NO_PAD_SINCE.store(0, Ordering::Relaxed);
            if STAND_IN.swap(0, Ordering::Relaxed) != 0 {
                DEVICE_OWNER.store(0, Ordering::Release);
                viper::log!("kbm            a controller showed up; keys go through that");
            }
            return false;
        }
        if FIRST_DEVICE
            .compare_exchange(0, id, Ordering::AcqRel, Ordering::Acquire)
            .is_err_and(|first| first != id)
        {
            return false;
        }
        let now = viper::__private::rt::sys::now_ms();
        let since = NO_PAD_SINCE.load(Ordering::Relaxed);
        if since == 0 {
            NO_PAD_SINCE.store(now.max(1), Ordering::Relaxed);
            return false;
        }
        if now < since + NO_PAD_MS {
            return false;
        }
        if STAND_IN.swap(id, Ordering::Relaxed) != id {
            viper::log!("kbm            the launcher reports no controller; VI Keys tells the game there is one, so keys work");
        }
        true
    }

    /// Where the left stick and the triggers are until the next tick.
    fn move_stick(stick: fly::Stick) {
        for (at, v) in [
            (&TICK_STICK_X, stick.x),
            (&TICK_STICK_Y, stick.y),
            (&TICK_RIGHT_TRIGGER, stick.up),
            (&TICK_LEFT_TRIGGER, stick.down),
        ] {
            at.store(v.to_bits(), Ordering::Release);
        }
    }

    /// Nothing from the keyboard reaches the game.
    fn let_go() {
        free_move::moves(false, false, false, 0);
        PREV_MASK.store(0, Ordering::Relaxed);
        CUR_MASK.store(0, Ordering::Release);
        TICK_PAD_BUTTONS.store(0, Ordering::Release);
        move_stick(fly::Stick::default());
        PLAYING.store(false, Ordering::Release);
        WRITES_SINCE_TICK.store(0, Ordering::Relaxed);
        update_mouse_capture(false);
    }

    unsafe extern "system" fn observe_pad_update(device: *mut u8, connected: u8) {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let native: unsafe extern "system" fn(*mut u8, u8) = core::mem::transmute(base + WRITE_PAD_CONNECTED as usize);
        let id = device as usize;
        let acting = act_as_controller(id, connected != 0);
        native(device, if acting { 1 } else { connected });

        if connected == 0 && !acting {
            if DEVICE_OWNER.compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                let_go();
            }
            return;
        }
        if DEVICE_OWNER
            .compare_exchange(0, id, Ordering::AcqRel, Ordering::Acquire)
            .is_err_and(|owner| owner != id)
        {
            return;
        }
        tick(base);
        if acting {
            // The game may stop here for a device that isn't there: write what it would.
            for button in 0x2..=0xF {
                write_button(device, button, 0);
            }
            write_left_trigger(device, 0, 0.0, 0.125, 1.0);
            write_right_trigger(device, 1, 0.0, 0.125, 1.0);
            write_left_stick(device, 0.0, 0.0);
            if MOUSE_ENABLED.load(Ordering::Relaxed) {
                write_right_stick(device, 0.0, 0.0);
            }
            WRITES_SINCE_TICK.store(0, Ordering::Relaxed);
        }
    }

    /// Reads the keyboard and the game, and decides what the controller does until the next time.
    unsafe fn tick(base: usize) {
        reload_keys();
        let bindings = active_bindings();
        // SAFETY: only this function touches it, for the one device that owns the input.
        let t = &mut *TICK.0.get();
        let now = t.clock.tick(viper::__private::rt::sys::now_ms());
        let Some((keys, moved)) = sample_inputs(&bindings, &mut t.keys, now) else {
            MESSAGES.clear();
            t.keys.away();
            t.player.away();
            t.hotkeys.away();
            t.beside.away();
            t.pilot.away();
            reclaim_mouse();
            see_keys([0; 4]);
            let ours = host::focused_window().is_some_and(crate::window::is_ours);
            if ours {
                // A launcher's copy of the last keys pressed in the menu can come when it is closed already.
                t.busy_until = now + COPY_LATE_MS;
            }
            AROUND.store(if ours { 2 } else { 0 }, Ordering::Relaxed);
            let_go();
            return;
        };

        let (ctx, aircraft) = read_play_context(base);
        CURRENT_CTX.store(encode_ctx(ctx), Ordering::Relaxed);
        if let PlayContext::Vehicle { vehicle_kind, .. } = ctx {
            note_vehicle(vehicle_kind);
        }
        let mut prompts = if ctx == PlayContext::Menu {
            PromptState::default()
        } else {
            read_prompt_state(base)
        };
        prompts.classic = CLASSIC.load(Ordering::Relaxed);
        CURRENT_PROMPTS.store(prompts.encode(), Ordering::Relaxed);
        crate::window::show_strokes();
        poll_xinput_activity();
        let own_menu = OWN_MENU.load(Ordering::Acquire);
        // Another mod's menu gets the keys, and the mouse if it may want that.
        let theirs = others::menu_open().filter(|_| !own_menu);
        note_their_menu(theirs);
        // One that is open beside the game takes the mouse and some keys, but not in the game's own menus.
        let beside = theirs == Some(Menu::Beside);
        let theirs = theirs.filter(|_| !beside);
        let beside = beside && ctx != PlayContext::Menu;
        // What a launcher makes of any key or turn of the wheel is a copy, whoever that was for.
        let (pressed, turned) = (keys, moved);
        let keys = t.beside.sort(keys, beside, others::held);
        let moved = if beside { 0 } else { moved };
        let in_a_menu = own_menu || theirs.is_some();
        // What works a menu isn't for the game.
        see_keys(if in_a_menu { [0; 4] } else { keys });
        if moved != 0 && !in_a_menu {
            let seen = WHEEL_SEEN.load(Ordering::Relaxed);
            WHEEL_SEEN.store((seen & !1).wrapping_add(2) | u32::from(moved > 0), Ordering::Relaxed);
        }

        // Whose controller input this is. In menus the mouse is free: a launcher may use it there.
        let in_menu = ctx == PlayContext::Menu && !own_menu;
        let mut ours = pressed;
        if in_menu {
            ours[0] &= !0x7F;
        }
        if ours != [0; 4] || turned != 0 && !in_menu {
            t.busy_until = now + if in_menu { COPY_LATE_MENU_MS } else { COPY_LATE_MS };
        }
        if pressed != [0; 4] || turned != 0 {
            note_kbm_active();
        }
        AROUND.store(u8::from(now < t.busy_until) | u8::from(is_kbm_active()) << 2, Ordering::Relaxed);

        // The keys of other mods' hotkeys aren't for the game either (mods on older SDKs never mark theirs).
        t.hotkeys.catch_up();
        let mods = others::mods_of(|vk| host::async_key_down(i32::from(vk)));
        let free = t.hotkeys.sort(unspent(keys), mods, viper::input::chord_held_mask(), now);
        let mouse = MOUSE_MOVED.swap(false, Ordering::Relaxed);
        let mut plan = if own_menu {
            t.player.away();
            MENU_WHEEL.fetch_add(t.menu_scroll.notches(moved), Ordering::Relaxed);
            TickPlan::NOTHING
        } else if theirs.is_some() {
            t.player.away();
            TickPlan::NOTHING
        } else {
            t.player.timing.hold_ms = HOLD_SETTING.load(Ordering::Relaxed).into();
            let wheel_ms = match WHEEL_POPUP_MS.load(Ordering::Relaxed) {
                0 => None,
                ms => Some(ms.into()),
            };
            t.player.tick(&bindings, ctx, prompts, free, moved, wheel_ms, mouse, now)
        };
        if TEST_ON.load(Ordering::Relaxed) {
            let raw = InputState {
                vk_bits: keys,
                wheel: moved.signum(),
            };
            test_report(ctx, &raw, &plan, host::focused_window().is_some());
        }
        if trace_enabled() {
            static LAST_SIG: AtomicU64 = AtomicU64::new(u64::MAX);
            let ctx_tag: u64 = match ctx {
                PlayContext::Menu => 1,
                PlayContext::OnFoot { armed, scoped } => 2 | (u64::from(armed) << 2) | (u64::from(scoped) << 3),
                PlayContext::Vehicle { is_driver, vehicle_kind } => 3 | (u64::from(is_driver) << 2) | (u64::from(vehicle_kind) << 4),
            };
            let sig = plan.actions
                ^ (ctx_tag << 48)
                ^ (u64::from(plan.right_trigger) << 60)
                ^ (u64::from(plan.left_trigger) << 61)
                ^ (u64::from(plan.pad_buttons) << 32);
            if LAST_SIG.swap(sig, Ordering::Relaxed) != sig {
                let names: Vec<SemAction> = SemAction::all().into_iter().filter(|a| plan.actions & a.bit() != 0).collect();
                viper::log!(
                    "kbm trace      ctx={ctx:?} rt={} lt={} pad={:#x} stick=({:.1},{:?}) actions={names:?}",
                    plan.right_trigger,
                    plan.left_trigger,
                    plan.pad_buttons,
                    plan.stick_x,
                    plan.stick_y
                );
            }
        }

        let on_foot = matches!(ctx, PlayContext::OnFoot { .. }) && !in_a_menu;
        plan.actions |= watch_foot(base, &mut t.scheme, on_foot.then_some(prompts), &plan);

        let prev = CUR_MASK.load(Ordering::Relaxed);
        let any = plan.actions | prev;
        let mut dead = plan.actions;
        if ACTION_IDS_READY.load(Ordering::Acquire) {
            let ids = &*ACTION_IDS.0.get();
            for a in SemAction::all() {
                let idx = a as usize;
                if any & a.bit() != 0 {
                    let ptr = ids[idx].and_then(|aid| active_action_state(base, aid)).map_or(0, |p| p as usize);
                    STATE_PTRS[idx].store(ptr, Ordering::Relaxed);
                    if ptr != 0 {
                        dead &= !a.bit();
                    }
                } else {
                    STATE_PTRS[idx].store(0, Ordering::Relaxed);
                }
            }
        }
        PREV_MASK.store(prev, Ordering::Relaxed);
        CUR_MASK.store(plan.actions, Ordering::Release);
        // The parachute is only tried ([`Buttons::CLASSIC`]).
        let new = dead & !DEAD_LOGGED.fetch_or(dead, Ordering::Relaxed) & !SemAction::ParachuteDeploy.bit();
        for a in SemAction::all().into_iter().filter(|a| new & a.bit() != 0) {
            viper::log!("kbm            {a:?} isn't active in the game here; its button is used if there is one");
        }
        plan.pad_buttons |= stand_in(dead, ctx, prompts.buttons());
        if !in_a_menu {
            let situation = match ctx {
                PlayContext::Menu => 0,
                _ if prompts.phone() => 5,
                PlayContext::OnFoot { armed, .. } => 1 + usize::from(armed),
                _ if ctx.flies() => 6,
                PlayContext::Vehicle { is_driver, .. } => {
                    if is_driver {
                        3
                    } else {
                        4
                    }
                }
            };
            let sent = plan.pad_buttons
                | (u32::from(plan.left_trigger) * key_check::LT)
                | (u32::from(plan.right_trigger) * key_check::RT)
                | (u32::from(plan.actions != 0) * key_check::ACTION)
                | (u32::from(plan.stick_x != 0.0 || plan.stick_y.is_some_and(|y| y != 0.0)) * key_check::STICK);
            let mut acting = t.player.acting;
            match t.player.scroll.now() {
                1 => put(&mut acting, key_check::SCROLL_UP, true),
                -1 => put(&mut acting, key_check::SCROLL_DOWN, true),
                _ => {}
            }
            t.check.tick(situation, acting, sent, now);
        }

        let full = |on: bool| f32::from(u8::from(on));
        let keys = fly::Stick {
            x: plan.stick_x,
            y: plan.stick_y.unwrap_or(0.0),
            up: full(plan.right_trigger),
            down: full(plan.left_trigger),
        };
        let stick = match aircraft.filter(|_| !in_a_menu) {
            Some(pose) => {
                let set = fly::Flight::decode(FLIGHT.load(Ordering::Relaxed));
                // The weapons and the vehicle menu are chosen with the mouse, not flown with.
                let choosing = plan.pad_buttons & (PAD_LB | PAD_LEFT) != 0;
                let mouse_flies = set.mouse != plan.fly_mouse && !choosing;
                MOUSE_FLIES.store(mouse_flies, Ordering::Relaxed);
                let want = fly::Want {
                    roll: keys.x,
                    nose: keys.y,
                    turn: match prompts.phone() {
                        true => 0.0,
                        false => full(plan.pad_buttons & PAD_B != 0) - full(plan.pad_buttons & PAD_X != 0),
                    },
                    up: plan.right_trigger,
                    down: plan.left_trigger,
                    mouse: mouse_flies.then(|| take_mouse().map(|v| v as f32)),
                    busy: !is_kbm_active() || choosing || plan.pad_buttons & (PAD_UP | PAD_DOWN | PAD_RIGHT) != 0,
                };
                t.pilot.step(&set, &want, Some(&pose), frame_dt(&FLOWN_AT))
            }
            None => {
                MOUSE_FLIES.store(false, Ordering::Relaxed);
                t.pilot.away();
                keys
            }
        };
        move_stick(stick);

        let in_gameplay = ctx != PlayContext::Menu && theirs.is_none() && !beside;
        TICK_PAD_BUTTONS.store(plan.pad_buttons, Ordering::Release);
        WRITES_SINCE_TICK.store(0, Ordering::Relaxed);
        // A driver's left trigger is the brake.
        let aiming = plan.left_trigger && matches!(ctx.place(), Place::Foot | Place::Passenger);
        AIMING.store(aiming, Ordering::Relaxed);
        PLAYING.store(in_gameplay, Ordering::Release);
        // A menu that is worked with keys leaves the cursor hidden.
        update_mouse_capture(in_gameplay || own_menu || ctx != PlayContext::Menu && theirs == Some(Menu::Keys));
    }

    /// Looks at what the game made of the buttons since the last tick, on foot (`foot`: what it asks for now).
    /// Returns the actions to press besides those of the `plan`.
    unsafe fn watch_foot(base: usize, watch: &mut SchemeWatch, foot: Option<PromptState>, plan: &TickPlan) -> u64 {
        let saw = GAME_SAW.swap(0, Ordering::Relaxed);
        let stick = STICK_MOVED.load(Ordering::Relaxed);
        let Some(prompts) = foot.filter(|_| ACTION_IDS_READY.load(Ordering::Acquire)) else {
            for state in &WATCHED {
                state.store(0, Ordering::Relaxed);
            }
            *watch = SchemeWatch {
                answers: watch.answers,
                knows: watch.knows,
                ..SchemeWatch::new()
            };
            free_move::moves(false, false, false, 0);
            return 0;
        };
        let ids = &*ACTION_IDS.0.get();
        // What a script has turned off for this frame, of the first two: jumping and sprinting.
        let mut off = 0;
        for (i, a) in SchemeWatch::ACTIONS.into_iter().enumerate() {
            let state = ids[a as usize].and_then(|id| active_action_state(base, id));
            WATCHED[i].store(state.map_or(0, |p| p as usize), Ordering::Relaxed);
            if state.is_some_and(|p| p.add(0x46).read() & 1 != 0) {
                off |= 1 << i;
            }
        }
        let (read, on) = (saw & 0xF, saw >> ON);
        let pad = prompts.buttons();
        let phone = prompts.phone();
        let written = if phone { 0 } else { WRITTEN.load(Ordering::Relaxed) };
        let moving = stick || plan.stick_x != 0.0 || plan.stick_y.is_some_and(|y| y != 0.0);
        let sprint = plan.actions & SemAction::Sprint.bit() != 0 || on & 2 != 0;
        free_move::moves(true, sprint, moving, off);

        let mut found = false;
        if let Some(classic) = watch.look(written, on) {
            if CLASSIC.swap(classic, Ordering::Relaxed) != classic {
                found = true;
                NEW_SCHEME.store(true, Ordering::Relaxed);
                viper::log!(
                    "kbm            the game's Control Scheme is {}",
                    if classic { "Classic" } else { "Default" }
                );
            }
        }
        let jumps = !phone && plan.pad_buttons & pad.jump != 0 || on & 1 != 0;
        if jumps && !watch.jumping {
            free_move::jumps();
        }
        watch.jumping = jumps;
        // The game jumps with a button that we know nothing of: then without one. Not while aiming, when the
        // button is for something else, and not when the right one has just been found and is next.
        let asks = !phone && !plan.left_trigger && plan.pad_buttons & pad.jump != 0;
        if asks && !found && off & 1 == 0 && watch.is_ignored(pad.jump, read, on) {
            SemAction::Jump.bit()
        } else {
            0
        }
    }

    /// Whether another mod's menu may be using the mouse: its raw input isn't taken away then.
    static THEIR_MOUSE: AtomicBool = AtomicBool::new(false);

    fn note_their_menu(menu: Option<others::Menu>) {
        static LAST: AtomicBool = AtomicBool::new(false);
        if LAST.swap(menu.is_some(), Ordering::Relaxed) != menu.is_some() {
            viper::log!(
                "kbm            another mod's menu {}",
                if menu.is_some() { "is open: keys go there" } else { "closed" }
            );
        }
        let mouse = matches!(menu, Some(Menu::Mouse | Menu::Beside));
        if THEIR_MOUSE.swap(mouse, Ordering::Relaxed) && !mouse {
            reclaim_mouse();
        }
    }

    /// Raw mouse input goes to whoever asked last: ask again on the next tick.
    fn reclaim_mouse() {
        REREG_TICKS.store(REREG_EVERY - 1, Ordering::Relaxed);
    }

    /// The `PAD_*` bit of the title's `WRITE_BUTTON` index (`0x2..=0xF`).
    #[inline]
    fn pad_bit(button_idx: u32) -> Option<u32> {
        const BITS: [u32; 14] = [
            PAD_LB, PAD_RB, PAD_Y, PAD_B, PAD_A, PAD_X, PAD_VIEW, PAD_LS, PAD_RS, PAD_MENU, PAD_UP, PAD_RIGHT, PAD_DOWN, PAD_LEFT,
        ];
        BITS.get((button_idx as usize).wrapping_sub(2)).copied()
    }

    unsafe extern "system" fn write_button(device: *mut u8, button_idx: u32, raw_pressed: u32) {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let stale = WRITES_SINCE_TICK.fetch_add(1, Ordering::Relaxed) >= STALE_WRITES;
        let pressed = match pad_bit(button_idx) {
            Some(bit) if DEVICE_OWNER.load(Ordering::Relaxed) == device as usize => {
                let slot = bit.trailing_zeros() as usize;
                let real = admit(slot, raw_pressed != 0, false, stale, "button").passes();
                let down = real || !stale && TICK_PAD_BUTTONS.load(Ordering::Acquire) & bit != 0;
                if down {
                    WRITTEN.fetch_or(bit, Ordering::Relaxed);
                } else {
                    WRITTEN.fetch_and(!bit, Ordering::Relaxed);
                }
                u32::from(down)
            }
            _ => raw_pressed,
        };
        let write: unsafe extern "system" fn(*mut u8, u32, u32) = core::mem::transmute(base + WRITE_BUTTON as usize);
        write(device, button_idx, pressed);
    }

    /// How far a trigger or stick is moved when it counts as used.
    const TRIGGER_USED: f32 = 0.15;
    const STICK_USED: f32 = 0.2;

    unsafe extern "system" fn write_left_trigger(device: *mut u8, axis: u32, raw: f32, deadzone: f32, limit: f32) {
        let value = trigger(device, raw, LEFT_TRIGGER, &TICK_LEFT_TRIGGER, "left trigger");
        write_trigger(device, axis, value, deadzone, limit);
    }

    unsafe extern "system" fn write_right_trigger(device: *mut u8, axis: u32, raw: f32, deadzone: f32, limit: f32) {
        let value = trigger(device, raw, RIGHT_TRIGGER, &TICK_RIGHT_TRIGGER, "right trigger");
        write_trigger(device, axis, value, deadzone, limit);
    }

    /// How far a trigger is pulled: by the controller or by us, whichever is further.
    fn trigger(device: *mut u8, raw: f32, slot: usize, ours: &AtomicU32, what: &str) -> f32 {
        if DEVICE_OWNER.load(Ordering::Relaxed) != device as usize {
            return raw;
        }
        further(admit_value(slot, raw, raw > TRIGGER_USED, false, what), mf(ours))
    }

    unsafe fn write_trigger(device: *mut u8, axis: u32, value: f32, deadzone: f32, limit: f32) {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let write: unsafe extern "system" fn(*mut u8, u32, f32, f32, f32) = core::mem::transmute(base + WRITE_TRIGGER as usize);
        write(device, axis, value, deadzone, limit);
    }

    unsafe extern "system" fn write_left_stick(device: *mut u8, x: f32, y: f32) {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let (nx, ny) = if DEVICE_OWNER.load(Ordering::Relaxed) == device as usize {
            let used = fabs(x) > STICK_USED || fabs(y) > STICK_USED;
            let share = admit_value(LEFT_STICK, 1.0, used, false, "left stick");
            STICK_MOVED.store(used && share != 0.0, Ordering::Relaxed);
            // The title inverts stick Y before calling WRITE_LEFT_STICK (forward = -1.0).
            (further(x * share, mf(&TICK_STICK_X)), further(y * share, -mf(&TICK_STICK_Y)))
        } else {
            (x, y)
        };
        let write: unsafe extern "system" fn(*mut u8, f32, f32) = core::mem::transmute(base + WRITE_LEFT_STICK as usize);
        write(device, nx, ny);
    }

    /// Right stick (the camera): adds the mouse movement of this frame to whatever the pad wrote.
    unsafe extern "system" fn write_right_stick(device: *mut u8, x: f32, y: f32) {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let write: unsafe extern "system" fn(*mut u8, f32, f32) = core::mem::transmute(base + WRITE_RIGHT_STICK as usize);
        if DEVICE_OWNER.load(Ordering::Relaxed) != device as usize {
            // Another controller that is plugged in: the mouse movement isn't for that one.
            write(device, x, y);
            return;
        }
        let playing = PLAYING.load(Ordering::Acquire);
        let dt = frame_dt(&LOOKED_AT).clamp(0.002, 0.1);
        let live = playing && WRITES_SINCE_TICK.load(Ordering::Relaxed) < STALE_WRITES;
        // What came after the tick waits for the next one if it is for an aircraft's stick.
        let [dx, dy] = if live && MOUSE_FLIES.load(Ordering::Relaxed) {
            [0, 0]
        } else {
            take_mouse()
        };
        // A launcher may turn the camera with the mouse too.
        const COPY_MS: u64 = 250;
        let now = viper::__private::rt::sys::now_ms();
        let mouse = playing && now < MOUSE_MOVED_MS.load(Ordering::Relaxed) + COPY_MS;
        let used = fabs(x) > STICK_USED || fabs(y) > STICK_USED;
        let share = admit_value(RIGHT_STICK, 1.0, used, mouse, "right stick");
        let (x, y) = (x * share, y * share);
        // Mouse movement arrives in bursts, while the stick is a held speed: written as-is it would
        // move on frames with input and stop on the rest (steppy). Ease towards the target so the
        // camera glides, and keep easing to zero on frames with no new movement.
        if live && (dx != 0 || dy != 0) {
            MOUSE_MOVED.store(true, Ordering::Relaxed);
        }
        let (tx, ty) = if live && (dx != 0 || dy != 0) {
            mouse_to_stick(dx, dy, dt)
        } else {
            (0.0, 0.0)
        };
        let tau = mf(&MOUSE_SMOOTH_TAU);
        let a = if tau <= 0.0 { 1.0 } else { dt / (dt + tau) };
        let sx = f32::from_bits(SMOOTH_X.load(Ordering::Relaxed));
        let sy = f32::from_bits(SMOOTH_Y.load(Ordering::Relaxed));
        let (mx, my) = if live {
            (sx + a * (tx - sx), sy + a * (ty - sy))
        } else {
            (0.0, 0.0)
        };
        let (mx, my) = (if fabs(mx) < 0.005 { 0.0 } else { mx }, if fabs(my) < 0.005 { 0.0 } else { my });
        SMOOTH_X.store(mx.to_bits(), Ordering::Relaxed);
        SMOOTH_Y.store(my.to_bits(), Ordering::Relaxed);
        let (nx, ny) = if live && (dx != 0 || dy != 0 || mx != 0.0 || my != 0.0) {
            STAT_APPLIED.fetch_add(1, Ordering::Relaxed);
            LAST_STICK_X.store(mx.to_bits(), Ordering::Relaxed);
            LAST_STICK_Y.store(my.to_bits(), Ordering::Relaxed);
            if !SEEN_APPLIED.swap(true, Ordering::Relaxed) {
                viper::log!(
                    "kbm mouse      first mouse look applied: stick=({mx:.2},{my:.2}) dt={:.1}ms",
                    dt * 1000.0
                );
            }
            (further(x, mx), further(y, my))
        } else {
            if dx != 0 || dy != 0 {
                STAT_DROPPED.fetch_add(1, Ordering::Relaxed);
            }
            (x, y)
        };
        if trace_enabled() {
            let window = STAT_WINDOW_US.fetch_add((dt * 1_000_000.0) as u64, Ordering::Relaxed);
            if window >= 2_000_000 {
                STAT_WINDOW_US.store(0, Ordering::Relaxed);
                let raw = STAT_RAW.swap(0, Ordering::Relaxed);
                let gated = STAT_GATED.swap(0, Ordering::Relaxed);
                let applied = STAT_APPLIED.swap(0, Ordering::Relaxed);
                let dropped = STAT_DROPPED.swap(0, Ordering::Relaxed);
                if raw + applied + dropped != 0 {
                    viper::log!(
                        "kbm mouse      2s: raw={raw} gated(menu)={gated} applied={applied} dropped(not live)={dropped} net=({},{}) max_per_tick={} last_stick=({:.2},{:.2}) dt={:.1}ms",
                        STAT_SUMX.swap(0, Ordering::Relaxed),
                        STAT_SUMY.swap(0, Ordering::Relaxed),
                        STAT_MAXD.swap(0, Ordering::Relaxed),
                        f32::from_bits(LAST_STICK_X.load(Ordering::Relaxed)),
                        f32::from_bits(LAST_STICK_Y.load(Ordering::Relaxed)),
                        dt * 1000.0
                    );
                }
            }
        }
        write(device, nx, ny);
    }

    /// Caller holds `action + 0xD0` (`state`) in nonvolatile `RDI`. Forward it in `R9`.
    #[unsafe(naked)]
    unsafe extern "system" fn select_row(_: u32, _: *const ActionRow, _: u32) -> *const ActionRow {
        core::arch::naked_asm!("mov r9, rdi", "jmp {}", sym select_row_for_state);
    }

    unsafe extern "system" fn select_row_for_state(count: u32, rows: *const ActionRow, index: u32, state: *const u8) -> *const ActionRow {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let native: unsafe extern "system" fn(u32, *const ActionRow, u32) -> *const ActionRow =
            core::mem::transmute(base + ACTION_ROW_READ as usize);
        let original = native(count, rows, index);
        if index != 0 || count == 0 || original.is_null() || state.is_null() {
            return original;
        }
        if let Some(i) = WATCHED.iter().position(|w| w.load(Ordering::Relaxed) == state as usize) {
            let pressed = f32::from_bits(original.read_unaligned()[1]) >= 0.5;
            GAME_SAW.fetch_or(1 << i | u32::from(pressed) << (ON + i as u32), Ordering::Relaxed);
        }

        let cur_mask = CUR_MASK.load(Ordering::Acquire);
        let prev_mask = PREV_MASK.load(Ordering::Relaxed);
        let any = cur_mask | prev_mask;
        if any == 0 {
            return original;
        }

        let target = state as usize;
        let mut cur = false;
        let mut prev = false;
        let mut remaining = any;
        while remaining != 0 {
            let idx = remaining.trailing_zeros() as usize;
            remaining &= remaining - 1;
            if idx < ACTION_COUNT && STATE_PTRS[idx].load(Ordering::Relaxed) == target {
                let bit = 1u64 << idx;
                cur |= (cur_mask & bit) != 0;
                prev |= (prev_mask & bit) != 0;
                if cur && prev {
                    break;
                }
            }
        }

        if !cur && !prev {
            return original;
        }

        let replacement = with_injected_row(original.read_unaligned(), cur, prev);
        let slot = ROW_NEXT.fetch_add(1, Ordering::Relaxed) % ROW_RING_SLOTS;
        let ptr = ROW_RING[slot].0.get();
        ptr.write(replacement);
        ptr.cast_const()
    }

    unsafe fn digital_pressed(action: *const u8, sem: SemAction) -> bool {
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let original: unsafe extern "system" fn(*const u8) -> bool = core::mem::transmute(base + NATIVE_DIGITAL_PRESS as usize);
        if original(action) {
            return true;
        }
        if action.is_null() || action.add(0x158).read() & 2 == 0 {
            return false;
        }
        let state = action.add(0xD0);
        let allowed = state.add(0x45).read() == 1 && state.add(0x46).read() & 1 == 0;
        if !allowed {
            return false;
        }
        let cur = CUR_MASK.load(Ordering::Acquire);
        (cur & sem.bit()) != 0 && STATE_PTRS[sem as usize].load(Ordering::Relaxed) == state as usize
    }

    unsafe extern "system" fn read_aim(action: *const u8) -> bool {
        digital_pressed(action, SemAction::Aim)
    }

    unsafe extern "system" fn read_melee(action: *const u8) -> bool {
        digital_pressed(action, SemAction::MeleeAttack)
    }

    pub(crate) fn apply_mouse(mouse: &MouseConfig) {
        MOUSE_SENS.store(mouse.sensitivity.to_bits(), Ordering::Relaxed);
        MOUSE_DEADZONE.store(mouse.deadzone.to_bits(), Ordering::Relaxed);
        MOUSE_ACCEL.store(mouse.accel.to_bits(), Ordering::Relaxed);
        MOUSE_AIM_ACCEL.store(mouse.aim_accel.to_bits(), Ordering::Relaxed);
        MOUSE_AIM_OVERDRIVE.store(mouse.aim_overdrive.to_bits(), Ordering::Relaxed);
        MOUSE_Y_GAIN.store(mouse.y_gain.to_bits(), Ordering::Relaxed);
        MOUSE_SMOOTH_TAU.store(mouse.smoothing.to_bits(), Ordering::Relaxed);
        WHEEL_POPUP_MS.store(
            if mouse.wheel_popup { (mouse.wheel_hold * 1000.0) as u32 } else { 0 },
            Ordering::Relaxed,
        );
        MOUSE_INVERT.store(mouse.invert_y, Ordering::Relaxed);
    }

    pub(crate) fn apply_flight(set: &fly::Flight) {
        FLIGHT.store(set.encode(), Ordering::Relaxed);
    }

    pub unsafe fn install(
        image_base: usize,
        image_size: usize,
        bindings: KeyBindings,
        trace: bool,
        mouse: MouseConfig,
    ) -> Result<bool, String> {
        // Initialize all static state BEFORE patching live code so the very first
        // redirected call sees valid IMAGE_BASE, ACTIVE_BINDINGS, TRACE, and ACTION_IDS.
        IMAGE_BASE.store(image_base, Ordering::Release);
        apply_mouse(&mouse);
        MOUSE_ENABLED.store(mouse.enabled, Ordering::Release);
        set_active_bindings(bindings);
        TRACE.store(trace, Ordering::Relaxed);

        let mut calls = vec![
            CallSite {
                call_rva: 0x007A_42EC,
                original_rva: WRITE_PAD_CONNECTED,
                replacement: observe_pad_update as *const c_void,
            },
            CallSite {
                call_rva: 0x007A_4494,
                original_rva: WRITE_TRIGGER,
                replacement: write_left_trigger as *const c_void,
            },
            CallSite {
                call_rva: 0x007A_44DD,
                original_rva: WRITE_TRIGGER,
                replacement: write_right_trigger as *const c_void,
            },
            CallSite {
                call_rva: 0x007A_4671,
                original_rva: WRITE_LEFT_STICK,
                replacement: write_left_stick as *const c_void,
            },
            CallSite {
                call_rva: 0x04DB_8656,
                original_rva: ACTION_ROW_READ,
                replacement: select_row as *const c_void,
            },
            CallSite {
                call_rva: 0x0501_BD26,
                original_rva: ACTION_ROW_READ,
                replacement: select_row as *const c_void,
            },
        ];

        if mouse.enabled {
            calls.push(CallSite {
                call_rva: 0x007A_4689,
                original_rva: WRITE_RIGHT_STICK,
                replacement: write_right_stick as *const c_void,
            });
        }

        for call_rva in [
            0x007A_4339,
            0x007A_4350,
            0x007A_4364,
            0x007A_4378,
            0x007A_438C,
            0x007A_43A0,
            0x007A_43B4,
            0x007A_43CB,
            0x007A_43E2,
            0x007A_43F6,
            0x007A_440A,
            0x007A_4421,
            0x007A_4438,
            0x007A_444E,
        ] {
            calls.push(CallSite {
                call_rva,
                original_rva: WRITE_BUTTON,
                replacement: write_button as *const c_void,
            });
        }

        for call_rva in [0x00CD_C8C9, 0x0204_0C03] {
            calls.push(CallSite {
                call_rva,
                original_rva: NATIVE_DIGITAL_PRESS,
                replacement: read_aim as *const c_void,
            });
        }
        for call_rva in [
            0x00BC_11A5,
            0x0159_56A5,
            0x02EA_E375,
            0x02FE_0F66,
            0x0305_1B7E,
            0x0305_1ECF,
            0x0430_D6A6,
            0x0475_6414,
        ] {
            calls.push(CallSite {
                call_rva,
                original_rva: NATIVE_DIGITAL_PRESS,
                replacement: read_melee as *const c_void,
            });
        }
        let jumps = [TailJumpSite {
            jump_rva: 0x04AC_D9D5,
            original_rva: NATIVE_DIGITAL_PRESS,
            replacement: read_melee as *const c_void,
        }];

        // Another keyboard mod was first: its hooks go, or every key would work twice.
        let places: Vec<others::Place> = calls
            .iter()
            .map(|c| (c.call_rva, others::Code::Call(c.original_rva)))
            .chain(jumps.iter().map(|j| (j.jump_rva, others::Code::Jump(j.original_rva))))
            .map(|(rva, code)| others::Place { rva, code })
            .collect();
        let hooks = others::unhook(image_base, image_size, &places)?;
        if hooks != 0 {
            viper::log!("kbm            another keyboard mod was loaded first; VI Keys took over ({hooks} hooks)");
        }

        let ids = resolve_action_ids(image_base);
        *ACTION_IDS.0.get() = ids;
        for (id, name) in [
            (ID_PICKUP, "INPUT_PICKUP"),
            (ID_CELLPHONE_CANCEL, "INPUT_CELLPHONE_CANCEL"),
            (ID_PICKUP_CARRIABLE, "INPUT_PICKUP_CARRIABLE"),
            (ID_PICKUP_CARRIABLE2, "INPUT_PICKUP_CARRIABLE2"),
            (ID_PICKUP_CARRIABLE_FROM_PARENT, "INPUT_PICKUP_CARRIABLE_FROM_PARENT"),
        ] {
            if action_name_hash(image_base, id) != viper::hash::joaat(name) {
                viper::log!("kbm            action table mismatch for {name} (id {id:#x}); prompt detection may misfire");
            }
        }
        ACTION_IDS_READY.store(true, Ordering::Release);

        match redirect_with_tail_jumps(image_base, image_size, &calls, &jumps)? {
            HookStatus::AlreadyPatched => return Err("another mod keeps hooking the keyboard".into()),
            HookStatus::Installed => {}
        }

        viper::log!("kbm            native CControl K&M active (layout={:?})", bindings.layout);
        Ok(hooks != 0)
    }
}

/// Mouse look: raw mouse movement drives the right stick (the camera) during gameplay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MouseConfig {
    /// Hook the right stick and read raw mouse input at all.
    pub enabled: bool,
    /// Multiplier on the look speed (1.0 = a mouse moving 2000 counts/s is a full stick push).
    pub sensitivity: f32,
    /// Swap the vertical direction.
    pub invert_y: bool,
    /// Fraction of the stick range skipped before the game's own deadzone, 0.0..0.9.
    pub deadzone: f32,
    /// Extra gain at high speed on foot (0 = linear).
    pub accel: f32,
    /// Same, while aiming.
    pub aim_accel: f32,
    /// Highest stick value while aiming (1.0 = normal full stick; above 1.0 turns faster).
    pub aim_overdrive: f32,
    /// Extra multiplier on vertical movement.
    pub y_gain: f32,
    /// Easing time constant in seconds (0 = off).
    pub smoothing: f32,
    /// Scrolling opens the weapon wheel and steps through it.
    pub wheel_popup: bool,
    /// Seconds the wheel stays open after the last scroll.
    pub wheel_hold: f32,
}

impl Default for MouseConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            sensitivity: 1.0,
            invert_y: false,
            deadzone: 0.0,
            accel: 3.0,
            aim_accel: 8.0,
            aim_overdrive: 2.0,
            y_gain: 1.8,
            smoothing: 0.03,
            wheel_popup: true,
            wheel_hold: 1.2,
        }
    }
}

/// Installs the semantic `CControl` Keyboard & Mouse hooks on a mapped Scarlett 1.0.2.1 image.
/// Returns whether they replaced those of another keyboard mod.
///
/// # Safety
/// `image_base..image_base + image_size` must be the mapped Scarlett 1.0.2.1 game image.
pub unsafe fn install(
    image_base: usize,
    image_size: usize,
    bindings: KeyBindings,
    trace: bool,
    mouse: MouseConfig,
) -> Result<bool, String> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        runtime::install(image_base, image_size, bindings, trace, mouse)
    }
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
    {
        let _ = (image_base, image_size, trace, mouse);
        set_active_bindings(bindings);
        Ok(false)
    }
}

/// Turns on the test-only injected input (`test_input.rs`) after [`install`]. Returns whether
/// its block was published (a driver can find it).
pub fn enable_test_input() -> bool {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        runtime::enable_test_input()
    }
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
    {
        false
    }
}

/// Writes a line to the log when the game has shown what it makes of a key. On the game's thread.
pub(crate) fn check_keys(g: &viper::Game<'_>, listener: &mut crate::key_check::Listener) {
    use crate::key_check::{SCROLL_DOWN, SCROLL_UP};
    use viper::controls::{self, Control};
    let line = listener.poll(
        || {
            let all: alloc::vec::Vec<u32> = controls::all(g).into_iter().map(Control::hash).collect();
            if all.is_empty() {
                crate::kbm_prompts::ACTION_TOKENS
                    .iter()
                    .map(|name| viper::hash::joaat(name))
                    .collect()
            } else {
                all
            }
        },
        |control| controls::pressed(g, Control::from_hash(control)),
        |control| {
            crate::kbm_prompts::ACTION_TOKENS
                .iter()
                .copied()
                .find(|name| viper::hash::joaat(name) == control)
        },
        |vk| match vk {
            SCROLL_UP => Bind::WheelUp.label(),
            SCROLL_DOWN => Bind::WheelDown.label(),
            _ => active_bindings()
                .all_binds()
                .into_iter()
                .find(|bind| bind.vks().contains(&vk))
                .and_then(Bind::label),
        },
    );
    if let Some(line) = line {
        viper::log!("key check      {line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spent_keys_count_again_once_let_go() {
        let keys = |b: &[Bind]| InputState::from_binds(b).vk_bits;
        let ctrl_w = keys(&[Bind::Ctrl, Bind::W]);
        assert_eq!(unspent(ctrl_w), ctrl_w);
        spend(&[Bind::Ctrl]);
        for _ in 0..3 {
            assert_eq!(unspent(ctrl_w), keys(&[Bind::W]), "still down from closing the menu");
        }
        assert_eq!(unspent(keys(&[Bind::W])), keys(&[Bind::W]));
        assert_eq!(unspent(ctrl_w), ctrl_w, "a new press");
    }

    #[test]
    fn controller_activity_switches_glyphs_back_in_menus() {
        use viper::host::XInputGamepad;
        // A resting or drifting pad never counts; any button (D-pad, A, B, X...) does, and so do
        // a pulled trigger or a pushed stick.
        let idle = XInputGamepad::default();
        assert!(!xinput_shows_pad(&idle));
        let drift = XInputGamepad {
            thumb_lx: 9000,
            thumb_ry: -8000,
            left_trigger: 20,
            ..idle
        };
        assert!(!xinput_shows_pad(&drift));
        for buttons in [0x0001u16, 0x0002, 0x1000, 0x2000, 0x4000, 0x8000, 0x0010] {
            assert!(xinput_shows_pad(&XInputGamepad { buttons, ..idle }), "button {buttons:#x}");
        }
        assert!(xinput_shows_pad(&XInputGamepad {
            right_trigger: 200,
            ..idle
        }));
        assert!(xinput_shows_pad(&XInputGamepad { thumb_ly: -30000, ..idle }));
        assert!(xinput_shows_pad(&XInputGamepad { thumb_rx: 20000, ..idle }));
    }

    #[test]
    fn lmb_rmb_and_ws_differ_across_contexts() {
        let def = KeyBindings::for_layout(Layout::Default);

        // On foot armed: LMB = Shoot (RT), RMB = Aim (LT), W = walk forward (stick Y).
        let on_foot = evaluate(
            &def,
            PlayContext::OnFoot {
                armed: true,
                scoped: false,
            },
            InputState::from_binds(&[Bind::Lmb, Bind::Rmb, Bind::W]),
        );
        assert_eq!(on_foot.stick_y, Some(1.0));
        assert!(on_foot.right_trigger);
        assert!(on_foot.left_trigger);

        // On foot unarmed: LMB = MeleeAttack (semantic, NOT PAD_B crouch!), RMB = MeleeBlock + Aim (LT), Space/Q/Tab -> pad_buttons only.
        let melee = evaluate(
            &def,
            PlayContext::OnFoot {
                armed: false,
                scoped: false,
            },
            InputState::from_binds(&[Bind::Lmb, Bind::Rmb, Bind::Space, Bind::Q, Bind::Tab, Bind::C]),
        );
        assert!(melee.actions & SemAction::MeleeAttack.bit() != 0);
        assert!(melee.actions & SemAction::MeleeBlock.bit() != 0);
        assert_eq!(
            melee.actions & (SemAction::Jump.bit() | SemAction::Cover.bit() | SemAction::OpenWheelMenu.bit()),
            0
        );
        assert_eq!(
            melee.pad_buttons & (PAD_A | PAD_B | PAD_RB | PAD_LB),
            PAD_A | PAD_B | PAD_RB | PAD_LB
        );

        // In vehicle: W = Accelerate (RT), S = Brake (LT), LMB = Shoot (RB), RMB = Aim (LB, NOT accel!), Space = Handbrake (A), stick Y = None!
        let driving = evaluate(
            &def,
            PlayContext::Vehicle {
                is_driver: true,
                vehicle_kind: 0,
            },
            InputState::from_binds(&[Bind::Lmb, Bind::Rmb, Bind::W, Bind::D, Bind::Space]),
        );
        assert!(driving.right_trigger);
        assert!(!driving.left_trigger);
        assert_eq!(driving.stick_y, None);
        assert_eq!(driving.stick_x, 1.0);
        assert_eq!((driving.pad_buttons, driving.tap), (PAD_RB | PAD_A, PAD_LB));

        // RMB alone in vehicle must NEVER accelerate or brake!
        let rmb_only = evaluate(
            &def,
            PlayContext::Vehicle {
                is_driver: true,
                vehicle_kind: 0,
            },
            InputState::from_binds(&[Bind::Rmb]),
        );
        assert!(!rmb_only.right_trigger);
        assert!(!rmb_only.left_trigger);
        assert_eq!((rmb_only.pad_buttons, rmb_only.tap), (0, PAD_LB));
    }

    #[test]
    fn classic_and_left_handed_layouts_match_charts() {
        // Classic melee: R = punch (MeleeAttack), Space = block, Ctrl = crouch (PAD_B).
        let classic_binds = KeyBindings::for_layout(Layout::Classic);
        let classic = evaluate(
            &classic_binds,
            PlayContext::OnFoot {
                armed: false,
                scoped: false,
            },
            InputState::from_binds(&[Bind::R, Bind::Space, Bind::Ctrl]),
        );
        assert!(classic.actions & SemAction::MeleeAttack.bit() != 0);
        assert!(classic.actions & SemAction::MeleeBlock.bit() != 0);
        assert!(classic.pad_buttons & PAD_B != 0);

        // Left-handed: arrows move, RMB shoots (RT), LMB aims (LT), wheel zooms scope.
        let lh_binds = KeyBindings::for_layout(Layout::LeftHanded);
        let lh = evaluate(
            &lh_binds,
            PlayContext::OnFoot { armed: true, scoped: true },
            InputState::from_binds(&[Bind::Rmb, Bind::Lmb, Bind::Up, Bind::WheelUp]),
        );
        assert!(lh.right_trigger);
        assert!(lh.left_trigger);
        assert!(lh.actions & SemAction::SniperZoomIn.bit() != 0);
        assert_eq!(lh.stick_y, Some(1.0));
    }

    #[test]
    fn custom_binding_overrides_work_for_any_key() {
        let mut custom = KeyBindings::for_layout(Layout::Default);
        custom.apply_settings(|k| match k {
            "bind_jump" => Some("G"),
            "bind_weapon_wheel" => Some("V"),
            "bind_sprint" => Some("XButton1"),
            "bind_special" => Some("None"),
            _ => None,
        });

        assert_eq!(custom.jump, Bind::G);
        assert_eq!(custom.weapon_wheel, Bind::V);
        assert_eq!(custom.sprint, Bind::XButton1);
        assert_eq!(custom.special, Bind::None);

        let foot = PlayContext::OnFoot {
            armed: true,
            scoped: false,
        };

        // Old Space key no longer jumps; G now triggers Jump (PAD_A) and NOT special (PAD_LEFT).
        let old_space = evaluate(&custom, foot, InputState::from_binds(&[Bind::Space]));
        assert_eq!(old_space.pad_buttons & PAD_A, 0);

        let new_keys = evaluate(&custom, foot, InputState::from_binds(&[Bind::G, Bind::V, Bind::XButton1]));
        assert_eq!(new_keys.pad_buttons & PAD_A, PAD_A);
        assert_eq!(new_keys.pad_buttons & PAD_LEFT, 0);
        assert_eq!(new_keys.pad_buttons & PAD_LB, PAD_LB);
        assert!(new_keys.actions & SemAction::Sprint.bit() != 0);
    }

    #[test]
    fn bind_parse_and_display_roundtrip() {
        assert_eq!(Bind::parse("Space"), Some(Bind::Space));
        assert_eq!(Bind::parse("lmb"), Some(Bind::Lmb));
        assert_eq!(Bind::parse("Mouse4"), Some(Bind::XButton1));
        assert_eq!(Bind::parse("WheelUp"), Some(Bind::WheelUp));
        assert_eq!(Bind::parse("Scroll Down"), Some(Bind::WheelDown));
        assert_eq!(Bind::parse("Num0"), Some(Bind::Numpad0));
        assert_eq!(Bind::parse("F12"), Some(Bind::F12));
        assert_eq!(Bind::parse("None"), Some(Bind::None));
        assert_eq!(Bind::Lmb.display_label(), "LMB");
        assert_eq!(Bind::Space.display_label(), "Space");
        assert_eq!(Bind::WheelUp.display_label(), "Scroll Up");
        assert_eq!(Bind::None.label(), None);
    }

    fn foot(armed: bool) -> PlayContext {
        PlayContext::OnFoot { armed, scoped: false }
    }

    const PHONE: PromptState = PromptState {
        phone_open: true,
        pickup_weapon: false,
        pickup_body: false,
        phone_up: false,
        classic: false,
    };

    /// The phone up with no prompt on screen (its passcode screen).
    const PHONE_NO_PROMPT: PromptState = PromptState {
        phone_open: false,
        pickup_weapon: false,
        pickup_body: false,
        phone_up: true,
        classic: false,
    };

    #[test]
    fn esc_and_rmb_close_the_phone_instead_of_pausing_or_aiming() {
        let b = KeyBindings::for_layout(Layout::Default);
        for armed in [false, true] {
            let esc = evaluate_with(&b, foot(armed), PHONE, InputState::from_binds(&[Bind::Esc]));
            assert_eq!(esc.pad_buttons & (PAD_B | PAD_MENU), PAD_B);

            let rmb = evaluate_with(&b, foot(armed), PHONE, InputState::from_binds(&[Bind::Rmb]));
            assert_eq!(rmb.pad_buttons, PAD_B, "no break-free X while closing the phone");
            assert!(!rmb.left_trigger, "RMB must not aim while the phone is up");
            assert_eq!(rmb.actions & SemAction::MeleeBlock.bit(), 0);
        }
        let veh = PlayContext::Vehicle {
            is_driver: true,
            vehicle_kind: 0,
        };
        let esc = evaluate_with(&b, veh, PHONE, InputState::from_binds(&[Bind::Esc]));
        assert_eq!(esc.pad_buttons & (PAD_B | PAD_MENU), PAD_B);
        let rmb = evaluate_with(&b, veh, PHONE, InputState::from_binds(&[Bind::Rmb]));
        assert_eq!(rmb.pad_buttons & (PAD_B | PAD_LB), PAD_B);
    }

    #[test]
    fn esc_and_rmb_close_the_phone_with_no_prompt_on_screen() {
        // The passcode screen shows no prompt: the game's phone state alone must be enough.
        assert!(PHONE_NO_PROMPT.phone() && PHONE.phone() && !PromptState::default().phone());
        let both = PromptState { phone_up: true, ..PHONE };
        for layout in [Layout::Default, Layout::Classic] {
            let b = KeyBindings::for_layout(layout);
            for state in [PHONE_NO_PROMPT, both] {
                for armed in [false, true] {
                    let esc = evaluate_with(&b, foot(armed), state, InputState::from_binds(&[b.pause]));
                    assert_eq!(esc.pad_buttons & (PAD_B | PAD_MENU), PAD_B, "{layout:?} Esc on foot");
                    let rmb = evaluate_with(&b, foot(armed), state, InputState::from_binds(&[b.aim]));
                    assert_ne!(rmb.pad_buttons & PAD_B, 0, "{layout:?} aim key closes the phone");
                    assert_eq!(rmb.pad_buttons & PAD_X, 0, "no break-free X while closing the phone");
                    assert!(!rmb.left_trigger, "{layout:?} aim key must not aim while the phone is up");
                    assert_eq!(rmb.actions & SemAction::MeleeBlock.bit(), 0);
                }
                for is_driver in [false, true] {
                    let veh = PlayContext::Vehicle {
                        is_driver,
                        vehicle_kind: 0,
                    };
                    let esc = evaluate_with(&b, veh, state, InputState::from_binds(&[b.pause]));
                    assert_eq!(esc.pad_buttons & (PAD_B | PAD_MENU), PAD_B, "{layout:?} Esc in a vehicle");
                    let rmb = evaluate_with(&b, veh, state, InputState::from_binds(&[b.veh_aim]));
                    assert_eq!(rmb.pad_buttons & (PAD_B | PAD_LB), PAD_B, "{layout:?} vehicle aim key");
                }
            }
        }
        // The phone's pickup-prompt override also follows the game's phone state.
        let b = KeyBindings::for_layout(Layout::Default);
        let body = PromptState {
            pickup_body: true,
            phone_up: true,
            ..PromptState::default()
        };
        let t = evaluate_with(&b, foot(false), body, InputState::from_binds(&[b.phone_open]));
        assert_eq!(t.pad_buttons & PAD_Y, 0);
        // Menus are untouched: Esc there is still the pause/back key.
        let menu = evaluate_with(&b, PlayContext::Menu, PHONE_NO_PROMPT, InputState::from_binds(&[b.pause]));
        assert_ne!(menu.pad_buttons & PAD_MENU, 0);
    }

    #[test]
    fn esc_and_rmb_keep_their_meaning_without_the_phone() {
        let b = KeyBindings::for_layout(Layout::Default);
        let none = PromptState::default();
        let esc = evaluate_with(&b, foot(true), none, InputState::from_binds(&[Bind::Esc]));
        assert_eq!(esc.pad_buttons & (PAD_B | PAD_MENU), PAD_MENU);
        let rmb = evaluate_with(&b, foot(true), none, InputState::from_binds(&[Bind::Rmb]));
        assert!(rmb.left_trigger);
        assert_eq!(rmb.pad_buttons & PAD_B, 0);
        // `evaluate` is `evaluate_with` with no prompts.
        let plain = evaluate(&b, foot(true), InputState::from_binds(&[Bind::Esc]));
        assert_eq!(plain.pad_buttons, esc.pad_buttons);
    }

    /// Every key of the GTA V layout does something wherever the menu says it works.
    #[test]
    fn no_dead_keys_in_the_gta_v_layout() {
        use crate::menu_ui::{gta_v, ACTIONS, CAR, FLY, FOOT};
        let b = gta_v();
        let scoped = PlayContext::OnFoot { armed: true, scoped: true };
        let does = |ctx, keys: &[Bind]| evaluate(&b, ctx, InputState::from_binds(keys)) != evaluate(&b, ctx, InputState::from_binds(&[]));
        for a in ACTIONS {
            let key = (a.get)(&b);
            if key == Bind::None {
                continue;
            }
            if a.places & FOOT != 0 {
                assert!(
                    [foot(false), foot(true), scoped]
                        .into_iter()
                        .any(|c| does(c, &[key]) || does(c, &[b.aim, key])),
                    "{} is dead on foot",
                    a.name
                );
            }
            if a.places & CAR != 0 {
                assert!(does(DRIVING, &[key]), "{} is dead in a vehicle", a.name);
            }
            if a.places & FLY != 0 {
                for kind in AIRCRAFT {
                    assert!(does(flying(kind), &[key]), "{} is dead in aircraft {kind}", a.name);
                }
            }
        }
    }

    /// The keys held together in real play all arrive, and none does something unwanted.
    #[test]
    fn gta_v_layout_in_play() {
        use SemAction::*;
        let b = crate::menu_ui::gta_v();
        let go = |ctx, keys: &[Bind]| evaluate(&b, ctx, InputState::from_binds(keys));
        let has = |p: &TickPlan, a: SemAction| p.actions & a.bit() != 0;
        let car = PlayContext::Vehicle {
            is_driver: true,
            vehicle_kind: 0,
        };

        // Running and jumping diagonally.
        let p = go(foot(false), &[Bind::W, Bind::D, Bind::Shift, Bind::Space]);
        assert!((p.stick_x, p.stick_y) == (1.0, Some(1.0)) && has(&p, Sprint) && p.pad_buttons == PAD_A);
        // Strafing in a gunfight: aim and shoot, no punch, no radio.
        let p = go(foot(true), &[Bind::A, Bind::Rmb, Bind::Lmb]);
        assert!(p.left_trigger && p.right_trigger && p.stick_x == -1.0 && p.actions == 0 && p.pad_buttons == 0);
        // Q takes cover and nothing else; in a car it is the radio and nothing else.
        let p = go(foot(true), &[Bind::Q]);
        assert_eq!((p.pad_buttons, p.actions), (PAD_RB, 0));
        let p = go(car, &[Bind::Q]);
        assert_eq!((p.pad_buttons, p.actions, p.hold), (0, 0, PAD_LEFT));
        // R reloads a gun, and hits without one.
        assert_eq!(go(foot(true), &[Bind::R]).pad_buttons, PAD_X);
        assert!(has(&go(foot(false), &[Bind::R]), MeleeAttack));
        // A drive-by through a handbrake turn.
        let p = go(car, &[Bind::W, Bind::A, Bind::Space, Bind::Rmb, Bind::Lmb]);
        assert!(p.right_trigger && p.stick_x == -1.0 && p.pad_buttons == PAD_A | PAD_RB && p.tap == PAD_LB);
        // Wheelies and stoppies, on full gas and while steering; not without the key, or for a passenger.
        let p = go(car, &[Bind::W, Bind::D, Bind::Ctrl]);
        assert!(p.right_trigger && p.stick_x == 1.0 && p.stick_y == Some(-1.0));
        assert_eq!(go(car, &[Bind::W, Bind::Shift]).stick_y, Some(1.0));
        assert_eq!(go(car, &[Bind::W]).stick_y, None);
        assert_eq!(
            go(
                PlayContext::Vehicle {
                    is_driver: false,
                    vehicle_kind: 0
                },
                &[Bind::Shift]
            )
            .stick_y,
            None
        );
        // The numpad flies, and does nothing to a car.
        for keys in [[Bind::Numpad8, Bind::Numpad4], [Bind::Numpad5, Bind::Numpad6]] {
            assert_eq!(go(car, &keys), go(car, &[]));
        }
        // A radio key of its own still works on foot.
        let own = KeyBindings {
            veh_radio_next: Bind::P,
            ..b
        };
        assert_eq!(evaluate(&own, foot(true), InputState::from_binds(&[Bind::P])).hold, PAD_LEFT);
        // Right click with no gun locks on and talks: it must not punch.
        let p = go(foot(false), &[Bind::Rmb]);
        assert!(p.left_trigger && p.pad_buttons == 0 && p.actions == 0);
        // G: the other shoulder while aiming, the explosives otherwise, never both.
        let p = go(foot(true), &[Bind::Rmb, Bind::G]);
        assert_eq!((p.pad_buttons, p.tap), (PAD_LEFT, 0));
        let p = go(foot(true), &[Bind::G]);
        assert_eq!((p.pad_buttons, p.tap), (0, PAD_RIGHT));
        // E does nothing while aiming a gun: its button would swap the weapon.
        assert_eq!(go(foot(true), &[Bind::Rmb, Bind::E]).pad_buttons, 0);
    }

    /// Every key of the GTA V layout against GTA VI's own control list (Default control scheme, Xbox).
    #[test]
    fn every_key_presses_the_button_gta_vi_lists() {
        use crate::menu_ui::{gta_v, ACTIONS, CAR, FLY, FOOT};
        #[derive(Clone, Copy, PartialEq, Debug)]
        enum Does {
            Press(u32),
            Tap(u32),
            Hold(u32),
            Both(PadCombo),
            /// The left stick.
            Stick(f32, f32),
            Lt,
            Rt,
        }
        use Does::*;
        let b = gta_v();
        let (gun, fists) = (foot(true), foot(false));
        let (car, air) = (DRIVING, flying(PLANE));
        let list: &[(&str, PlayContext, Does)] = &[
            // On foot.
            ("move_forward", fists, Stick(0.0, 1.0)),
            ("move_back", fists, Stick(0.0, -1.0)),
            ("move_left", fists, Stick(-1.0, 0.0)),
            ("move_right", fists, Stick(1.0, 0.0)),
            ("jump", fists, Press(PAD_A)),
            ("melee_block", fists, Press(PAD_A)),
            ("crouch", fists, Press(PAD_B)),
            ("cover", gun, Press(PAD_RB)),
            ("enter_vehicle", gun, Press(PAD_Y)),
            ("interact", fists, Press(PAD_Y)),
            ("shoot", gun, Rt),
            ("shoot", fists, Press(PAD_X)),
            ("aim", gun, Lt),
            ("aim", fists, Lt),
            ("reload", gun, Press(PAD_X)),
            ("melee_attack", fists, Press(PAD_X)),
            ("weapon_wheel", gun, Press(PAD_LB)),
            ("look_behind", fists, Press(PAD_RS)),
            ("detonate", gun, Tap(PAD_RIGHT)),
            // On foot and in vehicles.
            ("special", gun, Tap(PAD_LS | PAD_RS)),
            ("special", car, Tap(PAD_LS | PAD_RS)),
            ("camera_switch", fists, Both(PadCombo::Camera)),
            ("camera_switch", car, Both(PadCombo::Camera)),
            ("character_wheel", fists, Both(PadCombo::SwitchCharacter)),
            ("character_wheel", car, Both(PadCombo::SwitchCharacter)),
            ("partner_menu", fists, Hold(PAD_RIGHT)),
            ("partner_menu", car, Hold(PAD_RIGHT)),
            ("objective", fists, Press(PAD_DOWN)),
            ("objective", car, Press(PAD_DOWN)),
            ("map", fists, Press(PAD_VIEW)),
            ("map", car, Press(PAD_VIEW)),
            ("pause", fists, Press(PAD_MENU)),
            ("pause", car, Press(PAD_MENU)),
            ("phone_open", fists, Press(PAD_UP)),
            ("phone_open", car, Press(PAD_UP)),
            ("phone_up", fists, Press(PAD_UP)),
            ("phone_down", fists, Press(PAD_DOWN)),
            ("phone_left", fists, Press(PAD_LEFT)),
            ("phone_right", fists, Press(PAD_RIGHT)),
            // Vehicles.
            ("veh_accel", car, Rt),
            ("veh_brake", car, Lt),
            ("veh_steer_left", car, Stick(-1.0, 0.0)),
            ("veh_steer_right", car, Stick(1.0, 0.0)),
            ("veh_handbrake", car, Press(PAD_A)),
            ("enter_vehicle", car, Press(PAD_Y)),
            ("veh_shoot", car, Press(PAD_RB)),
            ("veh_aim", car, Tap(PAD_LB)),
            ("veh_weapon_cycle", car, Hold(PAD_LB)),
            ("veh_horn", car, Press(PAD_LS)),
            ("veh_headlights", car, Tap(PAD_B)),
            ("veh_duck", car, Hold(PAD_B)),
            ("veh_melee", car, Press(PAD_X)),
            ("veh_radio_next", car, Hold(PAD_LEFT)),
            ("veh_indicator_left", car, Tap(PAD_LEFT)),
            ("veh_indicator_right", car, Tap(PAD_RIGHT)),
            ("veh_look_behind", car, Press(PAD_RS)),
            ("look_behind", car, Press(PAD_RS)),
            ("veh_cinematic", car, Both(PadCombo::Cinematic)),
            ("veh_lean_forward", car, Stick(0.0, 1.0)),
            ("veh_lean_back", car, Stick(0.0, -1.0)),
            ("phone_up", car, Press(PAD_UP)),
            ("phone_down", car, Press(PAD_DOWN)),
            ("phone_left", car, Press(PAD_LEFT)),
            ("phone_right", car, Press(PAD_RIGHT)),
            // Planes and helicopters.
            ("fly_up", air, Rt),
            ("fly_down", air, Lt),
            ("fly_left", air, Press(PAD_X)),
            ("fly_right", air, Press(PAD_B)),
            ("fly_nose_down", air, Stick(0.0, 1.0)),
            ("fly_nose_up", air, Stick(0.0, -1.0)),
            ("fly_roll_left", air, Stick(-1.0, 0.0)),
            ("fly_roll_right", air, Stick(1.0, 0.0)),
            ("fly_gear", air, Tap(PAD_LS)),
            ("enter_vehicle", air, Press(PAD_Y)),
            ("veh_shoot", air, Press(PAD_RB)),
            ("veh_aim", air, Tap(PAD_LB)),
            ("veh_weapon_cycle", air, Hold(PAD_LB)),
            ("veh_radio_next", air, Press(PAD_LEFT)),
            ("veh_look_behind", air, Press(PAD_RS)),
            ("look_behind", air, Press(PAD_RS)),
            ("veh_cinematic", air, Both(PadCombo::Cinematic)),
            ("camera_switch", air, Both(PadCombo::Camera)),
            ("character_wheel", air, Both(PadCombo::SwitchCharacter)),
            ("partner_menu", air, Hold(PAD_RIGHT)),
            ("objective", air, Press(PAD_DOWN)),
            ("map", air, Press(PAD_VIEW)),
            ("pause", air, Press(PAD_MENU)),
            ("phone_open", air, Press(PAD_UP)),
            ("phone_up", air, Press(PAD_UP)),
            ("phone_down", air, Press(PAD_DOWN)),
            ("phone_left", air, Press(PAD_LEFT)),
            ("phone_right", air, Press(PAD_RIGHT)),
        ];
        for &(name, ctx, does) in list {
            let a = ACTIONS.iter().find(|a| a.key == format!("bind_{name}")).expect(name);
            assert_ne!((a.get)(&b), Bind::None, "{name} has no key");
            let p = evaluate(&b, ctx, InputState::from_binds(&[(a.get)(&b)]));
            let (mut pads, mut tap, mut hold, mut combo, mut stick, mut lt, mut rt) = (0, 0, 0, PadCombo::None, (0.0, 0.0), false, false);
            match does {
                Press(x) => pads = x,
                Tap(x) => tap = x,
                Hold(x) => hold = x,
                Both(x) => combo = x,
                Stick(x, y) => stick = (x, y),
                Lt => lt = true,
                Rt => rt = true,
            }
            // F with no gun out also grabs (RT), next to getting in (Y); tested armed here.
            assert_eq!((p.pad_buttons, p.tap, p.hold, p.combo), (pads, tap, hold, combo), "{name}");
            assert_eq!(
                (p.stick_x, p.stick_y.unwrap_or(0.0), p.left_trigger, p.right_trigger),
                (stick.0, stick.1, lt, rt),
                "{name}"
            );
        }
        // The list leaves out nothing that has a key, but what goes through the game's own actions.
        for a in ACTIONS.iter().filter(|a| (a.get)(&b) != Bind::None) {
            let own_action = [
                "bind_sprint",
                "bind_switch_shoulder",
                "bind_sniper_zoom_in",
                "bind_sniper_zoom_out",
                "bind_fly_mouse",
            ];
            for (place, at) in [(FOOT, Place::Foot), (CAR, Place::Driver), (FLY, Place::Pilot)] {
                assert!(
                    a.places & place == 0
                        || own_action.contains(&a.key)
                        || list.iter().any(|l| a.key == format!("bind_{}", l.0) && l.1.place() == at),
                    "{} isn't checked {at:?}",
                    a.name
                );
            }
        }
    }

    const AIRCRAFT: [u8; 3] = [PLANE, HELICOPTER, BLIMP];

    fn flying(vehicle_kind: u8) -> PlayContext {
        PlayContext::Vehicle {
            is_driver: true,
            vehicle_kind,
        }
    }

    /// In the air the keys fly, and those that only make sense in a car are quiet: on a controller
    /// their buttons turn the plane there, or pull up its wheels.
    #[test]
    fn aircraft_have_keys_of_their_own() {
        use crate::menu_ui::{self, gta_v, ACTIONS, FLY};
        let b = gta_v();
        let quiet = |ctx, keys: &[Bind]| evaluate(&b, ctx, InputState::from_binds(keys)) == evaluate(&b, ctx, InputState::default());
        for kind in AIRCRAFT {
            let ctx = flying(kind);
            assert!(ctx.flies());
            // Everything at once, as when banking into a climbing turn with the guns on.
            let p = evaluate(
                &b,
                ctx,
                InputState::from_binds(&[Bind::W, Bind::A, Bind::Numpad4, Bind::Numpad5, Bind::Lmb]),
            );
            assert!(p.right_trigger && !p.left_trigger);
            assert_eq!((p.stick_x, p.stick_y, p.pad_buttons), (-1.0, Some(-1.0), PAD_X | PAD_RB));
            for key in [
                Bind::H,
                Bind::X,
                Bind::Comma,
                Bind::Period,
                Bind::Ctrl,
                Bind::CapsLock,
                Bind::E,
                Bind::Numpad7,
                Bind::Numpad9,
            ] {
                assert!(quiet(ctx, &[key]), "{key:?} in aircraft {kind}");
            }
            // The mouse key flies the plane with the mouse, and does nothing else.
            let p = evaluate(&b, ctx, InputState::from_binds(&[b.fly_mouse]));
            assert_eq!(
                p,
                TickPlan {
                    fly_mouse: true,
                    ..evaluate(&b, ctx, InputState::default())
                }
            );
            // No key does anything that the menu doesn't say.
            for vk in 1..=254u8 {
                let mut raw = InputState::default();
                raw.set_vk(vk);
                let named = ACTIONS
                    .iter()
                    .any(|a| a.places & (FLY | menu_ui::PHONE) != 0 && (a.get)(&b).vks().contains(&vk))
                    || b.veh_handbrake.vks().contains(&vk);
                assert!(
                    named || evaluate(&b, ctx, raw) == evaluate(&b, ctx, InputState::default()),
                    "{vk:#x}"
                );
            }
            // With the phone up the rudder's buttons are the phone's: B would put it away.
            for key in [Bind::A, Bind::D] {
                assert_eq!(
                    evaluate_with(&b, ctx, PHONE, InputState::from_binds(&[key])).pad_buttons,
                    0,
                    "{key:?} with the phone"
                );
            }
            assert_eq!(
                evaluate_with(&b, ctx, PHONE, InputState::from_binds(&[Bind::Esc])).pad_buttons,
                PAD_B
            );
        }
        // Passengers don't fly, and nothing else that moves does.
        for vehicle_kind in 0..=255 {
            let ride = PlayContext::Vehicle {
                is_driver: false,
                vehicle_kind,
            };
            assert!(!ride.flies());
            assert_eq!(
                evaluate(&b, ride, InputState::from_binds(&[Bind::W, Bind::Numpad5])),
                evaluate(&b, PASSENGER, InputState::from_binds(&[Bind::W, Bind::Numpad5]))
            );
            assert_eq!(flying(vehicle_kind).flies(), AIRCRAFT.contains(&vehicle_kind));
        }
    }

    /// Settings saved before aircraft had keys of their own.
    #[test]
    fn old_names_of_the_flying_keys() {
        let load = |of: &[(&str, &'static str)]| {
            let mut b = crate::menu_ui::gta_v();
            b.apply_settings(|k| of.iter().find(|x| x.0 == k).map(|x| x.1));
            b
        };
        let b = load(&[("bind_veh_nose_up", "K"), ("bind_veh_roll_left", "J"), ("bind_veh_yaw_left", "Z")]);
        assert_eq!((b.fly_nose_up, b.fly_roll_left, b.fly_left), (Bind::K, Bind::J, Bind::Z));
        // The old default was the numpad: that isn't a choice, and A and D are better.
        let b = load(&[("bind_veh_yaw_left", "Num7"), ("bind_veh_yaw_right", "Num9")]);
        assert_eq!((b.fly_left, b.fly_right), (Bind::A, Bind::D));
        // The new names win.
        let b = load(&[("bind_fly_nose_up", "O"), ("bind_veh_nose_up", "K")]);
        assert_eq!(b.fly_nose_up, Bind::O);
    }

    #[test]
    fn the_place_fits_in_a_number() {
        for ctx in [
            PlayContext::Menu,
            foot(false),
            foot(true),
            PlayContext::OnFoot { armed: true, scoped: true },
        ] {
            assert_eq!(decode_ctx(encode_ctx(ctx)), ctx);
        }
        for vehicle_kind in 0..=255 {
            for is_driver in [false, true] {
                let ctx = PlayContext::Vehicle { is_driver, vehicle_kind };
                assert_eq!(decode_ctx(encode_ctx(ctx)), ctx);
            }
        }
    }

    /// What the game sees over time, at a slow 30 updates a second.
    #[test]
    fn taps_holds_and_combos_are_timed() {
        // The buttons down at each 33 ms tick while `plan` is held for `keys` ticks, 40 ticks in all.
        let run = |plan: TickPlan, keys: usize| -> Vec<u32> {
            let mut t = Timing::new();
            (0..40)
                .map(|i| t.buttons(&if i < keys { plan } else { TickPlan::default() }, 1000 + i as u64 * 33))
                .collect()
        };
        let ticks = |v: &[u32], bit: u32| v.iter().filter(|&&x| x & bit != 0).count();
        // Headlights: the same short tap from a quick press and from a long one.
        for keys in [1, 30] {
            let v = run(
                TickPlan {
                    tap: PAD_B,
                    ..Default::default()
                },
                keys,
            );
            assert_eq!(ticks(&v, PAD_B), 4, "{keys}");
            assert_eq!(v[0], PAD_B);
        }
        // Hiding in the car: held long enough even from a quick press, and as long as the key.
        assert_eq!(
            ticks(
                &run(
                    TickPlan {
                        hold: PAD_B,
                        ..Default::default()
                    },
                    1
                ),
                PAD_B
            ),
            16
        );
        assert_eq!(
            ticks(
                &run(
                    TickPlan {
                        hold: PAD_B,
                        ..Default::default()
                    },
                    30
                ),
                PAD_B
            ),
            30
        );
        // Combos: the first button held, then the second pressed once, then nothing, however long the key.
        for (combo, held, pressed) in [
            (PadCombo::Camera, PAD_DOWN, PAD_X),
            (PadCombo::Cinematic, PAD_DOWN, PAD_MENU),
            (PadCombo::SwitchCharacter, PAD_RIGHT, PAD_RB),
        ] {
            for keys in [1, 38] {
                let v = run(
                    TickPlan {
                        combo,
                        ..Default::default()
                    },
                    keys,
                );
                let first = v.iter().position(|&x| x & pressed != 0).unwrap();
                let last = v.iter().rposition(|&x| x & pressed != 0).unwrap();
                assert!(first >= 15 && (2..=3).contains(&(last - first)), "{combo:?} {first} {last}");
                assert!(
                    v[..=last + 1].iter().all(|x| x & held != 0) && v[last + 3..].iter().all(|&x| x == 0),
                    "{combo:?}"
                );
            }
        }
        // The handbrake goes on through one. The pause menu ends it, and comes once its buttons are up.
        let v = run(
            TickPlan {
                combo: PadCombo::Camera,
                pad_buttons: PAD_A | PAD_MENU,
                ..Default::default()
            },
            10,
        );
        assert!(v[..10].iter().all(|x| x & PAD_A != 0 && x & (PAD_DOWN | PAD_X) == 0));
        assert_eq!(v.iter().position(|x| x & PAD_MENU != 0), Some(2));
        // Pressing twice works twice.
        let mut t = Timing::new();
        let lights = TickPlan {
            tap: PAD_B,
            ..Default::default()
        };
        let seen: Vec<bool> = [(0, true), (120, false), (240, true), (400, false)]
            .map(|(ms, on)| t.buttons(&if on { lights } else { TickPlan::default() }, 1000 + ms) & PAD_B != 0)
            .to_vec();
        assert_eq!(seen, [true, false, true, false]);
    }

    /// The buttons at each 33 ms tick, for the plans that start at the given ticks.
    fn timed(plans: &[(usize, TickPlan)], ticks: usize) -> Vec<u32> {
        let mut t = Timing::new();
        let mut plan = TickPlan::NOTHING;
        (0..ticks)
            .map(|i| {
                if let Some(p) = plans.iter().find(|p| p.0 == i) {
                    plan = p.1;
                }
                t.buttons(&plan, 1000 + i as u64 * 33)
            })
            .collect()
    }

    /// `(first tick, last tick)` of each press of `bit`.
    fn presses(v: &[u32], bit: u32) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for (i, _) in v.iter().enumerate().filter(|(_, x)| **x & bit != 0) {
            match out.last_mut() {
                Some(p) if p.1 + 1 == i => p.1 = i,
                _ => out.push((i, i)),
            }
        }
        out
    }

    #[test]
    fn keys_pressed_during_a_combo_are_not_lost() {
        let (none, camera) = (
            TickPlan::NOTHING,
            TickPlan {
                combo: PadCombo::Camera,
                ..TickPlan::NOTHING
            },
        );
        let button = |pad_buttons| TickPlan {
            pad_buttons,
            ..TickPlan::NOTHING
        };
        // V, then Ctrl while the camera is still changing: both happen, one after the other.
        let v = timed(&[(0, camera), (2, none), (6, button(PAD_B)), (9, none)], 60);
        assert_eq!(presses(&v, PAD_X).len(), 1);
        let (down, crouch) = (presses(&v, PAD_DOWN), presses(&v, PAD_B));
        assert!(
            down.len() == 1 && crouch.len() == 1 && crouch[0].0 > down[0].1 + 1,
            "{down:?} {crouch:?}"
        );
        assert!(crouch[0].1 - crouch[0].0 >= 2);
        // The same with one that is held: the radio.
        let v = timed(&[(0, camera), (2, none), (6, TickPlan { hold: PAD_LEFT, ..none }), (9, none)], 60);
        assert!(presses(&v, PAD_LEFT)[0].1 - presses(&v, PAD_LEFT)[0].0 >= 14);
        // V three times: three cameras on, in one go.
        let v = timed(&[(0, camera), (2, none), (6, camera), (8, none), (12, camera), (14, none)], 90);
        assert_eq!((presses(&v, PAD_DOWN).len(), presses(&v, PAD_X).len()), (1, 3));
        // Alt after V: the camera, then the other character.
        let switch = TickPlan {
            combo: PadCombo::SwitchCharacter,
            ..none
        };
        let v = timed(&[(0, camera), (2, none), (6, switch), (8, none)], 90);
        let order = [PAD_DOWN, PAD_X, PAD_RIGHT, PAD_RB].map(|bit| presses(&v, bit));
        assert!(order.iter().all(|p| p.len() == 1) && order[2][0].0 > order[0][0].1, "{order:?}");
        assert!(order[3][0].0 - order[2][0].0 >= 15, "held long enough: {order:?}");
        // Esc doesn't wait, and what was planned is off.
        let v = timed(&[(0, camera), (2, none), (6, button(PAD_MENU)), (9, none)], 60);
        assert_eq!((presses(&v, PAD_X).len(), presses(&v, PAD_MENU)), (0, std::vec![(8, 11)]));
        // Nothing goes on after it, at any frame rate.
        for step in [8, 16, 33, 50] {
            let mut t = Timing::new();
            let v: Vec<u32> = (0..400)
                .map(|i| t.buttons(if i == 0 { &camera } else { &none }, 1000 + i * step))
                .collect();
            assert_eq!((presses(&v, PAD_DOWN).len(), presses(&v, PAD_X).len()), (1, 1));
            assert_eq!(v[1200 / step as usize..].iter().max(), Some(&0));
        }
    }

    /// A game that answers to the buttons: what the keys do over time, as the player sees it.
    struct Story {
        player: Player,
        ctx: PlayContext,
        prompts: PromptState,
        /// Where the pause menu was opened, and how long the game takes to react.
        behind: PlayContext,
        react_in: Vec<(usize, PlayContext, bool)>,
        last: TickPlan,
        tick: u64,
        log: Vec<&'static str>,
    }

    impl Story {
        const STEP_MS: u64 = 33;

        fn new(ctx: PlayContext) -> Self {
            let mut s = Self {
                player: Player::new(),
                ctx,
                prompts: PromptState::default(),
                behind: ctx,
                react_in: Vec::new(),
                last: TickPlan::NOTHING,
                tick: 0,
                log: Vec::new(),
            };
            s.hold(&[], 300);
            s
        }

        /// Holds `keys` for `ms`. Gives the plan of every tick.
        fn hold(&mut self, keys: &[Bind], ms: u64) -> Vec<TickPlan> {
            let raw = InputState::from_binds(keys);
            (0..ms.div_ceil(Self::STEP_MS))
                .map(|i| self.step(raw.vk_bits, if i == 0 { raw.wheel * 120 } else { 0 }))
                .collect()
        }

        /// Presses `keys` for a moment, and waits.
        fn press(&mut self, keys: &[Bind]) -> Vec<TickPlan> {
            let mut v = self.hold(keys, 100);
            v.extend(self.hold(&[], 400));
            v
        }

        fn step(&mut self, keys: KeySet, moved: i32) -> TickPlan {
            let b = crate::menu_ui::gta_v();
            self.tick += 1;
            let plan = self.player.tick(
                &b,
                self.ctx,
                self.prompts,
                keys,
                moved,
                None,
                false,
                1000 + self.tick * Self::STEP_MS,
            );
            let new = plan.pad_buttons & !self.last.pad_buttons;
            let acts = plan.actions & !self.last.actions;
            self.last = plan;
            for r in &mut self.react_in {
                r.0 -= 1;
            }
            if let Some(i) = self.react_in.iter().position(|r| r.0 == 0) {
                let (_, ctx, phone) = self.react_in.remove(i);
                (self.ctx, self.prompts.phone_open) = (ctx, phone);
            }
            let phone = self.prompts.phone_open;
            let hit = |bits: u32| new & bits != 0;
            // What it does, and then where the player is, with the phone or not, after so many ticks.
            let answer = match self.ctx {
                _ if !self.react_in.is_empty() => None,
                PlayContext::Menu if hit(PAD_MENU | PAD_VIEW | PAD_B) || acts & SemAction::FrontendCancel.bit() != 0 => {
                    Some(("menu closed", self.behind, false, 2))
                }
                PlayContext::Menu => None,
                ctx if phone && hit(PAD_B) => Some(("phone away", ctx, false, 3)),
                ctx if phone && hit(PAD_A) => Some(("picked", ctx, true, 1)),
                _ if phone => None,
                ctx if hit(PAD_MENU | PAD_VIEW) => {
                    self.behind = ctx;
                    Some((if hit(PAD_MENU) { "menu" } else { "map" }, PlayContext::Menu, false, 2))
                }
                ctx if hit(PAD_UP) => Some(("phone", ctx, true, 3)),
                PlayContext::OnFoot { .. } if hit(PAD_Y) => Some(("in", DRIVING, false, 10)),
                PlayContext::Vehicle { .. } if hit(PAD_Y) => Some(("out", foot(false), false, 10)),
                ctx @ PlayContext::Vehicle { .. } if hit(PAD_LS) => Some(("horn", ctx, false, 1)),
                ctx @ PlayContext::OnFoot { .. } if hit(PAD_B) => Some(("crouch", ctx, false, 1)),
                _ => None,
            };
            if let Some((what, ctx, phone, ticks)) = answer {
                self.log.push(what);
                self.react_in.push((ticks, ctx, phone));
            }
            if new & PAD_X != 0 && plan.pad_buttons & PAD_DOWN != 0 {
                self.log.push("camera");
            } else if new & PAD_RB != 0 && plan.pad_buttons & PAD_RIGHT != 0 {
                self.log.push("switch");
            }
            plan
        }

        fn log(&mut self) -> Vec<&'static str> {
            self.hold(&[], 1000);
            core::mem::take(&mut self.log)
        }
    }

    const DRIVING: PlayContext = PlayContext::Vehicle {
        is_driver: true,
        vehicle_kind: 0,
    };
    const PASSENGER: PlayContext = PlayContext::Vehicle {
        is_driver: false,
        vehicle_kind: 0,
    };

    #[test]
    fn one_press_does_one_thing() {
        let esc = || PlayContext::OnFoot {
            armed: true,
            scoped: false,
        };
        // However long Esc is held, it opens the menu, and the next one closes it.
        for ms in [40, 100, 300, 1500] {
            let mut s = Story::new(esc());
            s.hold(&[Bind::Esc], ms);
            assert_eq!(s.log(), ["menu"], "{ms}");
            s.hold(&[Bind::Esc], ms);
            assert_eq!(s.log(), ["menu closed"], "{ms}");
        }
        // With the phone up it puts the phone away, and only that.
        let mut s = Story::new(esc());
        s.press(&[Bind::Up]);
        s.hold(&[Bind::Esc], 500);
        assert_eq!(s.log(), ["phone", "phone away"]);
        for key in [Bind::Rmb, Bind::Backspace] {
            s.press(&[Bind::Up]);
            let plans = s.hold(&[key], 500);
            assert!(plans.iter().all(|p| !p.left_trigger), "{key:?} doesn't start aiming");
            assert_eq!(s.log(), ["phone", "phone away"]);
        }
        // M opens the map and closes it. E and F get in without honking or getting out again.
        for ms in [100, 600] {
            let mut s = Story::new(foot(false));
            s.hold(&[Bind::M], ms);
            assert_eq!(s.log(), ["map"]);
            s.hold(&[Bind::M], ms);
            assert_eq!(s.log(), ["menu closed"]);
            s.hold(&[Bind::E], ms);
            assert_eq!(s.log(), ["in"]);
            s.hold(&[Bind::F], ms);
            assert_eq!(s.log(), ["out"]);
            s.hold(&[Bind::F], ms);
            s.hold(&[], 300);
            s.hold(&[Bind::E], ms);
            assert_eq!(s.log(), ["in", "horn"]);
        }
        // Backspace leaves the menu and doesn't crouch.
        let mut s = Story::new(foot(false));
        s.press(&[Bind::Esc]);
        s.hold(&[Bind::Backspace], 400);
        assert_eq!(s.log(), ["menu", "menu closed"]);
        s.press(&[Bind::Ctrl]);
        assert_eq!(s.log(), ["crouch"]);
    }

    #[test]
    fn keys_right_after_v_still_work() {
        let after_v = |keys: &[Bind]| {
            let mut s = Story::new(foot(false));
            s.hold(&[Bind::V], 80);
            s.hold(&[], 60);
            for &key in keys {
                s.hold(&[key], 80);
                s.hold(&[], 60);
            }
            s.hold(&[], 2000);
            s.log()
        };
        assert_eq!(after_v(&[]), ["camera"]);
        assert_eq!(after_v(&[Bind::V]), ["camera", "camera"]);
        assert_eq!(after_v(&[Bind::V, Bind::V]), ["camera", "camera", "camera"]);
        assert_eq!(after_v(&[Bind::Ctrl]), ["camera", "crouch"]);
        assert_eq!(after_v(&[Bind::Up]), ["camera", "phone"]);
        assert_eq!(after_v(&[Bind::Alt]), ["camera", "switch"]);
        assert_eq!(after_v(&[Bind::Esc]), ["menu"]);
        assert_eq!(after_v(&[Bind::M]), ["map"]);
    }

    #[test]
    fn what_is_held_goes_on_or_stops_with_the_place() {
        let gun = PlayContext::OnFoot {
            armed: true,
            scoped: false,
        };
        // Walking and aiming stop for the menu and go on after it; the menu doesn't scroll.
        let mut s = Story::new(gun);
        assert!(s
            .hold(&[Bind::W, Bind::Rmb], 200)
            .iter()
            .all(|p| p.stick_y == Some(1.0) && p.left_trigger));
        s.hold(&[Bind::W, Bind::Rmb, Bind::Esc], 100);
        let inside = s.hold(&[Bind::W, Bind::Rmb], 300);
        assert!(inside[2..]
            .iter()
            .all(|p| p.stick_y == Some(0.0) && !p.left_trigger && p.pad_buttons == 0));
        s.hold(&[Bind::W, Bind::Rmb, Bind::Esc], 100);
        let after = s.hold(&[Bind::W, Bind::Rmb], 300);
        assert!(after[3..]
            .iter()
            .all(|p| p.stick_y == Some(1.0) && p.left_trigger && p.pad_buttons == 0));
        assert_eq!(s.log(), ["menu", "menu closed"]);
        // Driving starts with the keys that are held already, crouching doesn't start with Ctrl from the bike.
        let mut s = Story::new(foot(false));
        s.hold(&[Bind::W], 100);
        s.ctx = DRIVING;
        assert!(s
            .hold(&[Bind::W, Bind::Ctrl], 200)
            .iter()
            .all(|p| p.right_trigger && p.stick_y == Some(-1.0)));
        s.ctx = foot(false);
        s.hold(&[Bind::W, Bind::Ctrl], 200);
        assert_eq!(s.log(), [] as [&str; 0]);
        // The weapon wheel stays open for as long as Tab is down, whatever the game says meanwhile.
        let mut s = Story::new(gun);
        s.hold(&[Bind::Tab], 100);
        s.ctx = PlayContext::Menu;
        assert!(s.hold(&[Bind::Tab], 500).iter().all(|p| p.pad_buttons == PAD_LB));
        s.ctx = gun;
        assert!(s.hold(&[Bind::Tab], 200).iter().all(|p| p.pad_buttons == PAD_LB));
        // The gun goes on firing when the hand changes guns, and stops for the phone.
        let mut s = Story::new(gun);
        s.hold(&[Bind::Lmb], 100);
        s.ctx = foot(false);
        s.hold(&[Bind::Lmb], 60);
        s.ctx = gun;
        assert!(s.hold(&[Bind::Lmb], 100).iter().all(|p| p.right_trigger));
        s.prompts.phone_open = true;
        assert!(s.hold(&[Bind::Lmb], 100).iter().all(|p| !p.right_trigger && p.pad_buttons == 0));
        s.hold(&[], 200);
        assert!(s.hold(&[Bind::Lmb], 100).iter().all(|p| !p.right_trigger && p.pad_buttons == PAD_A));
    }

    #[test]
    fn letting_go_of_the_aim_does_not_change_what_g_and_f_do() {
        let gun = PlayContext::OnFoot {
            armed: true,
            scoped: false,
        };
        let buttons = |ctx, keys: &[(&[Bind], u64)]| {
            let mut s = Story::new(ctx);
            let plans: Vec<TickPlan> = keys.iter().flat_map(|(keys, ms)| s.hold(keys, *ms)).collect();
            (
                plans.iter().fold(0, |all, p| all | p.pad_buttons),
                plans.iter().any(|p| p.right_trigger),
            )
        };
        use Bind::{Rmb, F, G};
        // The other shoulder, and no explosives go off. The other way round it is one press too.
        assert_eq!(
            buttons(gun, &[(&[Rmb], 300), (&[Rmb, G], 100), (&[G], 100), (&[], 300)]).0,
            PAD_LEFT
        );
        assert_eq!(buttons(gun, &[(&[G], 100), (&[Rmb, G], 100), (&[Rmb], 300)]).0, PAD_RIGHT);
        // Swapping guns doesn't get into the next car.
        assert_eq!(buttons(gun, &[(&[Rmb], 300), (&[Rmb, F], 100), (&[F], 100), (&[], 300)]).0, 0);
        // F next to a car is only its button; the grab needs someone locked on.
        assert_eq!(buttons(foot(false), &[(&[F], 100), (&[], 300)]), (PAD_Y, false));
        assert_eq!(buttons(foot(false), &[(&[Rmb], 200), (&[Rmb, F], 100), (&[], 300)]), (PAD_Y, true));
    }

    #[test]
    fn e_lets_go_when_the_gun_is_picked_up() {
        let mut s = Story::new(foot(false));
        s.prompts.pickup_weapon = true;
        assert!(s.hold(&[Bind::E], 100).iter().all(|p| p.pad_buttons == PAD_LB));
        s.prompts.pickup_weapon = false;
        assert!(
            s.hold(&[Bind::E], 200).iter().all(|p| p.pad_buttons == 0),
            "no weapon wheel, no car door"
        );
        s.prompts.pickup_weapon = true;
        assert!(
            s.hold(&[Bind::E], 200).iter().all(|p| p.pad_buttons == 0),
            "and it doesn't swap back"
        );
    }

    #[test]
    fn alt_tab_does_not_switch_characters() {
        let mut s = Story::new(foot(false));
        s.hold(&[Bind::Alt], 100);
        s.hold(&[Bind::Alt, Bind::Tab], 100);
        s.player.away();
        assert!(s.hold(&[Bind::Alt, Bind::Tab], 300).iter().all(|p| p.pad_buttons == 0));
        assert_eq!(s.log(), [] as [&str; 0]);
        s.press(&[Bind::Alt]);
        assert_eq!(s.log(), ["switch"]);
        s.hold(&[Bind::Alt], 1000);
        assert_eq!(s.log(), ["switch"]);
    }

    #[test]
    fn driver_and_passenger_use_their_own_triggers() {
        let b = crate::menu_ui::gta_v();
        let plan = |ctx, keys: &[Bind]| evaluate(&b, ctx, InputState::from_binds(keys));
        // Both pedals: a burnout.
        let both = plan(DRIVING, &[Bind::W, Bind::S]);
        assert!(both.left_trigger && both.right_trigger);
        // The driver's click fires with RB and doesn't touch the gas; a passenger's triggers aim and fire.
        let shot = plan(DRIVING, &[Bind::Lmb]);
        assert_eq!((shot.pad_buttons, shot.right_trigger, shot.actions), (PAD_RB, false, 0));
        let shot = plan(PASSENGER, &[Bind::Lmb]);
        assert_eq!(
            (shot.pad_buttons, shot.right_trigger, shot.actions),
            (PAD_RB, true, SemAction::VehPassengerAttack.bit())
        );
        let aim = plan(PASSENGER, &[Bind::Rmb]);
        assert_eq!(
            (aim.tap, aim.left_trigger, aim.actions),
            (0, true, SemAction::VehPassengerAim.bit())
        );
        assert_eq!(plan(DRIVING, &[Bind::Rmb]).tap, PAD_LB);
    }

    #[test]
    fn the_phone_has_the_d_pad_to_itself() {
        let b = crate::menu_ui::gta_v();
        let phone = PromptState {
            phone_open: true,
            ..Default::default()
        };
        for ctx in [foot(false), foot(true), DRIVING, PASSENGER] {
            let plan = |key| evaluate_with(&b, ctx, phone, InputState::from_binds(&[key]));
            for key in [Bind::V, Bind::B, Bind::Z, Bind::Alt] {
                let p = plan(key);
                assert_eq!(
                    (p.pad_buttons, p.tap, p.hold, p.combo),
                    (0, 0, 0, PadCombo::None),
                    "{key:?} {ctx:?}"
                );
            }
            // A click picks, and never shoots or punches; the wheel goes through the list.
            for (key, pad) in [
                (Bind::Lmb, PAD_A),
                (Bind::Enter, PAD_A),
                (Bind::WheelUp, PAD_UP),
                (Bind::WheelDown, PAD_DOWN),
            ] {
                let p = plan(key);
                assert_eq!((p.pad_buttons, p.right_trigger, p.actions), (pad, false, 0), "{key:?} {ctx:?}");
            }
        }
    }

    #[test]
    fn scrolling_opens_the_wheel_only_when_asked() {
        let b = crate::menu_ui::gta_v();
        let gun = PlayContext::OnFoot {
            armed: true,
            scoped: false,
        };
        let run = |wheel_ms: Option<u64>, mouse_at: usize| -> Vec<TickPlan> {
            let mut p = Player::new();
            (0..60)
                .map(|i| {
                    p.tick(
                        &b,
                        gun,
                        PromptState::default(),
                        [0; 4],
                        if i == 2 { 120 } else { 0 },
                        wheel_ms,
                        i == mouse_at,
                        1000 + i as u64 * 33,
                    )
                })
                .collect()
        };
        let next = SemAction::SelectNextWeapon.bit();
        let v = run(None, 99);
        assert!(v[2].actions == next && v.iter().all(|p| p.pad_buttons == 0) && v[6..].iter().all(|p| p.actions == 0));
        let open = |v: Vec<TickPlan>| v.iter().filter(|p| p.pad_buttons == PAD_LB && p.actions == 0).count();
        assert!((15..=18).contains(&open(run(Some(500), 99))));
        assert!((22..=25).contains(&open(run(Some(500), 10))), "the mouse is still picking");
    }

    /// An action this build of the game doesn't have still works through its button.
    #[test]
    fn missing_actions_use_their_button() {
        let stand_in = |actions, ctx| stand_in(actions, ctx, &Buttons::DEFAULT);
        assert_eq!(stand_in(SemAction::Sprint.bit(), foot(false)), PAD_LS);
        assert_eq!(stand_in(SemAction::MeleeBlock.bit(), foot(false)), 0);
        assert_eq!(
            stand_in(
                SemAction::VehPushbikeSprint.bit(),
                PlayContext::Vehicle {
                    is_driver: true,
                    vehicle_kind: 0
                }
            ),
            0
        );
    }

    #[test]
    fn e_picks_up_weapons_and_bodies_only_with_their_prompts() {
        let b = KeyBindings::for_layout(Layout::Default);
        let e = InputState::from_binds(&[Bind::E]);
        let t = InputState::from_binds(&[Bind::T]);

        let weapon = PromptState {
            pickup_weapon: true,
            ..PromptState::default()
        };
        let p = evaluate_with(&b, foot(false), weapon, e);
        assert_eq!(p.pad_buttons & (PAD_LB | PAD_RIGHT), PAD_LB);
        assert_ne!(p.actions & SemAction::Pickup.bit(), 0);
        // T still opens the phone with only a weapon prompt up.
        assert_eq!(evaluate_with(&b, foot(false), weapon, t).pad_buttons & (PAD_UP | PAD_Y), PAD_UP);

        let body = PromptState {
            pickup_body: true,
            ..PromptState::default()
        };
        let p = evaluate_with(&b, foot(true), body, e);
        assert_eq!(p.pad_buttons & (PAD_Y | PAD_LB | PAD_RIGHT), PAD_Y);
        assert_ne!(p.actions & SemAction::Pickup.bit(), 0);
        // T opens the phone all the same.
        assert_eq!(evaluate_with(&b, foot(true), body, t).pad_buttons & (PAD_Y | PAD_UP), PAD_UP);

        // No prompt: E interacts (never D-pad right, which sets off explosives), T opens the phone.
        let none = PromptState::default();
        assert_eq!(evaluate_with(&b, foot(false), none, e).pad_buttons, PAD_Y);
        assert_eq!(evaluate_with(&b, foot(false), none, t).pad_buttons & (PAD_UP | PAD_Y), PAD_UP);
        // The arrow-key phone_up still sends D-pad up even with a body prompt.
        let up = InputState::from_binds(&[Bind::Up]);
        assert_ne!(evaluate_with(&b, foot(false), body, up).pad_buttons & PAD_UP, 0);
    }

    const CLASSIC: PromptState = PromptState {
        phone_open: false,
        pickup_weapon: false,
        pickup_body: false,
        phone_up: false,
        classic: true,
    };

    #[test]
    fn keys_do_the_same_on_the_classic_scheme() {
        let b = crate::menu_ui::gta_v();
        let go = |ctx, prompts, keys: &[Bind]| evaluate_with(&b, ctx, prompts, InputState::from_binds(keys));
        let sent = |p: &TickPlan| (p.pad_buttons, p.tap, p.hold);
        let (gun, fists) = (foot(true), foot(false));
        for (key, ctx, default, classic) in [
            (b.jump, gun, (PAD_A, 0, 0), (PAD_X, 0, 0)),
            (b.jump, fists, (PAD_A, 0, 0), (PAD_X, 0, 0)),
            (b.crouch, gun, (PAD_B, 0, 0), (PAD_LS, 0, 0)),
            (b.reload, gun, (PAD_X, 0, 0), (PAD_B, 0, 0)),
            (b.shoot, fists, (PAD_X, 0, 0), (PAD_B, 0, 0)),
            (b.veh_headlights, DRIVING, (0, PAD_B, 0), (0, PAD_X, 0)),
            (b.veh_duck, DRIVING, (0, 0, PAD_B), (0, 0, PAD_X)),
            (b.veh_melee, DRIVING, (PAD_X, 0, 0), (PAD_B, 0, 0)),
        ] {
            assert_eq!(sent(&go(ctx, PromptState::default(), &[key])), default, "{key:?}");
            assert_eq!(sent(&go(ctx, CLASSIC, &[key])), classic, "{key:?}");
        }
        // Everything else is the same on both, turned around, and the phone, the menus and aircraft keep theirs.
        const FOUR: u32 = PAD_A | PAD_B | PAD_X | PAD_LS;
        let turned = |pads: u32, foot: bool| {
            let to = |from: u32, to: u32| if pads & from != 0 { to } else { 0 };
            match foot {
                true => pads & !FOUR | to(PAD_A, PAD_X) | to(PAD_X, PAD_B) | to(PAD_B, PAD_LS),
                false => pads & !(PAD_X | PAD_B) | to(PAD_X, PAD_B) | to(PAD_B, PAD_X),
            }
        };
        for key in b.all_binds() {
            for (ctx, is_foot) in [(gun, true), (fists, true), (DRIVING, false)] {
                for with in [Bind::None, b.aim, b.veh_aim, b.move_forward] {
                    let (x, y) = (go(ctx, PromptState::default(), &[key, with]), go(ctx, CLASSIC, &[key, with]));
                    let enter = if is_foot && key == b.phone_accept { PAD_A } else { 0 };
                    assert_eq!(y.pad_buttons, turned(x.pad_buttons, is_foot) | enter, "{key:?} {with:?} {ctx:?}");
                    let taps = |p: &TickPlan| {
                        if is_foot {
                            (p.tap, p.hold)
                        } else {
                            (turned(p.tap, false), turned(p.hold, false))
                        }
                    };
                    assert_eq!((y.tap, y.hold), taps(&x), "{key:?} {with:?} {ctx:?}");
                    assert_eq!(
                        (x.left_trigger, x.right_trigger, x.combo),
                        (y.left_trigger, y.right_trigger, y.combo)
                    );
                }
            }
        }
        // Both sticks in would be something else.
        let both = go(fists, CLASSIC, &[b.crouch, b.look_behind]);
        assert_eq!(both.pad_buttons, PAD_RS);
        let moved = [
            b.jump,
            b.crouch,
            b.reload,
            b.shoot,
            b.melee_attack,
            b.veh_headlights,
            b.veh_duck,
            b.veh_melee,
            b.phone_accept,
        ];
        for key in b.all_binds() {
            for ctx in [gun, fists, DRIVING, flying(PLANE), flying(HELICOPTER), PlayContext::Menu] {
                let same = |x, y| assert_eq!(go(ctx, x, &[key]), go(ctx, y, &[key]), "{key:?} in {ctx:?}");
                for phone in [PHONE, PHONE_NO_PROMPT] {
                    same(phone, PromptState { classic: true, ..phone });
                }
                if !moved.contains(&key) || ctx == PlayContext::Menu || ctx.flies() {
                    same(PromptState::default(), CLASSIC);
                }
            }
        }
        // The parachute opens with the button that jumps on the other scheme.
        let opens = |prompts| go(fists, prompts, &[b.jump]).actions & SemAction::ParachuteDeploy.bit() != 0;
        assert!(opens(CLASSIC) && !opens(PromptState::default()));
        // For what isn't active.
        let classic = |a: SemAction| stand_in(a.bit(), foot(true), &Buttons::CLASSIC);
        assert_eq!(classic(SemAction::Sprint), PAD_A);
        assert_eq!(classic(SemAction::MeleeAttack), PAD_B);
        assert_eq!(classic(SemAction::QuickSwapWeapon), PAD_RB);
    }

    #[test]
    fn a_key_held_into_a_car_keeps_its_button_on_the_classic_scheme() {
        let b = crate::menu_ui::gta_v();
        let mut keys: KeySet = [0; 4];
        for &vk in b.jump.vks() {
            crate::input::put(&mut keys, vk, true);
        }
        let mut p = Player::new();
        let mut go = |ctx, keys, now| p.tick(&b, ctx, CLASSIC, keys, 0, None, false, now).pad_buttons;
        assert_eq!(go(foot(false), [0; 4], 1000), 0);
        assert_eq!(go(foot(false), keys, 1016) & (PAD_A | PAD_X), PAD_X);
        assert_eq!(go(DRIVING, keys, 1032) & PAD_A, 0, "no handbrake from a jump");
    }

    #[test]
    fn prompts_name_the_right_keys_on_the_classic_scheme() {
        let b = crate::menu_ui::gta_v();
        let on = |prompts, src| bind_for_pad(&b, foot(true), prompts, src);
        assert_eq!(on(CLASSIC, PadSource::X), Some(b.jump));
        assert_eq!(on(CLASSIC, PadSource::A), Some(b.phone_accept));
        assert_eq!(on(CLASSIC, PadSource::B), Some(b.reload));
        assert!(bind_contradicts(&b, foot(true), CLASSIC, b.sprint, PadSource::LS));
        assert!(!bind_contradicts(&b, foot(true), PromptState::default(), b.sprint, PadSource::LS));
        assert_eq!(PromptState::decode(CLASSIC.encode()), CLASSIC);
    }

    #[test]
    fn the_scheme_is_told_by_what_the_game_does() {
        const JUMP: u32 = 1;
        const SPRINT: u32 = 2;
        const DUCK: u32 = 4;
        const MELEE: u32 = 8;
        let after = |ticks: &[(u32, u32)]| {
            let mut w = SchemeWatch::new();
            ticks.iter().map(|&(pads, on)| w.look(pads, on)).last().unwrap()
        };
        for (button, on, is) in [
            (PAD_A, JUMP, Some(false)),
            (PAD_A, SPRINT, Some(true)),
            (PAD_LS, SPRINT, Some(false)),
            (PAD_LS, DUCK, Some(true)),
            (PAD_B, DUCK, Some(false)),
            (PAD_B, MELEE, Some(true)),
            (PAD_X, MELEE, Some(false)),
            (PAD_X, JUMP, Some(true)),
            // Neither has it like that, or both.
            (PAD_A, 0, None),
            (PAD_A, DUCK, None),
            (PAD_A, JUMP | SPRINT, None),
            (PAD_X, SPRINT, None),
            (PAD_Y, JUMP, None),
            (0, JUMP, None),
        ] {
            assert_eq!(after(&[(button, on); 3]), is, "{button:#x} {on}");
            // Other buttons and the D-pad don't matter, another of the four does, and so do both sticks.
            assert_eq!(after(&[(button | PAD_RB | PAD_UP, on); 3]), is);
            assert_eq!(after(&[(button | PAD_A | PAD_B | PAD_X, on); 3]), None);
            assert_eq!(after(&[(button | PAD_RS, on); 3]), None);
            // Not at once: the game may still be at the button before.
            assert_eq!(after(&[(button, on); 2]), None);
            assert_eq!(
                after(&[(PAD_LS, SPRINT), (PAD_LS, SPRINT), (button, on)]).filter(|_| button != PAD_LS),
                None
            );
        }
        // A quick change from sprinting to jumping: the game is late by up to two ticks.
        let late = [
            (PAD_LS, SPRINT),
            (PAD_LS, SPRINT),
            (PAD_LS, SPRINT),
            (PAD_A, SPRINT),
            (PAD_A, SPRINT),
        ];
        assert_eq!(after(&late), None);
        assert_eq!(after(&[late.as_slice(), &[(PAD_A, JUMP)]].concat()), Some(false));
    }

    #[test]
    fn a_jump_that_the_game_ignores() {
        const DUCK: u32 = 4;
        let ticks = |w: &mut SchemeWatch, ticks: &[(u32, u32)]| {
            for &(pads, on) in ticks {
                w.look(pads, on);
            }
            w.is_ignored(PAD_A, 1, ticks[ticks.len() - 1].1)
        };
        let mut w = SchemeWatch::new();
        assert!(!ticks(&mut w, &[(PAD_A, 0); 9]), "it can't be told what it does with buttons");
        assert!(
            !ticks(&mut w, &[(0, DUCK), (PAD_A, 0), (PAD_A, 0), (PAD_A, 0)]),
            "that was no button"
        );
        assert!(!ticks(&mut w, &[(PAD_B, DUCK)]), "not our button");
        assert!(!ticks(&mut w, &[(PAD_A, 0); 2]), "it may not have seen it yet");
        assert!(ticks(&mut w, &[(PAD_A, 0)]) && ticks(&mut w, &[(PAD_A, 0)]));
        assert!(!w.is_ignored(PAD_A, 0, 0), "it didn't look");
        assert!(!w.is_ignored(PAD_X, 1, 0), "not our button");
        assert!(!ticks(&mut w, &[(PAD_A, 1)]), "it jumps");
        assert!(
            !ticks(&mut w, &[(PAD_B, DUCK), (PAD_A, 0), (PAD_A, 0), (PAD_A, 0)]),
            "it has jumped with a button"
        );
        // What the button is for does something else.
        let mut w = SchemeWatch::new();
        assert!(ticks(&mut w, &[(PAD_A, DUCK); 3]));
    }

    #[test]
    fn prompt_state_tracks_watched_actions_and_roundtrips() {
        let mut s = PromptState::default();
        s.note_action(ID_ENTER);
        assert_eq!(s, PromptState::default());
        s.note_action(ID_CELLPHONE_CANCEL);
        s.note_action(ID_PICKUP);
        s.note_action(ID_PICKUP_CARRIABLE_FROM_PARENT);
        assert_eq!(
            s,
            PromptState {
                phone_open: true,
                pickup_weapon: true,
                pickup_body: true,
                phone_up: false,
                classic: false,
            }
        );
        assert_eq!(PromptState::decode(s.encode()), s);
        let up = PromptState { phone_up: true, ..s };
        assert_eq!(PromptState::decode(up.encode()), up);
        assert_eq!(PromptState::decode(PHONE_NO_PROMPT.encode()), PHONE_NO_PROMPT);
        for id in [ID_PICKUP_CARRIABLE, ID_PICKUP_CARRIABLE2] {
            let mut b = PromptState::default();
            b.note_action(id);
            assert!(b.pickup_body);
        }
    }

    #[test]
    fn menu_keys_drive_footer_tab_and_stick_buttons() {
        let b = KeyBindings::for_layout(Layout::Default);
        let press = |binds: &[Bind]| evaluate(&b, PlayContext::Menu, InputState::from_binds(binds)).pad_buttons;
        assert_eq!(press(&[Bind::R]), PAD_X);
        assert_eq!(press(&[Bind::F]), PAD_Y);
        assert_eq!(press(&[Bind::Q]), PAD_LB);
        assert_eq!(press(&[Bind::E]), PAD_RB);
        assert_eq!(press(&[Bind::C]), PAD_LS);
        assert_eq!(press(&[Bind::V]), PAD_RS);
        // The existing menu keys are unchanged.
        assert_eq!(press(&[Bind::Enter]), PAD_A);
        assert_eq!(press(&[Bind::Backspace]), PAD_B);
        assert_eq!(press(&[Bind::Esc]), PAD_MENU);
        assert_eq!(press(&[Bind::M]), PAD_VIEW);

        // The menu-only keys stay out of gameplay: on foot E and V are not RB / R3.
        let on_foot = evaluate(&b, foot(true), InputState::from_binds(&[Bind::E, Bind::V]));
        assert_eq!(on_foot.pad_buttons & (PAD_RB | PAD_RS), 0);

        let mut custom = b;
        custom.apply_settings(|k| match k {
            "bind_menu_x" => Some("X"),
            "bind_menu_y" => Some("Tab"),
            "bind_menu_tab_left" => Some("PageUp"),
            "bind_menu_rstick" => Some("None"),
            _ => None,
        });
        assert_eq!(custom.menu_x, Bind::X);
        assert_eq!(custom.menu_y, Bind::Tab);
        assert_eq!(custom.menu_rstick, Bind::None);
        let menu = |binds: &[Bind]| evaluate(&custom, PlayContext::Menu, InputState::from_binds(binds)).pad_buttons;
        assert_eq!(menu(&[Bind::X]), PAD_X);
        assert_eq!(menu(&[Bind::Tab]), PAD_Y);
        assert_eq!(menu(&[Bind::R, Bind::F, Bind::V]), 0);
        assert_eq!(custom.menu_tab_left, Bind::PageUp);
        assert_eq!(menu(&[Bind::PageUp]), PAD_LB);
    }

    #[test]
    fn menu_directional_keys_emit_pad_dpad_only_without_duplicate_actions() {
        let b = KeyBindings::for_layout(Layout::Default);
        for (bind, expected_pad) in [
            (Bind::Up, PAD_UP),
            (Bind::Down, PAD_DOWN),
            (Bind::Left, PAD_LEFT),
            (Bind::Right, PAD_RIGHT),
        ] {
            let plan = evaluate(&b, PlayContext::Menu, InputState::from_binds(&[bind]));
            assert_eq!(
                plan,
                TickPlan {
                    pad_buttons: expected_pad,
                    stick_y: Some(0.0),
                    ..Default::default()
                },
                "{bind:?}"
            );
        }
        // W A S D are the stick, which is what moves the map.
        for (bind, x, y) in [(Bind::W, 0.0, 1.0), (Bind::S, 0.0, -1.0), (Bind::A, -1.0, 0.0), (Bind::D, 1.0, 0.0)] {
            let plan = evaluate(&b, PlayContext::Menu, InputState::from_binds(&[bind]));
            assert_eq!(
                plan,
                TickPlan {
                    stick_x: x,
                    stick_y: Some(y),
                    ..Default::default()
                },
                "{bind:?}"
            );
        }
        // The wheel zooms it.
        let zoom = |bind| evaluate(&b, PlayContext::Menu, InputState::from_binds(&[bind]));
        assert!(zoom(Bind::WheelUp).right_trigger && zoom(Bind::WheelDown).left_trigger);
    }

    #[test]
    fn enter_and_backspace_act_only_on_the_phone() {
        let b = KeyBindings::for_layout(Layout::Default);
        let phone = PromptState {
            phone_open: true,
            ..Default::default()
        };
        let driver = PlayContext::Vehicle {
            is_driver: true,
            vehicle_kind: 0,
        };
        for ctx in [foot(false), foot(true), driver] {
            for key in [Bind::Enter, Bind::Backspace] {
                let raw = InputState::from_binds(&[key]);
                let plan = evaluate_with(&b, ctx, PromptState::default(), raw);
                assert_eq!(plan.pad_buttons & (PAD_A | PAD_B), 0, "{key:?} in {ctx:?} without the phone");
            }
            let enter = evaluate_with(&b, ctx, phone, InputState::from_binds(&[Bind::Enter]));
            assert!(enter.pad_buttons & PAD_A != 0, "Enter accepts on the phone in {ctx:?}");
            let back = evaluate_with(&b, ctx, phone, InputState::from_binds(&[Bind::Backspace]));
            assert!(back.pad_buttons & PAD_B != 0, "Backspace backs out on the phone in {ctx:?}");
        }
        // Space still jumps (A) on foot and is the handbrake (A) in a car.
        assert!(evaluate(&b, foot(false), InputState::from_binds(&[Bind::Space])).pad_buttons & PAD_A != 0);
        assert!(evaluate(&b, driver, InputState::from_binds(&[Bind::Space])).pad_buttons & PAD_A != 0);
    }

    #[test]
    fn test_input_tables_match() {
        for a in SemAction::all() {
            assert_eq!(crate::test_input::ACTION_NAMES[a as usize], alloc::format!("{a:?}"));
        }
        for (i, bit) in [
            PAD_MENU, PAD_VIEW, PAD_A, PAD_B, PAD_X, PAD_Y, PAD_UP, PAD_DOWN, PAD_LEFT, PAD_RIGHT, PAD_LB, PAD_RB, PAD_LS, PAD_RS,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(bit, 1 << i, "{}", crate::test_input::PAD_NAMES[i]);
        }
    }

    #[test]
    fn row_injection_preserves_edges() {
        let base = [0u32; 12];
        let pressed = with_injected_row(base, true, false);
        assert_eq!(f32::from_bits(pressed[1]), 1.0);
        assert_eq!(f32::from_bits(pressed[3]), 0.0);

        let released = with_injected_row(base, false, true);
        assert_eq!(f32::from_bits(released[1]), 0.0);
        assert_eq!(f32::from_bits(released[3]), 1.0);
    }
}
