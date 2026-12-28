//! The keyboard screen: a drawn keyboard and mouse. Pick a key (click it, press it, or move to it)
//! to see what it does, and change it. This module is the screen's state and layout; the movie
//! (`screen/Board.hx`) draws the boxes it lists. `menu_ui` runs it and saves the changes.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::fly::{Flight, SPEEDS, SWITCHES};
use crate::free_move::{self, FreeMove};
use crate::kbm::{Bind, KeyBindings, MouseConfig, PlayContext};
use crate::menu_ui::{
    clash, gta_v, gta_v_mouse, menu_key_name, next_step, overlap, shown, Action, Combo, Status, ACTIONS, CAR, DIALS, FLY, FOOT, MENUS,
    MENU_KEY, PHONE, PRESSABLE, P_CAR, P_FLY, P_FOOT, P_MENUS, P_PHONE,
};
use crate::others;
use crate::strokes::{Scene, Strokes, CORNERS, SIZES};

/// What clicking a box does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Key(Bind),
    Tab(usize),
    Change(usize),
    ToGtaV(usize),
    Remove(usize),
    AddHere,
    Choose(usize),
    Cancel,
    Undo,
    ResetAll,
    Dial(usize, bool),
    /// The slider, set to where the pointer is.
    Slide(usize),
    Invert,
    ScrollWheel,
    ResetMouse,
    /// One of [`SWITCHES`], the next mouse speed for flying, and all of these instead of a key.
    Fly(usize),
    FlySpeed,
    FlyOptions,
    /// One of [`free_move::SWITCHES`].
    Free(usize),
    Theme(usize),
    /// Change the key that opens the menu.
    MenuKey,
    MenuKeyReset,
    /// The keystrokes overlay: on or off, the next size, the next corner.
    Strokes,
    StrokesSize,
    StrokesCorner,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Normal,
    /// Choosing an action for the picked key.
    Choosing,
    /// Waiting for the new key of an action.
    Listening(usize),
    /// Waiting for the key that opens the menu.
    MenuKey,
}

pub const USED: u8 = 1;
pub const FOCUS: u8 = 2;
pub const PICKED: u8 = 4;
pub const CLASH: u8 = 8;
/// Another mod has a hotkey there.
pub const THEIRS: u8 = 16;

#[derive(Clone, Debug, PartialEq)]
pub struct Box {
    id: String,
    pub kind: &'static str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub state: u8,
    pub label: String,
    pub sub: String,
    pub act: Option<Act>,
}

const TABS: [(&str, u8); 6] = [
    ("On foot", FOOT),
    ("Driving", CAR),
    ("Flying", FLY),
    ("Phone and menus", PHONE | MENUS),
    ("Mouse", 0),
    ("Settings", 0),
];
const FLY_TAB: usize = 2;
const PHONE_TAB: usize = 3;
pub const MOUSE_TAB: usize = 4;
pub const SETTINGS_TAB: usize = 5;

pub struct Theme {
    pub name: &'static str,
    /// Panel, row, key, used key, text, dim text, picked, its ink, used key's ink, edges, slider
    /// track, warning, warning text (the order the movie takes them in).
    pub colours: [u32; 13],
}

pub const THEMES: [Theme; 6] = [
    Theme {
        name: "Black",
        colours: [
            0x0A0A0B, 0x151618, 0x242528, 0x595C62, 0xF2F2F3, 0xA3A6AC, 0xF2F2F3, 0x111113, 0xFFFFFF, 0x2B2D31, 0x303236, 0xFF4D5E,
            0xFF9DAB,
        ],
    },
    Theme {
        name: "Midnight",
        colours: [
            0x080C18, 0x101729, 0x1D2740, 0x3F5C9A, 0xEEF2FF, 0x9FADCB, 0x7FB2FF, 0x0A1428, 0xFFFFFF, 0x26314F, 0x2A3654, 0xFF4D5E,
            0xFF9DAB,
        ],
    },
    Theme {
        name: "Vice",
        colours: [
            0x160A1E, 0x24112F, 0x3A1D49, 0x8A2F77, 0xFFEFFA, 0xC7A3CC, 0xFF7AC6, 0x2B0718, 0xFFFFFF, 0x48245A, 0x4A2A5C, 0xFFC247,
            0xFFD27A,
        ],
    },
    Theme {
        name: "Ocean",
        colours: [
            0x04252A, 0x0D4046, 0x1C555B, 0xF7F1E3, 0xF7F1E3, 0xA9CBC8, 0xFF5D73, 0x2B0710, 0x10292C, 0x1C555B, 0x1C555B, 0xFFC247,
            0xFFD27A,
        ],
    },
    Theme {
        name: "Money",
        colours: [
            0x07130C, 0x0F2116, 0x1C3525, 0x2B7546, 0xEAF7EE, 0x9CBFA8, 0x8CF0AE, 0x06210F, 0xFFFFFF, 0x24432F, 0x2A4A36, 0xFF4D5E,
            0xFF9DAB,
        ],
    },
    Theme {
        name: "Light",
        colours: [
            0xF4F4F6, 0xE6E7EA, 0xD3D5DA, 0x4A4F59, 0x17181A, 0x4D525B, 0x1F5FD6, 0xFFFFFF, 0xFFFFFF, 0xC9CCD3, 0xBFC3CC, 0xD92638,
            0xA3142A,
        ],
    },
];

fn hex(colours: &[u32]) -> String {
    let v: Vec<String> = colours.iter().map(|c| format!("{c:06X}")).collect();
    v.join(",")
}

/// The theme's colours for the movie.
pub fn theme_spec(i: usize) -> String {
    hex(&THEMES[i.min(THEMES.len() - 1)].colours)
}

pub fn theme_named(name: &str) -> usize {
    THEMES.iter().position(|t| t.name.eq_ignore_ascii_case(name.trim())).unwrap_or(0)
}
const UNIT: f32 = 62.0;
const GAP: f32 = 5.0;
const LEFT: f32 = 180.0;
const TOP: f32 = 190.0;
const RIGHT: f32 = 1740.0;
/// The part under the keyboard.
const LOW: f32 = 604.0;

type KeyRow = &'static [(Bind, f32)];

/// The main block; `None` is a gap. Widths are in key widths.
const ROWS: [KeyRow; 6] = {
    use Bind::*;
    [
        &[
            (Esc, 1.0),
            (None, 1.0),
            (F1, 1.0),
            (F2, 1.0),
            (F3, 1.0),
            (F4, 1.0),
            (None, 0.5),
            (F5, 1.0),
            (F6, 1.0),
            (F7, 1.0),
            (F8, 1.0),
            (None, 0.5),
            (F9, 1.0),
            (F10, 1.0),
            (F11, 1.0),
            (F12, 1.0),
        ],
        &[
            (Grave, 1.0),
            (Digit1, 1.0),
            (Digit2, 1.0),
            (Digit3, 1.0),
            (Digit4, 1.0),
            (Digit5, 1.0),
            (Digit6, 1.0),
            (Digit7, 1.0),
            (Digit8, 1.0),
            (Digit9, 1.0),
            (Digit0, 1.0),
            (Minus, 1.0),
            (Equal, 1.0),
            (Backspace, 2.0),
        ],
        &[
            (Tab, 1.5),
            (Q, 1.0),
            (W, 1.0),
            (E, 1.0),
            (R, 1.0),
            (T, 1.0),
            (Y, 1.0),
            (U, 1.0),
            (I, 1.0),
            (O, 1.0),
            (P, 1.0),
            (LBracket, 1.0),
            (RBracket, 1.0),
            (Backslash, 1.5),
        ],
        &[
            (CapsLock, 1.75),
            (A, 1.0),
            (S, 1.0),
            (D, 1.0),
            (F, 1.0),
            (G, 1.0),
            (H, 1.0),
            (J, 1.0),
            (K, 1.0),
            (L, 1.0),
            (Semicolon, 1.0),
            (Quote, 1.0),
            (Enter, 2.25),
        ],
        &[
            (LShift, 2.25),
            (Z, 1.0),
            (X, 1.0),
            (C, 1.0),
            (V, 1.0),
            (B, 1.0),
            (N, 1.0),
            (M, 1.0),
            (Comma, 1.0),
            (Period, 1.0),
            (Slash, 1.0),
            (RShift, 2.75),
        ],
        &[
            (LCtrl, 1.75),
            (None, 1.0),
            (LAlt, 1.75),
            (Space, 6.0),
            (RAlt, 1.75),
            (None, 1.0),
            (RCtrl, 1.75),
        ],
    ]
};
const NAV: [[Bind; 3]; 6] = {
    use Bind::*;
    [
        [None; 3],
        [Insert, Home, PageUp],
        [Delete, End, PageDown],
        [None; 3],
        [None, Up, None],
        [Left, Down, Right],
    ]
};
const NUMPAD: [[Bind; 3]; 3] = {
    use Bind::*;
    [
        [Numpad7, Numpad8, Numpad9],
        [Numpad4, Numpad5, Numpad6],
        [Numpad1, Numpad2, Numpad3],
    ]
};

/// Every drawn key with its place.
fn keys() -> Vec<(Bind, f32, f32, f32, f32)> {
    let row_y = |r: usize| TOP + r as f32 * UNIT + if r > 0 { 10.0 } else { 0.0 };
    let k = UNIT - GAP;
    let mut out = Vec::new();
    for (r, row) in ROWS.iter().enumerate() {
        let mut x = LEFT;
        for &(b, w) in *row {
            if b != Bind::None {
                out.push((b, x, row_y(r), w * UNIT - GAP, k));
            }
            x += w * UNIT;
        }
    }
    let nav = LEFT + 15.0 * UNIT + 16.0;
    for (r, row) in NAV.iter().enumerate() {
        for (c, &b) in row.iter().enumerate() {
            if b != Bind::None {
                out.push((b, nav + c as f32 * UNIT, row_y(r), k, k));
            }
        }
    }
    let pad = nav + 3.0 * UNIT + 16.0;
    for (r, row) in NUMPAD.iter().enumerate() {
        for (c, &b) in row.iter().enumerate() {
            out.push((b, pad + c as f32 * UNIT, row_y(r + 2), k, k));
        }
    }
    out.push((Bind::Numpad0, pad, row_y(5), 3.0 * UNIT - GAP, k));
    // The mouse: buttons either side of the wheel, thumb buttons on its left edge.
    let m = MOUSE_X;
    out.push((Bind::Lmb, m + 10.0, TOP + 12.0, 62.0, 180.0));
    out.push((Bind::WheelUp, m + 76.0, TOP + 12.0, 52.0, 57.0));
    out.push((Bind::Mmb, m + 76.0, TOP + 73.0, 52.0, 58.0));
    out.push((Bind::WheelDown, m + 76.0, TOP + 135.0, 52.0, 57.0));
    out.push((Bind::Rmb, m + 132.0, TOP + 12.0, 62.0, 180.0));
    out.push((Bind::XButton2, m + 10.0, TOP + 212.0, 90.0, 56.0));
    out.push((Bind::XButton1, m + 10.0, TOP + 274.0, 90.0, 56.0));
    out
}
const PRESS: &str = "Press the new key, or click it above. Esc cancels.";
/// The sliders on the Mouse tab.
const SLIDER: f32 = 1120.0;
const SLIDER_W: f32 = 400.0;
/// The bar's round ends, which the middle of the knob doesn't enter.
const KNOB: f32 = 7.0;
const MOUSE_X: f32 = RIGHT - 204.0;

/// The label on a drawn key.
fn cap(b: Bind) -> &'static str {
    match b {
        Bind::LShift | Bind::RShift => "Shift",
        Bind::LCtrl | Bind::RCtrl => "Ctrl",
        Bind::LAlt | Bind::RAlt => "Alt",
        Bind::CapsLock => "Caps",
        Bind::PageUp => "PgUp",
        Bind::PageDown => "PgDn",
        Bind::Up => "\u{2191}",
        Bind::Down => "\u{2193}",
        Bind::Left => "\u{2190}",
        Bind::Right => "\u{2192}",
        Bind::Lmb => "Left",
        Bind::Rmb => "Right",
        Bind::Mmb => "Click",
        Bind::WheelUp => "Up",
        Bind::WheelDown => "Down",
        Bind::XButton1 => "Side 1",
        Bind::XButton2 => "Side 2",
        Bind::Numpad0 => "0",
        Bind::Numpad1 => "1",
        Bind::Numpad2 => "2",
        Bind::Numpad3 => "3",
        Bind::Numpad4 => "4",
        Bind::Numpad5 => "5",
        Bind::Numpad6 => "6",
        Bind::Numpad7 => "7",
        Bind::Numpad8 => "8",
        Bind::Numpad9 => "9",
        b => b.display_label(),
    }
}

/// A key as Windows calls it, held with what [`others::bits`] says: `Ctrl + V`.
pub fn keys_name(vk: u8, mods: u8) -> String {
    match PRESSABLE.iter().find(|b| others::is_one_of(vk, b.vks())) {
        Some(&b) => held_with(mods).with(key_name(b)),
        None => held_with(mods).with(&format!("{vk:#x}")),
    }
}

/// The Ctrl, Shift and Alt that [`others::bits`] wrote, without a key.
fn held_with(mods: u8) -> Combo {
    let [ctrl, shift, alt] = others::held_with(mods);
    Combo {
        ctrl,
        shift,
        alt,
        key: Bind::None,
    }
}

/// The full name of a key, for the panel.
pub fn key_name(b: Bind) -> &'static str {
    match b {
        Bind::LShift | Bind::RShift => "Shift",
        Bind::LCtrl | Bind::RCtrl => "Ctrl",
        Bind::LAlt => "Left Alt",
        Bind::RAlt => "Right Alt",
        Bind::CapsLock => "Caps Lock",
        Bind::Up => "Up arrow",
        Bind::Down => "Down arrow",
        Bind::Left => "Left arrow",
        Bind::Right => "Right arrow",
        Bind::XButton1 => "Side button 1",
        Bind::XButton2 => "Side button 2",
        Bind::Numpad0 => "Numpad 0",
        Bind::Numpad1 => "Numpad 1",
        Bind::Numpad2 => "Numpad 2",
        Bind::Numpad3 => "Numpad 3",
        Bind::Numpad4 => "Numpad 4",
        Bind::Numpad5 => "Numpad 5",
        Bind::Numpad6 => "Numpad 6",
        Bind::Numpad7 => "Numpad 7",
        Bind::Numpad8 => "Numpad 8",
        Bind::Numpad9 => "Numpad 9",
        b => shown(b),
    }
}

/// The key an action gets when this drawn key is chosen: either Shift, either Ctrl.
fn bind_for(b: Bind) -> Bind {
    match b {
        Bind::LShift | Bind::RShift => Bind::Shift,
        Bind::LCtrl | Bind::RCtrl => Bind::Ctrl,
        b => b,
    }
}

/// A name short enough for a keycap.
fn short(a: &Action) -> &'static str {
    match a.key {
        "bind_move_forward" => "Forward",
        "bind_move_back" => "Back",
        "bind_move_left" | "bind_veh_steer_left" | "bind_phone_left" => "Left",
        "bind_move_right" | "bind_veh_steer_right" | "bind_phone_right" => "Right",
        "bind_phone_up" => "Up",
        "bind_phone_down" => "Down",
        "bind_cover" => "Cover",
        "bind_enter_vehicle" => "Get in",
        "bind_interact" => "Use",
        "bind_shoot" | "bind_veh_shoot" => "Shoot",
        "bind_aim" => "Aim",
        "bind_veh_aim" => "Gun",
        "bind_melee_attack" => "Melee",
        "bind_veh_melee" => "Kick",
        "bind_melee_block" => "Block",
        "bind_weapon_wheel" => "Weapons",
        "bind_switch_shoulder" => "Shoulder",
        "bind_sniper_zoom_in" => "Next",
        "bind_sniper_zoom_out" => "Last",
        "bind_special" => "Focus",
        "bind_dive" => "Dive",
        "bind_detonate" => "Explode",
        "bind_partner_menu" => "Partner",
        "bind_objective" => "Mission",
        "bind_veh_duck" => "Duck",
        "bind_fly_up" => "Power +",
        "bind_fly_down" => "Power -",
        "bind_fly_left" => "Turn L",
        "bind_fly_right" => "Turn R",
        "bind_fly_gear" => "Gear",
        "bind_fly_mouse" => "Mouse fly",
        "bind_look_behind" | "bind_veh_look_behind" => "Behind",
        "bind_veh_accel" => "Gas",
        "bind_veh_brake" => "Brake",
        "bind_veh_weapon_cycle" => "Weapon",
        "bind_veh_headlights" => "Lights",
        "bind_veh_radio_next" | "bind_veh_radio_prev" => "Radio",
        "bind_veh_cinematic" => "Cine",
        "bind_veh_indicator_left" => "Signal L",
        "bind_veh_indicator_right" => "Signal R",
        "bind_veh_lean_forward" => "Stoppie",
        "bind_veh_lean_back" => "Wheelie",
        "bind_fly_nose_down" => "Nose dn",
        "bind_fly_nose_up" => "Nose up",
        "bind_fly_roll_left" => "Roll L",
        "bind_fly_roll_right" => "Roll R",
        "bind_camera_switch" => "Camera",
        "bind_pause" => "Pause",
        "bind_character_wheel" => "Switch",
        "bind_phone_open" => "Phone",
        "bind_phone_accept" | "bind_menu_select" => "Pick",
        "bind_phone_back" | "bind_menu_back" => "Back",
        "bind_menu_x" => "X",
        "bind_menu_y" => "Y",
        "bind_menu_tab_left" => "Last tab",
        "bind_menu_tab_right" => "Next tab",
        "bind_menu_lstick" => "L stick",
        "bind_menu_rstick" => "R stick",
        _ => a.name,
    }
}

/// [`short`], for someone who sits in a vehicle already.
fn short_inside(a: &Action) -> &'static str {
    match a.key {
        "bind_enter_vehicle" => "Get out",
        _ => short(a),
    }
}

/// What key `b` does right now, in a word: for the keystrokes overlay.
pub fn key_label(k: &KeyBindings, b: Bind, scene: Scene) -> Option<&'static str> {
    let here = |place: u8| ACTIONS.iter().filter(move |a| a.places & place != 0 && overlap((a.get)(k), b));
    let extra = |place: &str| extras(k, b).iter().find(|e| e.place == place).map(|e| e.short);
    if scene.phone {
        // Walking and driving go on with the phone up.
        if let Some(s) = here(PHONE).next().map(short).or_else(|| extra("Phone")) {
            return Some(s);
        }
    }
    match scene.ctx {
        PlayContext::Menu => here(MENUS).next().map(short).or_else(|| extra("Menus")),
        PlayContext::OnFoot { armed, scoped } => {
            // The other shoulder only works while aiming; the same key can do something else until then.
            let idle = |a: &&Action| a.key == "bind_switch_shoulder" && !scene.aiming;
            let a = here(FOOT).find(|a| !idle(a)).or_else(|| here(FOOT).next())?;
            Some(match a.key {
                "bind_shoot" | "bind_reload" | "bind_melee_attack" if !armed => "Punch",
                "bind_aim" if !armed => "Lock on",
                "bind_enter_vehicle" if armed && scene.aiming => "Swap gun",
                "bind_sniper_zoom_in" => {
                    if scoped {
                        "Zoom in"
                    } else {
                        "Next gun"
                    }
                }
                "bind_sniper_zoom_out" => {
                    if scoped {
                        "Zoom out"
                    } else {
                        "Last gun"
                    }
                }
                _ => short(a),
            })
        }
        ctx if ctx.flies() => here(FLY).next().map(|a| match a.key {
            "bind_fly_up" if ctx.hovers() => "Up",
            "bind_fly_down" if ctx.hovers() => "Down",
            "bind_fly_up" => "Faster",
            "bind_fly_down" => "Slower",
            _ => short_inside(a),
        }),
        PlayContext::Vehicle { is_driver, .. } => {
            let does =
                |a: &&Action| (is_driver || !DRIVER_ONLY.contains(&a.key)) && (scene.ctx.rides() || !TWO_WHEELS_ONLY.contains(&a.key));
            // What only vehicles have goes first: Shift is also Sprint there, on a bicycle.
            here(CAR)
                .filter(does)
                .find(|a| a.group == P_CAR)
                .or_else(|| here(CAR).find(does))
                .map(short_inside)
        }
    }
}

/// These do nothing for a passenger.
const DRIVER_ONLY: &[&str] = &[
    "bind_veh_accel",
    "bind_veh_brake",
    "bind_veh_steer_left",
    "bind_veh_steer_right",
    "bind_veh_handbrake",
    "bind_veh_horn",
    "bind_veh_headlights",
    "bind_veh_lean_forward",
    "bind_veh_lean_back",
];

/// These do nothing in a car: the wheelie and the stoppie, and pedalling.
const TWO_WHEELS_ONLY: &[&str] = &["bind_veh_lean_forward", "bind_veh_lean_back", "bind_sprint"];

/// What a key also does on the phone and in menus because of an action it has elsewhere.
struct Extra {
    place: &'static str,
    /// On the key, and in full.
    short: &'static str,
    name: &'static str,
    /// The action it follows: moving that moves this too. Empty for the wheel itself.
    with: &'static str,
}

/// The [`Extra`]s of key `b`, as `kbm` plays them.
fn extras(k: &KeyBindings, b: Bind) -> Vec<Extra> {
    let table = [
        (k.move_forward, "Menus", "Map up", "Move the map up", "Move forward"),
        (k.move_back, "Menus", "Map dn", "Move the map down", "Move back"),
        (k.move_left, "Menus", "Map L", "Move the map left", "Move left"),
        (k.move_right, "Menus", "Map R", "Move the map right", "Move right"),
        (Bind::WheelUp, "Menus", "Zoom", "Zoom the map in", ""),
        (Bind::WheelDown, "Menus", "Zoom", "Zoom the map out", ""),
        (k.jump, "Menus", "Pick", "Pick", "Jump"),
        (k.sniper_zoom_in, "Phone", "Up", "Phone up", "Next gun, zoom in"),
        (k.sniper_zoom_out, "Phone", "Down", "Phone down", "Last gun, zoom out"),
        (k.shoot, "Phone", "Pick", "Phone pick", "Shoot, punch"),
        (k.aim, "Phone", "Back", "Phone back", "Aim"),
        (k.pause, "Phone", "Back", "Phone back", "Pause menu"),
    ];
    let mut out: Vec<Extra> = Vec::new();
    for (key, place, short, name, with) in table {
        // Not what the key has as an action of its own there.
        let own = ACTIONS.iter().any(|a| {
            let there = if place == "Phone" { PHONE } else { MENUS };
            a.name == name && a.places & there != 0 && overlap((a.get)(k), b)
        });
        if overlap(key, b) && !own && !out.iter().any(|e| (e.place, e.name) == (place, name)) {
            out.push(Extra { place, short, name, with });
        }
    }
    out
}

/// The settings the screen shows and changes.
pub struct Keys<'a> {
    pub binds: &'a mut KeyBindings,
    pub mouse: &'a mut MouseConfig,
    pub flight: &'a mut Flight,
    pub moves: &'a mut FreeMove,
    pub status: Status,
    pub save_failed: bool,
    pub theme: &'a mut usize,
    pub strokes: &'a mut Strokes,
    /// The keys that open the menu; no key when it is something else (then `menu_text` names it).
    pub menu_key: &'a mut Combo,
    pub menu_text: &'a str,
}

/// Which mods use a key and how, as far as it fits in three lines. `ours`: it does something of ours too.
fn who_uses(theirs: &[others::Theirs], key: &str, ours: bool) -> String {
    const FITS: usize = 88;
    let mut out = String::new();
    for (n, t) in theirs.iter().enumerate() {
        let who = &t.who;
        let what = match (t.mods, ours, t.first) {
            (0, true, true) => format!("{who} uses this key too, and it goes first."),
            (0, true, false) => format!("{who} uses this key too. Both work at once."),
            (0, false, _) => format!("{who} uses this key."),
            (mods, ..) if n > 0 && theirs[n - 1].who == *who => format!("It uses {} too.", held_with(mods).with(key)),
            (mods, ..) => format!("{who} uses {}.", held_with(mods).with(key)),
        };
        if n > 0 && out.len() + what.len() > FITS {
            out += &format!(" And {} more.", theirs.len() - n);
            break;
        }
        if n > 0 {
            out.push(' ');
        }
        out += &what;
    }
    out
}

impl Keys<'_> {
    fn opens_with(&self) -> String {
        if self.menu_key.key == Bind::None {
            self.menu_text.into()
        } else {
            self.menu_key.with(key_name(self.menu_key.key))
        }
    }

    /// What else the menu's keys do: open something of another mod's, or what Ctrl, Shift or Alt does in the game.
    fn mods_also_do(&self) -> Option<String> {
        let key = &self.menu_key;
        if let Some(who) = others::owner(key.key.vks(), others::bits(key.ctrl, key.shift, key.alt)) {
            return Some(format!("Heads up: {who} uses {} too.", self.opens_with()));
        }
        self.menu_key.mods().find_map(|(name, b)| {
            let a = ACTIONS.iter().find(|a| overlap((a.get)(self.binds), b))?;
            Some(format!("Heads up: {name} is also {} in the game.", a.name))
        })
    }
}

/// What a click asks of the menu around the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    Nothing,
    /// Keys or mouse settings changed: save them.
    Changed,
    Close,
}

pub struct Board {
    tab: usize,
    pub picked: Option<Bind>,
    pub focus: Act,
    pub mode: Mode,
    pub x: f32,
    pub y: f32,
    undo: Vec<KeyBindings>,
    sure: bool,
    /// The slider being dragged.
    sliding: Option<usize>,
    /// The Ctrl, Shift and Alt held while the menu's keys are picked.
    pub mods: Combo,
    /// Why the last key can't open the menu.
    refused: String,
    /// Shown in the menu's own window, where Esc only goes back.
    pub in_window: bool,
}

impl Box {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn sub(&self) -> &str {
        &self.sub
    }
    #[cfg(test)]
    pub fn is(&self, a: Act) -> bool {
        self.act == Some(a)
    }
}

impl Board {
    pub fn new() -> Self {
        Self {
            tab: 0,
            picked: None,
            focus: Act::Key(Bind::W),
            mode: Mode::Normal,
            x: 960.0,
            y: 420.0,
            undo: Vec::new(),
            sure: false,
            sliding: None,
            mods: Combo::plain(Bind::None),
            refused: String::new(),
            in_window: false,
        }
    }

    /// Back to a calm start when the screen opens; the tab, key and undo steps stay.
    pub fn reopen(&mut self) {
        self.mode = Mode::Normal;
        self.sure = false;
        self.sliding = None;
        self.refused.clear();
    }

    /// The whole screen, in drawing order.
    pub fn boxes(&self, k: &Keys<'_>) -> Vec<Box> {
        let mut out: Vec<Box> = Vec::new();
        let mut add = |id: String, kind: &'static str, at: [f32; 4], state: u8, label: &str, sub: &str, act: Option<Act>| {
            let focus = if act == Some(self.focus) { FOCUS } else { 0 };
            let [x, y, w, h] = at;
            out.push(Box {
                id,
                kind,
                x,
                y,
                w,
                h,
                state: state | focus,
                label: label.to_string(),
                sub: sub.to_string(),
                act,
            });
        };
        add("bg".into(), "panel", [140.0, 70.0, 1640.0, 940.0], 0, "", "", None);
        if self.in_window {
            add("title".into(), "logo", [LEFT, 97.0, 194.0, 58.0], 0, "VI Keys", "", None);
        } else {
            add("title".into(), "title", [LEFT, 98.0, 380.0, 60.0], 0, "VI Keys", "", None);
        }
        let mut x = 580.0;
        for (i, (name, _)) in TABS.iter().enumerate() {
            let w = if i == PHONE_TAB { 220.0 } else { 150.0 };
            add(
                format!("tab{i}"),
                "button",
                [x, 102.0, w, 50.0],
                if i == self.tab { USED } else { 0 },
                name,
                "",
                Some(Act::Tab(i)),
            );
            x += w + 10.0;
        }
        add(
            "close".into(),
            "button",
            [RIGHT - 130.0, 102.0, 130.0, 50.0],
            0,
            "Close",
            "",
            Some(Act::Close),
        );
        let trouble = match (k.status, k.save_failed) {
            (Status::Failed, _) => "Keys not working: this game version isn't supported.",
            (_, true) => "Couldn't save. Your changes work until you quit.",
            _ => "",
        };
        if !trouble.is_empty() {
            add("trouble".into(), "note", [LEFT, 156.0, 1100.0, 30.0], 0, trouble, "", None);
        }
        if self.tab == MOUSE_TAB {
            for (i, d) in DIALS.iter().enumerate() {
                let y = 200.0 + i as f32 * 90.0;
                let v = (d.get)(k.mouse);
                add(format!("dr{i}"), "row", [LEFT, y, RIGHT - LEFT, 80.0], 0, "", "", None);
                add(format!("dn{i}"), "title", [LEFT + 24.0, y + 8.0, 400.0, 36.0], 0, d.name, "", None);
                add(format!("dh{i}"), "text", [LEFT + 24.0, y + 44.0, 620.0, 30.0], 0, d.help, "", None);
                add(
                    format!("dd{i}"),
                    "button",
                    [1040.0, y + 15.0, 60.0, 50.0],
                    0,
                    "-",
                    "",
                    Some(Act::Dial(i, false)),
                );
                let last = d.steps[d.steps.len() - 1];
                add(
                    format!("dg{i}"),
                    "gauge",
                    [SLIDER, y + 20.0, SLIDER_W, 40.0],
                    0,
                    "",
                    &format!("{:.4}", (v / last).clamp(0.0, 1.0)),
                    Some(Act::Slide(i)),
                );
                add(
                    format!("du{i}"),
                    "button",
                    [1540.0, y + 15.0, 60.0, 50.0],
                    0,
                    "+",
                    "",
                    Some(Act::Dial(i, true)),
                );
                add(
                    format!("dv{i}"),
                    "title",
                    [1624.0, y + 18.0, 100.0, 44.0],
                    0,
                    &format!("{v:.2}"),
                    "",
                    None,
                );
            }
            let y = 200.0 + DIALS.len() as f32 * 90.0 + 14.0;
            let on = |b: bool| if b { "On" } else { "Off" };
            let st = |b: bool| if b { USED } else { 0 };
            add(
                "inv".into(),
                "choice",
                [LEFT, y, 380.0, 56.0],
                st(k.mouse.invert_y),
                "Invert up and down",
                on(k.mouse.invert_y),
                Some(Act::Invert),
            );
            add(
                "scr".into(),
                "choice",
                [LEFT + 396.0, y, 420.0, 56.0],
                st(k.mouse.wheel_popup),
                "Scroll opens weapon wheel",
                on(k.mouse.wheel_popup),
                Some(Act::ScrollWheel),
            );
            add(
                "mre".into(),
                "button",
                [RIGHT - 220.0, y, 220.0, 56.0],
                0,
                "Reset mouse",
                "",
                Some(Act::ResetMouse),
            );
            return out;
        }

        if self.tab == SETTINGS_TAB {
            add("th".into(), "title", [LEFT, 192.0, 400.0, 44.0], 0, "Theme", "", None);
            for (i, t) in THEMES.iter().enumerate() {
                let c = &t.colours;
                let swatch = hex(&[c[0], c[2], c[3], c[6], c[4], c[9]]);
                let st = if i == *k.theme { USED } else { 0 };
                add(
                    format!("t{i}"),
                    "theme",
                    [LEFT + i as f32 * 264.0, 244.0, 240.0, 150.0],
                    st,
                    t.name,
                    &swatch,
                    Some(Act::Theme(i)),
                );
            }
            // Three rows below that: a title, a line about it, and what can be changed.
            let [menu, strokes, moves] = [412.0, 602.0, 792.0];
            for (id, y, title) in [
                ("m", menu, "Keys that open this menu"),
                ("s", strokes, "Keystrokes"),
                ("f", moves, "Sprint and jump"),
            ] {
                add(format!("{id}r"), "row", [LEFT, y, RIGHT - LEFT, 176.0], 0, "", "", None);
                add(format!("{id}t"), "title", [LEFT + 24.0, y + 14.0, 700.0, 44.0], 0, title, "", None);
            }
            let help = |y: f32| [LEFT + 24.0, y + 58.0, 1200.0, 34.0];
            let control = |x: f32, y: f32, w: f32| [LEFT + x, y + 102.0, w, 56.0];
            let listening = self.mode == Mode::MenuKey;
            let also = k.mods_also_do();
            let (kind, about) = if !self.refused.is_empty() {
                ("note", self.refused.as_str())
            } else if listening {
                ("text", "Press a key, or hold Ctrl, Shift or Alt and press one. Esc cancels.")
            } else if k.status != Status::Working {
                ("text", "New keys work after you restart the game.")
            } else if let Some(t) = &also {
                ("text", t.as_str())
            } else {
                ("text", "One key like Insert, or a combination like Ctrl + K.")
            };
            add("mh".into(), kind, help(menu), 0, about, "", None);
            add(
                "mk".into(),
                "button",
                control(24.0, menu, 440.0),
                if listening { PICKED } else { USED },
                &if listening { self.mods.with("...") } else { k.opens_with() },
                "",
                None,
            );
            if listening {
                add(
                    "no".into(),
                    "button",
                    control(484.0, menu, 160.0),
                    0,
                    "Cancel",
                    "",
                    Some(Act::Cancel),
                );
            } else {
                add(
                    "mc".into(),
                    "button",
                    control(484.0, menu, 160.0),
                    0,
                    "Change",
                    "",
                    Some(Act::MenuKey),
                );
                if *k.menu_key != MENU_KEY {
                    add(
                        "mi".into(),
                        "button",
                        control(660.0, menu, 220.0),
                        0,
                        &format!("Back to {}", MENU_KEY.with(key_name(MENU_KEY.key))),
                        "",
                        Some(Act::MenuKeyReset),
                    );
                }
            }
            let s = &k.strokes;
            let about = "Shows the keys you press and what they do in a corner of the game. Good for videos.";
            add("sh".into(), "text", help(strokes), 0, about, "", None);
            let (state, on) = if s.on { (USED, "On") } else { (0, "Off") };
            for (id, kind, x, w, state, label, sub, act) in [
                ("so", "choice", 24.0, 300.0, state, "Show keystrokes".to_string(), on, Act::Strokes),
                (
                    "sz",
                    "button",
                    344.0,
                    220.0,
                    0,
                    format!("Size: {}", s.size_name()),
                    "",
                    Act::StrokesSize,
                ),
                (
                    "sc",
                    "button",
                    584.0,
                    300.0,
                    0,
                    format!("Corner: {}", s.corner_name()),
                    "",
                    Act::StrokesCorner,
                ),
            ] {
                add(id.into(), kind, control(x, strokes, w), state, &label, sub, Some(act));
            }
            let about = if k.moves.on && !free_move::is_ready() {
                "Restart the game to turn this on."
            } else {
                "The game makes you walk in safehouses, hotels and some other spots. This lets you run and jump there."
            };
            add("fh".into(), "text", help(moves), 0, about, "", None);
            for (i, (s, x, w)) in free_move::SWITCHES
                .iter()
                .zip([24.0, 464.0])
                .zip([420.0, 360.0])
                .map(|((s, x), w)| (s, x, w))
                .enumerate()
            {
                let (state, on) = if s.is_on(*k.moves) { (USED, "On") } else { (0, "Off") };
                add(
                    format!("f{i}"),
                    "choice",
                    control(x, moves, w),
                    state,
                    s.name,
                    on,
                    Some(Act::Free(i)),
                );
            }
            add(
                "fm".into(),
                "text",
                [LEFT + 844.0, moves + 113.0, 690.0, 34.0],
                0,
                if k.moves.missions {
                    "Turn it off again if a mission gets stuck."
                } else {
                    "Off: a mission can still slow you down."
                },
                "",
                None,
            );
            return out;
        }

        // The keyboard and mouse.
        let places = TABS[self.tab].1;
        add("body".into(), "mouse", [MOUSE_X, TOP, 204.0, 382.0], 0, "", "", None);
        let listening = match self.mode {
            Mode::Listening(i) => Some((ACTIONS[i].get)(k.binds)),
            _ => None,
        };
        for (b, x, y, w, h) in keys() {
            let here: Vec<usize> = (0..ACTIONS.len())
                .filter(|&i| ACTIONS[i].places & places != 0 && overlap((ACTIONS[i].get)(k.binds), b))
                .collect();
            let opens = overlap(k.menu_key.key, b);
            let extra = if places & (PHONE | MENUS) == places {
                extras(k.binds, b)
            } else {
                Vec::new()
            };
            let name = if places & FOOT == 0 { short_inside } else { short };
            let mut names: Vec<&str> = Vec::new();
            for n in here.iter().map(|&i| name(&ACTIONS[i])).chain(extra.iter().map(|e| e.short)) {
                // Two actions can come down to one, as looking behind on foot and in vehicles.
                if !names.contains(&n) {
                    names.push(n);
                }
            }
            let first = names.first().copied();
            let sub = match (first, names.len()) {
                (None, _) if opens => "Menu".to_string(),
                (None, _) => String::new(),
                (Some(s), 1) => s.to_string(),
                (Some(s), n) => format!("{s} +{}", n - 1),
            };
            let mut state = if first.is_none() && !opens { 0 } else { USED };
            if (opens && !here.is_empty()) || here.iter().any(|&i| here.iter().any(|&j| clash(k.binds, i, j))) {
                state |= CLASH;
            }
            if !others::on_key(b.vks()).is_empty() {
                state |= THEIRS;
            }
            if listening.map_or(self.picked.is_some_and(|p| overlap(bind_for(p), b)), |l| overlap(l, b)) {
                state |= PICKED;
            }
            add(format!("k{}", b as u8), "key", [x, y, w, h], state, cap(b), &sub, Some(Act::Key(b)));
        }

        // What the picked key does.
        add("low".into(), "row", [LEFT, LOW, RIGHT - LEFT, 376.0], 0, "", "", None);
        let left = LEFT + 24.0;
        let col = 580.0;
        let head = match self.mode {
            Mode::Listening(i) => ACTIONS[i].name,
            _ => self.picked.map_or("Click a key", key_name),
        };
        add("head".into(), "title", [left, LOW + 14.0, 350.0, 72.0], 0, head, "", None);
        match (self.mode, self.picked) {
            (Mode::Listening(i), _) => {
                // Esc is what the pause menu is on, so there it is a key like the others.
                let how = if ACTIONS[i].key == "bind_pause" {
                    "Press the new key, or click it above."
                } else {
                    PRESS
                };
                add("m1".into(), "text", [left, LOW + 92.0, 340.0, 90.0], 0, how, "", None);
                let now = match (ACTIONS[i].get)(k.binds) {
                    Bind::None => "It has no key right now".to_string(),
                    b => format!("Right now it's on {}", shown(b)),
                };
                add("m2".into(), "title", [col, LOW + 20.0, 1100.0, 50.0], 0, &now, "", None);
                add(
                    "no".into(),
                    "button",
                    [left, LOW + 192.0, 200.0, 50.0],
                    0,
                    "Cancel",
                    "",
                    Some(Act::Cancel),
                );
            }
            (Mode::Choosing, _) => {
                add(
                    "m1".into(),
                    "text",
                    [left, LOW + 92.0, 340.0, 90.0],
                    0,
                    "Pick what this key should do.",
                    "",
                    None,
                );
                add(
                    "no".into(),
                    "button",
                    [left, LOW + 192.0, 200.0, 50.0],
                    0,
                    "Cancel",
                    "",
                    Some(Act::Cancel),
                );
                for (n, i) in self.choices().enumerate() {
                    let at = [col + (n % 4) as f32 * 285.0, LOW + 20.0 + (n / 4) as f32 * 51.0, 275.0, 45.0];
                    let b = (ACTIONS[i].get)(k.binds);
                    let on = if self.picked.is_some_and(|p| overlap(b, bind_for(p))) {
                        USED
                    } else {
                        0
                    };
                    add(format!("c{i}"), "choice", at, on, ACTIONS[i].name, shown(b), Some(Act::Choose(i)));
                }
            }
            // Only on the Settings tab, drawn above.
            (Mode::MenuKey, _) => {}
            (Mode::Normal, None) if self.tab == FLY_TAB => {
                let how = "Or press one. What's on the right makes flying easier.";
                add("m1".into(), "text", [left, LOW + 92.0, 340.0, 90.0], 0, how, "", None);
                for (i, s) in SWITCHES.iter().enumerate() {
                    let on = s.is_on(*k.flight);
                    // The mouse's own two share a line with its speed.
                    let (x, w, line) = match s.key {
                        "fly_mouse_invert" => (col + 376.0, 260.0, 3),
                        "fly_swap_nose" => (col, 360.0, 4),
                        _ => (col, 360.0, i),
                    };
                    let y = LOW + 20.0 + line as f32 * 58.0;
                    let help = match (s.key, on, k.binds.fly_mouse) {
                        ("fly_mouse", true, Bind::None) => "The mouse is the stick.".into(),
                        ("fly_mouse", true, b) => format!("The mouse is the stick. Hold {} to look around.", key_name(b)),
                        ("fly_mouse", false, Bind::None) => "The mouse looks around.".into(),
                        ("fly_mouse", false, b) => format!("The mouse looks around. Hold {} to fly with it.", key_name(b)),
                        ("fly_mouse_invert", true, _) => "Push the mouse forward to climb.".into(),
                        ("fly_mouse_invert", false, _) => "Pull the mouse back to climb.".into(),
                        _ => String::from(s.help),
                    };
                    add(
                        format!("fs{i}"),
                        "choice",
                        [x, y, w, 48.0],
                        if on { USED } else { 0 },
                        s.name,
                        if on { "On" } else { "Off" },
                        Some(Act::Fly(i)),
                    );
                    let x = x + w + 20.0;
                    add(format!("fh{i}"), "text", [x, y + 9.0, RIGHT - 24.0 - x, 32.0], 0, &help, "", None);
                }
                add(
                    "fv".into(),
                    "button",
                    [col, LOW + 20.0 + 3.0 * 58.0, 360.0, 48.0],
                    0,
                    &format!("Mouse speed: {}", k.flight.speed_name()),
                    "",
                    Some(Act::FlySpeed),
                );
                let b = &*k.binds;
                let mut tip = String::new();
                if b.fly_up != Bind::None && b.fly_nose_up != Bind::None {
                    let (up, nose) = (key_name(b.fly_up), key_name(b.fly_nose_up));
                    tip += &format!("Plane: hold {up}, then {nose} to take off. ");
                }
                if b.fly_up != Bind::None && b.fly_nose_down != Bind::None {
                    let (up, nose) = (key_name(b.fly_up), key_name(b.fly_nose_down));
                    tip += &format!("Helicopter: {up} goes up, {nose} goes forward.");
                }
                add(
                    "tip".into(),
                    "text",
                    [col, LOW + 316.0, RIGHT - 24.0 - col, 32.0],
                    0,
                    tip.trim_end(),
                    "",
                    None,
                );
            }
            (Mode::Normal, None) => {
                add(
                    "m1".into(),
                    "text",
                    [left, LOW + 92.0, 340.0, 90.0],
                    0,
                    "Or press one, to see everything it does.",
                    "",
                    None,
                );
                let samples = [
                    (USED, "Does something here"),
                    (0, "Does nothing here"),
                    (USED | CLASH, "Does two things at once: change one"),
                    (THEIRS, "Another mod uses it: click it to see which"),
                ];
                let marked = PRESSABLE.iter().any(|b| !others::on_key(b.vks()).is_empty());
                let shown = if marked { 4 } else { 3 };
                for (n, (state, what)) in samples.into_iter().take(shown).enumerate() {
                    let y = LOW + 24.0 + n as f32 * 70.0;
                    add(format!("s{n}"), "key", [col, y, 57.0, 57.0], state, "", "", None);
                    add(format!("t{n}"), "text", [col + 76.0, y + 13.0, 600.0, 32.0], 0, what, "", None);
                }
                add(
                    "tip".into(),
                    "text",
                    [col, LOW + 316.0, 1000.0, 32.0],
                    0,
                    &format!(
                        "Arrow keys and Enter work too. {} or {} closes the menu.",
                        k.opens_with(),
                        if self.in_window { "Close" } else { "Esc" }
                    ),
                    "",
                    None,
                );
            }
            (Mode::Normal, Some(p)) => {
                let all: Vec<usize> = (0..ACTIONS.len())
                    .filter(|&i| overlap((ACTIONS[i].get)(k.binds), bind_for(p)))
                    .collect();
                let opens = overlap(k.menu_key.key, bind_for(p));
                let clashing = (opens && !all.is_empty()) || all.iter().any(|&i| all.iter().any(|&j| clash(k.binds, i, j)));
                // What comes along with those, on its own tab and while there is room.
                let on_tab = places & (PHONE | MENUS) == places;
                let mut extra = if on_tab { extras(k.binds, p) } else { Vec::new() };
                extra.truncate(6usize.saturating_sub(all.len() + usize::from(opens)));
                let theirs = others::on_key(bind_for(p).vks());
                let ours = opens || all.len() + extra.len() != 0;
                let (kind, text) = match theirs.first() {
                    Some(t) if clashing => (
                        "note",
                        format!("This key does two things at once. Change one of them. {} uses it too.", t.who),
                    ),
                    _ if clashing => ("note", "This key does two things at once. Change one of them.".into()),
                    Some(t) => (
                        if ours && t.mods == 0 { "note" } else { "text" },
                        who_uses(&theirs, key_name(p), ours),
                    ),
                    _ if ours => ("text", "Here's what it does.".into()),
                    _ => ("text", "Nothing uses this key.".into()),
                };
                add("m1".into(), kind, [left, LOW + 92.0, 340.0, 90.0], 0, &text, "", None);
                add(
                    "addh".into(),
                    "button",
                    [left, LOW + 192.0, 300.0, 50.0],
                    0,
                    "Put something here",
                    "",
                    Some(Act::AddHere),
                );
                if self.tab == FLY_TAB {
                    add(
                        "flyo".into(),
                        "button",
                        [left, LOW + 250.0, 300.0, 50.0],
                        0,
                        "Flying options",
                        "",
                        Some(Act::FlyOptions),
                    );
                }
                let mut most = 6;
                if opens {
                    // Its own line, under the others.
                    most = 5;
                    let y = LOW + 20.0 + all.len().min(5) as f32 * 57.0;
                    add("mp".into(), "text", [col, y + 11.0, 120.0, 32.0], 0, "Always", "", None);
                    add(
                        "mn".into(),
                        "title",
                        [col + 130.0, y + 4.0, 420.0, 42.0],
                        0,
                        if k.menu_key.mods().next().is_some() {
                            "Part of the menu's keys"
                        } else {
                            "Opens this menu"
                        },
                        "",
                        None,
                    );
                    add(
                        "mc".into(),
                        "button",
                        [RIGHT - 300.0, y, 130.0, 48.0],
                        0,
                        "Change",
                        "",
                        Some(Act::MenuKey),
                    );
                }
                let rows = if all.len() > most { most - 1 } else { all.len() };
                let below = if opens { 1.0 } else { 0.0 };
                if all.len() > most {
                    let more = format!("And {} more. Move some of these to see them.", all.len() - rows);
                    add(
                        "more".into(),
                        "text",
                        [col, LOW + 316.0 - below * 57.0, 1000.0, 32.0],
                        0,
                        &more,
                        "",
                        None,
                    );
                }
                for (n, &i) in all.iter().take(rows).enumerate() {
                    let y = LOW + 20.0 + n as f32 * 57.0;
                    let a = &ACTIONS[i];
                    let place = match a.places {
                        p if p & (FOOT | CAR | FLY) == FOOT | CAR | FLY => "Everywhere",
                        p if p & (FOOT | CAR) == FOOT | CAR => "Foot + car",
                        p if p & FOOT != 0 => "On foot",
                        p if p & (CAR | FLY) == CAR | FLY => "In vehicles",
                        p if p & CAR != 0 => "Driving",
                        p if p & FLY != 0 => "Flying",
                        p if p & PHONE != 0 => "Phone",
                        _ => "Menus",
                    };
                    add(format!("ap{i}"), "text", [col, y + 11.0, 120.0, 32.0], 0, place, "", None);
                    add(format!("an{i}"), "title", [col + 130.0, y + 4.0, 420.0, 42.0], 0, a.name, "", None);
                    if (a.get)(k.binds) != (a.get)(&gta_v()) {
                        let label = format!("GTA V: {}", shown((a.get)(&gta_v())));
                        add(
                            format!("av{i}"),
                            "button",
                            [RIGHT - 560.0, y, 250.0, 48.0],
                            0,
                            &label,
                            "",
                            Some(Act::ToGtaV(i)),
                        );
                    }
                    add(
                        format!("ac{i}"),
                        "button",
                        [RIGHT - 300.0, y, 130.0, 48.0],
                        0,
                        "Change",
                        "",
                        Some(Act::Change(i)),
                    );
                    add(
                        format!("ar{i}"),
                        "button",
                        [RIGHT - 160.0, y, 136.0, 48.0],
                        0,
                        "Remove",
                        "",
                        Some(Act::Remove(i)),
                    );
                }
                for (n, e) in extra.iter().enumerate() {
                    let y = LOW + 20.0 + (all.len() + usize::from(opens) + n) as f32 * 57.0;
                    add(format!("ep{n}"), "text", [col, y + 11.0, 120.0, 32.0], 0, e.place, "", None);
                    add(format!("en{n}"), "title", [col + 130.0, y + 4.0, 420.0, 42.0], 0, e.name, "", None);
                    if !e.with.is_empty() {
                        add(
                            format!("ew{n}"),
                            "text",
                            [RIGHT - 560.0, y + 11.0, 520.0, 32.0],
                            0,
                            &format!("Comes with {}", e.with),
                            "",
                            None,
                        );
                    }
                }
            }
        }
        if self.mode == Mode::Normal {
            if !self.undo.is_empty() {
                add(
                    "undo".into(),
                    "button",
                    [left + 210.0, LOW + 308.0, 120.0, 50.0],
                    0,
                    "Undo",
                    "",
                    Some(Act::Undo),
                );
            }
            let (label, st) = if self.sure {
                ("Sure? Click again", PICKED)
            } else {
                ("Reset all keys", 0)
            };
            add(
                "reset".into(),
                "button",
                [left, LOW + 308.0, 200.0, 50.0],
                st,
                label,
                "",
                Some(Act::ResetAll),
            );
        }
        out
    }

    /// The actions offered on this tab.
    fn choices(&self) -> impl Iterator<Item = usize> {
        let tab = self.tab;
        (0..ACTIONS.len()).filter(move |&i| match tab {
            0 => ACTIONS[i].group == P_FOOT,
            1 => ACTIONS[i].group == P_CAR,
            FLY_TAB => ACTIONS[i].group == P_FLY || ACTIONS[i].group == P_CAR && ACTIONS[i].places & FLY != 0,
            _ => ACTIONS[i].group == P_PHONE || ACTIONS[i].group == P_MENUS,
        })
    }

    /// The screen as text for the movie.
    pub fn spec(&self, k: &Keys<'_>) -> String {
        let mut s = String::new();
        for b in self.boxes(k) {
            s += &format!(
                "{}\t{}\t{:.0}\t{:.0}\t{:.0}\t{:.0}\t{}\t{}\t{}\n",
                b.id, b.kind, b.x, b.y, b.w, b.h, b.state, b.label, b.sub
            );
        }
        s
    }

    /// Moves the pointer; what it is over gets the highlight.
    pub fn point(&mut self, k: &Keys<'_>, dx: i32, dy: i32) {
        if (dx, dy) == (0, 0) {
            return;
        }
        self.x = (self.x + dx as f32).clamp(0.0, 1919.0);
        self.y = (self.y + dy as f32).clamp(0.0, 1079.0);
        if let Some(a) = self.under(k) {
            self.focus = a;
        }
    }

    /// Puts the pointer at `x`, `y`.
    pub fn point_at(&mut self, k: &Keys<'_>, x: f32, y: f32) {
        if (self.x, self.y) != (x, y) {
            (self.x, self.y) = (x, y);
            if let Some(a) = self.under(k) {
                self.focus = a;
            }
        }
    }

    fn under(&self, k: &Keys<'_>) -> Option<Act> {
        self.at(k, self.x, self.y)
    }

    /// What a click at `x`, `y` would do.
    pub fn at(&self, k: &Keys<'_>, x: f32, y: f32) -> Option<Act> {
        let hit = |b: &Box| x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
        self.boxes(k)
            .iter()
            .rev()
            .filter(|b| b.act.is_some())
            .find(|b| hit(b))
            .and_then(|b| b.act)
    }

    /// Clicks at the pointer.
    pub fn click(&mut self, k: &mut Keys<'_>) -> Then {
        match self.under(k) {
            Some(a) => self.act(k, a),
            None => Then::Nothing,
        }
    }

    /// Moves the highlight to the nearest box that way (arrow keys, controller).
    pub fn go(&mut self, k: &Keys<'_>, dx: f32, dy: f32) {
        let boxes = self.boxes(k);
        let can: Vec<&Box> = boxes
            .iter()
            .filter(|b| b.act.is_some_and(|a| a == self.focus || !matches!(a, Act::Slide(_))))
            .collect();
        let Some(from) = can.iter().find(|b| b.act == Some(self.focus)).or(can.first()) else {
            return;
        };
        let (cx, cy) = (from.x + from.w / 2.0, from.y + from.h / 2.0);
        let off = |p: f32, lo: f32, len: f32| {
            if p < lo {
                lo - p
            } else if p > lo + len {
                p - lo - len
            } else {
                0.0
            }
        };
        let mut best: Option<(f32, Act)> = None;
        for b in &can {
            let (bx, by) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
            // How far past this box's edge the other one starts, and how far it is to the side.
            let (ahead, side) = if dx != 0.0 {
                ((bx - cx) * dx - (from.w + b.w) / 2.0, off(cy, b.y, b.h))
            } else {
                ((by - cy) * dy - (from.h + b.h) / 2.0, off(cx, b.x, b.w))
            };
            let score = ahead.max(0.0) + side * 2.0;
            if ahead >= -1.0 && b.act != from.act && best.is_none_or(|(s, _)| score < s) {
                best = b.act.map(|a| (score, a));
            }
        }
        self.focus = best.map_or(from.act.unwrap_or(self.focus), |(_, a)| a);
    }

    /// Clicks the highlighted box.
    pub fn enter(&mut self, k: &mut Keys<'_>) -> Then {
        let f = self.focus;
        // The slider follows the pointer; with keys, its + and - do the same.
        if let Act::Slide(_) = f {
            return Then::Nothing;
        }
        if self.boxes(k).iter().any(|b| b.act == Some(f)) {
            self.act(k, f)
        } else {
            Then::Nothing
        }
    }

    /// Shows a key the player pressed.
    pub fn look_at(&mut self, b: Bind) {
        if self.mode == Mode::Normal && self.tab < MOUSE_TAB {
            let drawn = match b {
                Bind::Shift => Bind::LShift,
                Bind::Ctrl => Bind::LCtrl,
                b => b,
            };
            self.picked = Some(drawn);
            self.focus = Act::Key(drawn);
            self.sure = false;
        }
    }

    /// Makes `b` the key that opens the menu, unless something else needs it.
    fn give_menu_key(&mut self, k: &mut Keys<'_>, b: Bind) -> Then {
        use Bind::*;
        let new = Combo { key: b, ..self.mods };
        self.refused = if let Some(a) = ACTIONS.iter().find(|a| overlap((a.get)(k.binds), b)) {
            format!("{} is already used for: {}. Press another key.", key_name(b), a.name)
        } else if matches!(
            b,
            Enter
                | Esc
                | Backspace
                | Up
                | Down
                | Left
                | Right
                | PageUp
                | PageDown
                | Numpad0
                | Numpad2
                | Numpad4
                | Numpad5
                | Numpad6
                | Numpad8
        ) {
            format!("{} moves around in menus. Press another key.", key_name(b))
        } else if menu_key_name(b).is_none() {
            format!("{} needs another key with it. Press another key.", key_name(b))
        } else if self.mods.alt && b == F4 {
            "Alt + F4 closes the game. Press another key.".into()
        } else if self.mods.alt && b == Tab {
            "Alt + Tab switches windows. Press another key.".into()
        } else {
            self.mode = Mode::Normal;
            self.focus = Act::MenuKey;
            String::new()
        };
        if self.mode == Mode::MenuKey || *k.menu_key == new {
            return Then::Nothing;
        }
        *k.menu_key = new;
        Then::Changed
    }

    /// Puts the action being changed on `b`.
    pub fn give(&mut self, k: &mut Keys<'_>, b: Bind) -> Then {
        if self.mode == Mode::MenuKey {
            return self.give_menu_key(k, b);
        }
        let Mode::Listening(i) = self.mode else { return Then::Nothing };
        self.mode = Mode::Normal;
        let then = self.set(k, i, b);
        self.look_at(b);
        then
    }

    fn set(&mut self, k: &mut Keys<'_>, i: usize, b: Bind) -> Then {
        // The key it already has is nothing to undo.
        if (ACTIONS[i].get)(k.binds) == b {
            return Then::Nothing;
        }
        self.remember(k);
        (ACTIONS[i].set)(k.binds, b);
        Then::Changed
    }

    /// The pointer moved with the button held: a slider goes along.
    pub fn drag(&mut self, k: &mut Keys<'_>) -> Then {
        self.sliding.map_or(Then::Nothing, |i| self.slide(k, i))
    }

    pub fn let_go(&mut self) {
        self.sliding = None;
    }

    pub fn is_sliding(&self) -> bool {
        self.sliding.is_some()
    }

    /// The wheel over a slider, or its + and -: one small step.
    pub fn wheel(&mut self, k: &mut Keys<'_>, up: bool) -> Then {
        let (true, Act::Slide(i) | Act::Dial(i, _)) = (self.tab == MOUSE_TAB, self.focus) else {
            return Then::Nothing;
        };
        let d = &DIALS[i];
        let (now, step) = ((d.get)(k.mouse), 1.0 / d.per_one());
        self.dial(k, i, if up { now + step } else { now - step })
    }

    /// Sets a mouse setting to the small step nearest `to`.
    fn dial(&mut self, k: &mut Keys<'_>, i: usize, to: f32) -> Then {
        let d = &DIALS[i];
        let (min, max) = (d.steps[0], d.steps[d.steps.len() - 1]);
        let v = (((to * d.per_one() + 0.5) as i32) as f32 / d.per_one()).clamp(min, max);
        if (d.get)(k.mouse) == v {
            return Then::Nothing;
        }
        (d.set)(k.mouse, v);
        Then::Changed
    }

    /// Sets a mouse setting to where the pointer is, with the knob right under it.
    fn slide(&mut self, k: &mut Keys<'_>, i: usize) -> Then {
        self.focus = Act::Slide(i);
        let d = &DIALS[i];
        let at = ((self.x - SLIDER - KNOB) / (SLIDER_W - 2.0 * KNOB)).clamp(0.0, 1.0);
        self.dial(k, i, at * d.steps[d.steps.len() - 1])
    }

    fn remember(&mut self, k: &Keys<'_>) {
        if self.undo.len() >= 30 {
            self.undo.remove(0);
        }
        self.undo.push(*k.binds);
    }

    pub fn act(&mut self, k: &mut Keys<'_>, a: Act) -> Then {
        self.focus = a;
        let sure = core::mem::take(&mut self.sure);
        self.refused.clear();
        match a {
            Act::Key(b) => {
                if let Mode::Listening(_) = self.mode {
                    return self.give(k, bind_for(b));
                }
                self.mode = Mode::Normal;
                self.picked = Some(b);
            }
            Act::Tab(t) => {
                // The key being changed can be on any tab; a list of choices belongs to one.
                if self.mode != Mode::Normal && (self.mode == Mode::Choosing || self.mode == Mode::MenuKey || t >= MOUSE_TAB) {
                    self.mode = Mode::Normal;
                }
                if t == FLY_TAB && self.mode == Mode::Normal {
                    self.picked = None;
                }
                self.tab = t;
            }
            Act::Change(i) => self.mode = Mode::Listening(i),
            Act::ToGtaV(i) => {
                self.set(k, i, (ACTIONS[i].get)(&gta_v()));
                self.look_at((ACTIONS[i].get)(k.binds));
                return Then::Changed;
            }
            Act::Remove(i) => {
                self.set(k, i, Bind::None);
                self.refocus();
                return Then::Changed;
            }
            Act::AddHere => self.mode = Mode::Choosing,
            Act::Choose(i) => {
                let Some(p) = self.picked else { return Then::Nothing };
                self.mode = Mode::Normal;
                let then = self.set(k, i, bind_for(p));
                self.refocus();
                return then;
            }
            Act::Cancel => self.cancel(),
            Act::Undo => {
                if let Some(b) = self.undo.pop() {
                    *k.binds = b;
                    self.refocus();
                    return Then::Changed;
                }
            }
            Act::ResetAll if sure => {
                self.remember(k);
                *k.binds = gta_v();
                return Then::Changed;
            }
            Act::ResetAll => self.sure = true,
            Act::Dial(i, up) => {
                let d = &DIALS[i];
                let now = (d.get)(k.mouse);
                let v = if up {
                    if now >= d.steps[d.steps.len() - 1] {
                        now
                    } else {
                        next_step(d.steps, now)
                    }
                } else {
                    d.steps.iter().rev().copied().find(|&s| s < now - 0.001).unwrap_or(d.steps[0])
                };
                (d.set)(k.mouse, v);
                return Then::Changed;
            }
            Act::Slide(i) => {
                self.sliding = Some(i);
                return self.slide(k, i);
            }
            Act::Invert => {
                k.mouse.invert_y = !k.mouse.invert_y;
                return Then::Changed;
            }
            Act::ScrollWheel => {
                k.mouse.wheel_popup = !k.mouse.wheel_popup;
                return Then::Changed;
            }
            Act::ResetMouse => {
                *k.mouse = MouseConfig {
                    enabled: k.mouse.enabled,
                    ..gta_v_mouse()
                };
                return Then::Changed;
            }
            Act::Fly(i) => {
                let on = (SWITCHES[i].of)(k.flight);
                *on = !*on;
                return Then::Changed;
            }
            Act::FlySpeed => {
                k.flight.speed = (k.flight.speed + 1) % SPEEDS.len();
                return Then::Changed;
            }
            Act::Free(i) => {
                let on = (free_move::SWITCHES[i].of)(k.moves);
                *on = !*on;
                return Then::Changed;
            }
            Act::FlyOptions => {
                self.picked = None;
                self.focus = Act::Fly(0);
            }
            Act::Theme(i) => {
                if *k.theme != i {
                    *k.theme = i;
                    return Then::Changed;
                }
            }
            Act::MenuKey => {
                self.tab = SETTINGS_TAB;
                self.mode = Mode::MenuKey;
                self.mods = Combo::plain(Bind::None);
            }
            Act::MenuKeyReset => {
                self.mode = Mode::MenuKey;
                self.mods = MENU_KEY;
                let then = self.give_menu_key(k, MENU_KEY.key);
                // Refused: the reason shows, and nothing is waited for.
                self.mode = Mode::Normal;
                return then;
            }
            Act::Strokes => {
                k.strokes.on = !k.strokes.on;
                return Then::Changed;
            }
            Act::StrokesSize => {
                k.strokes.size = (k.strokes.size + 1) % SIZES.len();
                return Then::Changed;
            }
            Act::StrokesCorner => {
                k.strokes.corner = (k.strokes.corner + 1) % CORNERS.len();
                return Then::Changed;
            }
            Act::Close => return Then::Close,
        }
        Then::Nothing
    }

    /// The highlighted button is gone: highlight the picked key.
    fn refocus(&mut self) {
        self.focus = Act::Key(self.picked.unwrap_or(Bind::W));
    }

    /// Back out of changing or choosing.
    pub fn cancel(&mut self) {
        if self.mode == Mode::MenuKey {
            self.focus = Act::MenuKey;
        } else {
            self.refocus();
        }
        self.mode = Mode::Normal;
        self.refused.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu_ui::PRESSABLE;

    fn with<R>(f: impl FnOnce(&mut Board, &mut Keys<'_>) -> R) -> R {
        let (mut binds, mut mouse, mut theme, mut menu_key) = (gta_v(), gta_v_mouse(), 0, MENU_KEY);
        let mut strokes = Strokes::OFF;
        let mut flight = Flight::default();
        let mut moves = FreeMove::default();
        let mut k = Keys {
            strokes: &mut strokes,
            flight: &mut flight,
            moves: &mut moves,
            binds: &mut binds,
            mouse: &mut mouse,
            status: Status::Working,
            save_failed: false,
            theme: &mut theme,
            menu_key: &mut menu_key,
            menu_text: "",
        };
        f(&mut Board::new(), &mut k)
    }
    fn action(name: &str) -> usize {
        ACTIONS.iter().position(|a| a.name == name).unwrap()
    }
    fn click_on(b: &mut Board, k: &mut Keys<'_>, a: Act) -> Then {
        let at = b
            .boxes(k)
            .into_iter()
            .find(|x| x.act == Some(a))
            .unwrap_or_else(|| panic!("{a:?} isn't on screen"));
        b.x = 0.0;
        b.y = 0.0;
        b.point(k, (at.x + at.w / 2.0) as i32, (at.y + at.h / 2.0) as i32);
        assert_eq!(b.focus, a, "the pointer highlights it");
        b.click(k)
    }
    fn names(b: &Board, k: &Keys<'_>) -> Vec<String> {
        b.boxes(k).into_iter().filter(|x| x.id.starts_with("an")).map(|x| x.label).collect()
    }

    #[test]
    fn every_key_is_drawn_once() {
        let all = keys();
        for &b in PRESSABLE.iter().chain(&[Bind::WheelUp, Bind::WheelDown]) {
            assert!(all.iter().any(|k| overlap(k.0, b)), "{b:?}");
        }
        for (i, a) in all.iter().enumerate() {
            assert!(all[i + 1..].iter().all(|b| a.0 != b.0));
        }
    }

    #[test]
    fn nothing_overlaps_or_leaves_the_screen() {
        with(|b, k| {
            // A crowded key, with every button showing.
            for n in ["Jump", "Crouch", "Horn", "Pick", "Map", "Dive in water", "Phone up"] {
                (ACTIONS[action(n)].set)(k.binds, Bind::J);
            }
            b.undo.push(*k.binds);
            // The menu's key on a crowded key too.
            *k.menu_key = Combo {
                ctrl: true,
                shift: true,
                alt: true,
                key: Bind::J,
            };
            b.mods = *k.menu_key;
            others::set_theirs(Vec::from([others::Theirs {
                who: "Spotify Radio".into(),
                vk: b'J',
                mods: 0,
                first: true,
            }]));
            for tab in 0..TABS.len() {
                for mode in [Mode::MenuKey, Mode::Normal, Mode::Choosing, Mode::Listening(3)] {
                    for picked in [None, Some(Bind::J), Some(Bind::Lmb)] {
                        (b.tab, b.mode, b.picked) = (tab, mode, picked);
                        let boxes: Vec<Box> = b
                            .boxes(k)
                            .into_iter()
                            .filter(|x| !matches!(x.kind, "panel" | "row" | "mouse"))
                            .collect();
                        for (i, p) in boxes.iter().enumerate() {
                            assert!(p.x >= 140.0 && p.y >= 70.0 && p.x + p.w <= 1780.0 && p.y + p.h <= 1010.0, "{p:?}");
                            for q in &boxes[i + 1..] {
                                let apart = p.x + p.w <= q.x || q.x + q.w <= p.x || p.y + p.h <= q.y || q.y + q.h <= p.y;
                                assert!(apart, "{p:?}\n{q:?}");
                                assert_ne!(p.id, q.id);
                            }
                        }
                    }
                }
            }
        });
    }

    #[test]
    fn clicking_a_key_shows_what_it_does_everywhere() {
        with(|b, k| {
            assert_eq!(click_on(b, k, Act::Key(Bind::R)), Then::Nothing);
            assert_eq!(names(b, k), ["Reload", "Melee attack", "Cinematic camera", "X button"]);
            click_on(b, k, Act::Key(Bind::RShift));
            assert_eq!(names(b, k), ["Sprint", "Stoppie", "Mouse flying, hold"]);
            click_on(b, k, Act::Key(Bind::Lmb));
            assert_eq!(names(b, k), ["Shoot, punch", "Shoot in vehicles"]);
            click_on(b, k, Act::Key(Bind::J));
            assert!(names(b, k).is_empty());
            b.look_at(Bind::Ctrl);
            assert_eq!(names(b, k), ["Crouch", "Wheelie"]);
        });
    }

    #[test]
    fn phone_and_menus_show_what_comes_with_other_keys() {
        with(|b, k| {
            let sub = |b: &Board, k: &Keys<'_>, key: Bind| b.boxes(k).into_iter().find(|x| x.act == Some(Act::Key(key))).unwrap().sub;
            let extra = |b: &Board, k: &Keys<'_>| -> Vec<String> {
                b.boxes(k).into_iter().filter(|x| x.id.starts_with("en")).map(|x| x.label).collect()
            };
            assert_eq!(sub(b, k, Bind::W), "Forward");
            click_on(b, k, Act::Tab(PHONE_TAB));
            for (key, what) in [
                (Bind::W, "Map up"),
                (Bind::S, "Map dn"),
                (Bind::Space, "Pick"),
                (Bind::Lmb, "Pick"),
                (Bind::Rmb, "Back"),
                (Bind::WheelUp, "Zoom +1"),
                (Bind::Esc, "Pause +1"),
                (Bind::J, ""),
            ] {
                assert_eq!(sub(b, k, key), what, "{key:?}");
            }
            click_on(b, k, Act::Key(Bind::W));
            assert_eq!(extra(b, k), ["Move the map up"]);
            // They move with the action they come with.
            (ACTIONS[action("Move forward")].set)(k.binds, Bind::J);
            assert_eq!((sub(b, k, Bind::W), sub(b, k, Bind::J)), (String::new(), "Map up".into()));
            // Not twice when the key has the same thing itself.
            (ACTIONS[action("Phone pick")].set)(k.binds, Bind::Lmb);
            assert_eq!(sub(b, k, Bind::Lmb), "Pick");
        });
    }

    #[test]
    fn change_add_remove_undo_reset() {
        with(|b, k| {
            let crouch = action("Crouch");
            click_on(b, k, Act::Key(Bind::LCtrl));
            click_on(b, k, Act::Change(crouch));
            assert_eq!(b.mode, Mode::Listening(crouch));
            assert_eq!(click_on(b, k, Act::Key(Bind::RAlt)), Then::Changed);
            assert_eq!((k.binds.crouch, b.picked, b.mode), (Bind::RAlt, Some(Bind::RAlt), Mode::Normal));
            assert_eq!(click_on(b, k, Act::ToGtaV(crouch)), Then::Changed);
            assert_eq!(k.binds.crouch, Bind::Ctrl);
            assert_eq!(click_on(b, k, Act::Remove(crouch)), Then::Changed);
            assert_eq!(k.binds.crouch, Bind::None);
            // An action with no key can be put back from any key.
            click_on(b, k, Act::Key(Bind::J));
            click_on(b, k, Act::AddHere);
            assert_eq!(click_on(b, k, Act::Choose(crouch)), Then::Changed);
            assert_eq!((k.binds.crouch, names(b, k)), (Bind::J, Vec::from(["Crouch".to_string()])));
            for _ in 0..4 {
                click_on(b, k, Act::Undo);
            }
            assert_eq!(*k.binds, gta_v());
            k.binds.jump = Bind::J;
            assert_eq!(click_on(b, k, Act::ResetAll), Then::Nothing);
            click_on(b, k, Act::Key(Bind::W));
            assert_eq!(click_on(b, k, Act::ResetAll), Then::Nothing, "clicking elsewhere takes it back");
            assert_eq!(click_on(b, k, Act::ResetAll), Then::Changed);
            assert_eq!(*k.binds, gta_v());
        });
    }

    #[test]
    fn every_action_can_be_chosen_on_some_tab() {
        let mut b = Board::new();
        let mut seen: Vec<usize> = (0..MOUSE_TAB)
            .flat_map(|t| {
                b.tab = t;
                b.choices().collect::<Vec<_>>()
            })
            .collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, (0..ACTIONS.len()).collect::<Vec<_>>());
    }

    #[test]
    fn arrows_reach_everything() {
        with(|b, k| {
            for (tab, picked) in (0..TABS.len()).flat_map(|t| [(t, None), (t, Some(Bind::R))]) {
                (b.tab, b.picked) = (tab, picked);
                let all: Vec<Act> = b
                    .boxes(k)
                    .iter()
                    .filter_map(|x| x.act)
                    .filter(|a| !matches!(a, Act::Slide(_)))
                    .collect();
                let mut seen = Vec::from([Act::Tab(tab)]);
                let mut next = 0;
                while next < seen.len() {
                    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                        b.focus = seen[next];
                        b.go(k, dx, dy);
                        if !seen.contains(&b.focus) {
                            seen.push(b.focus);
                        }
                    }
                    next += 1;
                }
                let missing: Vec<&Act> = all.iter().filter(|a| !seen.contains(a)).collect();
                assert!(missing.is_empty(), "tab {tab}, {picked:?}: {missing:?}");
            }
            (b.tab, b.focus) = (0, Act::Key(Bind::W));
            b.go(k, 1.0, 0.0);
            assert_eq!(b.focus, Act::Key(Bind::E));
            b.go(k, 0.0, 1.0);
            assert!(matches!(b.focus, Act::Key(Bind::S | Bind::D | Bind::F)), "{:?}", b.focus);
        });
    }

    #[test]
    fn mouse_tab() {
        with(|b, k| {
            click_on(b, k, Act::Tab(MOUSE_TAB));
            assert_eq!(click_on(b, k, Act::Dial(0, true)), Then::Changed);
            assert_eq!(k.mouse.sensitivity, 1.25);
            for _ in 0..20 {
                click_on(b, k, Act::Dial(0, false));
            }
            assert_eq!(k.mouse.sensitivity, 0.25, "stops at the end");
            for _ in 0..20 {
                click_on(b, k, Act::Dial(0, true));
            }
            assert_eq!(k.mouse.sensitivity, 4.0);
            click_on(b, k, Act::Invert);
            click_on(b, k, Act::ScrollWheel);
            assert!(k.mouse.invert_y && k.mouse.wheel_popup);
            click_on(b, k, Act::ResetMouse);
            assert_eq!(*k.mouse, gta_v_mouse());
            assert_eq!(click_on(b, k, Act::Close), Then::Close);
        });
    }

    #[test]
    fn sliders_follow_the_pointer() {
        with(|b, k| {
            click_on(b, k, Act::Tab(MOUSE_TAB));
            click_on(b, k, Act::Slide(0));
            assert_eq!(b.focus, Act::Slide(0));
            b.point(k, 3000, 400);
            assert_eq!(b.drag(k), Then::Changed);
            assert_eq!(k.mouse.sensitivity, 4.0);
            assert_eq!(b.drag(k), Then::Nothing, "nothing new to save");
            b.point(k, -3000, 0);
            b.drag(k);
            assert_eq!(k.mouse.sensitivity, 0.25);
            b.let_go();
            b.point(k, 3000, 0);
            assert_eq!(b.drag(k), Then::Nothing);
            assert_eq!(k.mouse.sensitivity, 0.25);
        });
    }

    #[test]
    fn same_key_again_is_no_change_and_crowded_keys_say_so() {
        with(|b, k| {
            let jump = action("Jump");
            b.act(k, Act::Key(Bind::Space));
            b.act(k, Act::Change(jump));
            assert_eq!(b.give(k, Bind::Space), Then::Nothing);
            assert!(b.undo.is_empty());
            for i in 0..8 {
                (ACTIONS[i].set)(k.binds, Bind::J);
            }
            b.act(k, Act::Key(Bind::J));
            assert_eq!(names(b, k).len(), 5);
            assert!(b.boxes(k).iter().any(|x| x.label.starts_with("And 3 more")));
            // Esc is no way out while changing the pause key, so the screen doesn't say so.
            for (i, a) in ACTIONS.iter().enumerate() {
                b.mode = Mode::Listening(i);
                assert_eq!(b.boxes(k).iter().any(|x| x.label.contains("Esc cancels")), a.key != "bind_pause");
            }
        });
    }

    #[test]
    fn sprint_and_jump_in_the_settings() {
        with(|b, k| {
            click_on(b, k, Act::Tab(SETTINGS_TAB));
            for (i, s) in free_move::SWITCHES.iter().enumerate() {
                let shown = |b: &Board, k: &Keys<'_>| b.boxes(k).into_iter().find(|x| x.is(Act::Free(i))).unwrap();
                for _ in 0..2 {
                    let on = !s.is_on(*k.moves);
                    assert_eq!(click_on(b, k, Act::Free(i)), Then::Changed);
                    assert_eq!(s.is_on(*k.moves), on);
                    let x = shown(b, k);
                    assert_eq!((x.label.as_str(), x.sub.as_str()), (s.name, if on { "On" } else { "Off" }));
                    assert_eq!(x.state & USED != 0, on);
                }
            }
            assert_eq!(*k.moves, FreeMove::default());
            let hint = |b: &Board, k: &Keys<'_>| b.boxes(k).into_iter().find(|x| x.id == "fm").unwrap().label;
            assert!(hint(b, k).starts_with("Off: "));
            click_on(b, k, Act::Free(1));
            assert!(!hint(b, k).contains("Off: "));
        });
    }

    #[test]
    fn settings_tab() {
        with(|b, k| {
            click_on(b, k, Act::Tab(SETTINGS_TAB));
            assert_eq!(click_on(b, k, Act::Theme(2)), Then::Changed);
            assert_eq!(click_on(b, k, Act::Theme(2)), Then::Nothing);
            assert_eq!(THEMES[*k.theme].name, "Vice");
            for (key, why) in [
                (Bind::R, "Reload"),
                (Bind::Shift, "Sprint"),
                (Bind::Backspace, "Phone back"),
                (Bind::PageUp, "menus"),
                (Bind::RAlt, "needs another"),
            ] {
                click_on(b, k, Act::MenuKey);
                assert_eq!(b.give(k, key), Then::Nothing, "{key:?}");
                assert!(
                    b.boxes(k).iter().any(|x| x.kind == "note" && x.label.contains(why)),
                    "{key:?}: {}",
                    b.refused
                );
                assert_eq!((*k.menu_key, b.mode), (MENU_KEY, Mode::MenuKey));
                b.cancel();
            }
            click_on(b, k, Act::MenuKey);
            assert_eq!(b.give(k, Bind::F7), Then::Changed);
            assert_eq!((*k.menu_key, b.mode), (Combo::plain(Bind::F7), Mode::Normal));
            click_on(b, k, Act::Tab(0));
            click_on(b, k, Act::Key(Bind::F7));
            let boxes = b.boxes(k);
            assert!(boxes.iter().any(|x| x.label == "F7" && x.kind == "key" && x.sub == "Menu"));
            assert!(boxes.iter().any(|x| x.label == "Opens this menu"));
            // Putting an action on it is a clash, and shown as one.
            click_on(b, k, Act::AddHere);
            click_on(b, k, Act::Choose(action("Jump")));
            assert!(b.boxes(k).iter().any(|x| x.act == Some(Act::Key(Bind::F7)) && x.state & CLASH != 0));
            click_on(b, k, Act::MenuKey);
            assert_eq!((b.tab, b.mode), (SETTINGS_TAB, Mode::MenuKey));
            b.cancel();
            assert_eq!(click_on(b, k, Act::MenuKeyReset), Then::Changed);
            assert_eq!(*k.menu_key, MENU_KEY);
            // Combinations: the game's own keys and Alt + F4 stay off limits.
            click_on(b, k, Act::MenuKey);
            b.mods = Combo {
                ctrl: true,
                alt: true,
                ..b.mods
            };
            assert_eq!((b.give(k, Bind::R), b.give(k, Bind::F4)), (Then::Nothing, Then::Nothing));
            b.mods.alt = false;
            assert!(b.boxes(k).iter().any(|x| x.label == "Ctrl + ..."));
            assert_eq!(b.give(k, Bind::J), Then::Changed);
            let boxes = b.boxes(k);
            assert!(boxes.iter().any(|x| x.label == "Ctrl + J") && boxes.iter().any(|x| x.label.starts_with("Heads up: Ctrl is also")));
            assert_eq!(click_on(b, k, Act::MenuKeyReset), Then::Changed);
            assert_eq!(*k.menu_key, MENU_KEY);
        });
    }

    #[test]
    fn keys_shared_with_other_mods_say_so() {
        let theirs = |vk, mods| others::Theirs {
            who: "Spotify Radio".into(),
            vk,
            mods,
            first: true,
        };
        with(|b, k| {
            let notes = |b: &Board, k: &Keys<'_>| {
                b.boxes(k)
                    .into_iter()
                    .filter(|x| x.kind == "note")
                    .map(|x| x.label)
                    .collect::<Vec<_>>()
            };
            others::set_theirs([theirs(b'M', 0), theirs(b'K', others::bits(true, false, false)), theirs(b'Q', 1)].into());
            click_on(b, k, Act::Key(Bind::M));
            assert_eq!(notes(b, k), ["Spotify Radio uses this key too, and it goes first."]);
            let boxes = b.boxes(k);
            let marked: Vec<&str> = boxes.iter().filter(|x| x.state & THEIRS != 0).map(|x| x.label.as_str()).collect();
            assert_eq!(marked, ["Q", "K", "M"], "the keys with a mark");
            click_on(b, k, Act::Key(Bind::Q));
            assert_eq!(notes(b, k), [] as [&str; 0], "only with Ctrl");
            assert!(b.boxes(k).iter().any(|x| x.label == "Spotify Radio uses Ctrl + Q."));
            click_on(b, k, Act::Tab(SETTINGS_TAB));
            let boxes = b.boxes(k);
            assert!(boxes.iter().any(|x| x.label == "Heads up: Spotify Radio uses Ctrl + K too."));
            others::set_theirs(Vec::new());
            assert!(b.boxes(k).iter().any(|x| x.label.starts_with("Heads up: Ctrl is also")));
        });
    }

    #[test]
    fn who_uses_a_key() {
        let t = |who: &str, mods, first| others::Theirs {
            who: who.into(),
            vk: b'V',
            mods,
            first,
        };
        let trainer = t("Chaos Trainer", 0, false);
        assert_eq!(
            who_uses(&[trainer.clone()], "V", true),
            "Chaos Trainer uses this key too. Both work at once."
        );
        assert_eq!(
            who_uses(&[trainer.clone(), t("Radio", others::bits(true, true, false), true)], "V", false),
            "Chaos Trainer uses this key. Radio uses Ctrl + Shift + V."
        );
        let long = "A Mod With A Long Name 24";
        let both = [t("Radio", 0, true), t("Radio", 1, true)];
        assert_eq!(
            who_uses(&both, "V", true),
            "Radio uses this key too, and it goes first. It uses Ctrl + V too."
        );
        others::set_theirs([t("Radio", 1, true), trainer.clone(), t("Trainer", 1, true), t("Radio", 0, true)].into());
        let order: Vec<_> = others::on_key(b"V").into_iter().map(|t| (t.who, t.mods)).collect();
        let is = |who: &str, mods| (String::from(who), mods);
        assert_eq!(
            order,
            [is("Chaos Trainer", 0), is("Radio", 0), is("Radio", 1), is("Trainer", 1)],
            "each mod's together"
        );
        others::set_theirs(Vec::new());
        let many = [t(long, 0, true), t(long, 1, true), t(long, 2, true), trainer];
        let text = who_uses(&many, "V", true);
        assert!(text.ends_with(" And 2 more.") && text.len() <= 100, "{text}");
        with(|b, k| {
            assert_eq!(b.boxes(k).iter().filter(|x| x.kind == "key" && x.id.starts_with('s')).count(), 3);
            others::set_theirs(many.into());
            assert_eq!(b.boxes(k).iter().filter(|x| x.kind == "key" && x.id.starts_with('s')).count(), 4);
        });
    }

    #[test]
    fn keystrokes() {
        with(|b, k| {
            click_on(b, k, Act::Tab(SETTINGS_TAB));
            let has = |b: &Board, k: &Keys<'_>, label: &str, sub: &str| b.boxes(k).iter().any(|x| x.label == label && x.sub == sub);
            assert!(has(b, k, "Show keystrokes", "Off") && has(b, k, "Size: Medium", ""));
            assert_eq!(click_on(b, k, Act::Strokes), Then::Changed);
            assert!(k.strokes.on && has(b, k, "Show keystrokes", "On"));
            for name in ["Large", "Small", "Medium"] {
                assert_eq!(click_on(b, k, Act::StrokesSize), Then::Changed);
                assert!(has(b, k, &format!("Size: {name}"), ""));
            }
            for name in ["Bottom left", "Top left", "Top right", "Bottom right"] {
                assert_eq!(click_on(b, k, Act::StrokesCorner), Then::Changed);
                assert!(has(b, k, &format!("Corner: {name}"), ""));
            }
            // With the arrow keys, from the menu's key down.
            b.focus = Act::MenuKey;
            b.go(k, 0.0, 1.0);
            assert!(
                matches!(b.focus, Act::Strokes | Act::StrokesSize | Act::StrokesCorner),
                "{:?}",
                b.focus
            );
            assert_eq!(b.enter(k), Then::Changed);
        });
    }

    #[test]
    fn flying_tab() {
        with(|b, k| {
            let sub = |b: &Board, k: &Keys<'_>, key: Bind| b.boxes(k).into_iter().find(|x| x.act == Some(Act::Key(key))).unwrap().sub;
            let says = |b: &Board, k: &Keys<'_>, text: &str| b.boxes(k).iter().any(|x| x.label == text);
            click_on(b, k, Act::Key(Bind::G));
            assert_eq!(sub(b, k, Bind::W), "Forward");
            // It opens with its options, whatever key was picked.
            click_on(b, k, Act::Tab(FLY_TAB));
            for (key, what) in [
                (Bind::W, "Power +"),
                (Bind::A, "Turn L"),
                (Bind::Numpad8, "Nose dn"),
                (Bind::Numpad6, "Roll R"),
                (Bind::G, "Gear"),
                (Bind::RShift, "Mouse fly"),
                (Bind::Lmb, "Shoot"),
                (Bind::F, "Get out"),
                (Bind::C, "Behind"),
                (Bind::H, ""),
                (Bind::X, ""),
            ] {
                assert_eq!(sub(b, k, key), what, "{key:?}");
            }
            for (i, s) in SWITCHES.iter().enumerate() {
                let was = s.is_on(*k.flight);
                assert_eq!(was, s.name == "Smooth keys", "{}", s.name);
                assert_eq!(click_on(b, k, Act::Fly(i)), Then::Changed);
                assert_eq!(s.is_on(*k.flight), !was);
            }
            assert!(says(b, k, "The mouse is the stick. Hold Shift to look around."));
            let tip = "Plane: hold W, then Numpad 5 to take off. Helicopter: W goes up, Numpad 8 goes forward.";
            assert!(says(b, k, tip));
            assert!(says(b, k, "Push the mouse forward to climb."));
            for name in ["Fast", "Slow", "Normal"] {
                assert_eq!(click_on(b, k, Act::FlySpeed), Then::Changed);
                assert!(says(b, k, &format!("Mouse speed: {name}")));
            }
            k.binds.fly_mouse = Bind::None;
            assert!(says(b, k, "The mouse is the stick."));
            // A key takes their place until they are asked for again.
            click_on(b, k, Act::Key(Bind::G));
            assert_eq!(
                names(b, k),
                ["Switch shoulder", "Set off explosives", "Door hit, bike kick", "Landing gear"]
            );
            assert!(!says(b, k, "Smooth keys"));
            click_on(b, k, Act::FlyOptions);
            assert!(says(b, k, "Smooth keys") && b.picked.is_none());
            assert_eq!(b.enter(k), Then::Changed);
            // Looking for the new key of something on this tab goes on with that.
            click_on(b, k, Act::Tab(0));
            click_on(b, k, Act::Key(Bind::Space));
            click_on(b, k, Act::Change(action("Jump")));
            click_on(b, k, Act::Tab(FLY_TAB));
            assert_eq!(click_on(b, k, Act::Key(Bind::J)), Then::Changed);
            assert_eq!((k.binds.jump, b.picked), (Bind::J, Some(Bind::J)));
        });
    }

    #[test]
    fn themes_are_readable() {
        let light = |c: u32| {
            let f = |s: u32| {
                let v = f64::from((c >> s) & 255) / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * f(16) + 0.7152 * f(8) + 0.0722 * f(0)
        };
        for t in &THEMES {
            let c = &t.colours;
            // Ink on what is behind it.
            for (ink, on) in [(4, 0), (4, 1), (4, 2), (5, 1), (5, 2), (7, 6), (8, 3), (12, 0), (12, 1)] {
                let (a, b) = (light(c[ink]), light(c[on]));
                let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(ratio >= 4.5, "{}: {ink} on {on} is {ratio:.2}", t.name);
            }
            assert_eq!(theme_named(&t.name.to_lowercase()), theme_named(t.name));
        }
        assert_eq!(theme_named("nope"), 0);
    }

    /// Writes a few screens for the movie preview (`VIEWS=file`).
    #[test]
    fn views() {
        let Some(file) = std::option_env!("VIEWS") else { return };
        others::set_theirs(crate::their_keys::sample());
        let spec = |b: &Board, k: &Keys<'_>| format!("@\t{}\t{}\n#\t{}\n{}", b.x, b.y, theme_spec(*k.theme), b.spec(k));
        with(|b, k| {
            let mut out = Vec::from([spec(b, k)]);
            click_on(b, k, Act::Key(Bind::R));
            out.push(spec(b, k));
            click_on(b, k, Act::Change(action("Melee attack")));
            out.push(spec(b, k));
            b.give(k, Bind::F);
            out.push(spec(b, k));
            click_on(b, k, Act::Undo);
            click_on(b, k, Act::Key(Bind::J));
            click_on(b, k, Act::AddHere);
            out.push(spec(b, k));
            b.cancel();
            click_on(b, k, Act::Tab(1));
            click_on(b, k, Act::Key(Bind::Q));
            out.push(spec(b, k));
            click_on(b, k, Act::Tab(FLY_TAB));
            out.push(spec(b, k));
            click_on(b, k, Act::Key(Bind::G));
            out.push(spec(b, k));
            click_on(b, k, Act::Tab(MOUSE_TAB));
            out.push(spec(b, k));
            click_on(b, k, Act::Tab(SETTINGS_TAB));
            out.push(spec(b, k));
            click_on(b, k, Act::MenuKey);
            b.mods.ctrl = true;
            out.push(spec(b, k));
            b.give(k, Bind::R);
            out.push(spec(b, k));
            b.give(k, Bind::K);
            out.push(spec(b, k));
            for i in 1..THEMES.len() {
                click_on(b, k, Act::Tab(SETTINGS_TAB));
                click_on(b, k, Act::Theme(i));
                if i == 2 {
                    out.push(spec(b, k));
                }
                click_on(b, k, Act::Tab(0));
                click_on(b, k, Act::Key(Bind::R));
                out.push(spec(b, k));
            }
            let v: Vec<&str> = out.iter().map(|s| s.trim_end_matches('\n')).collect();
            std::fs::write(file, v.join("\n=\n")).unwrap();
        });
    }
}
