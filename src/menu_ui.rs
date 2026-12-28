//! The in-game menu. It shows the keyboard screen (`board`); if that can't load, or the setting
//! `keyboard_screen = false` turns it off, a plain list with the same things.
//! Changes apply at once and are saved to `mods\vi-keys\settings.toml`.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use viper::menu::{Event, Input, Menu, MenuHandler, Page, Row};
use viper::Game;

use crate::board::{theme_spec, Board, Keys, Mode, Then, THEMES};
use crate::fly::{Flight, SPEEDS, SWITCHES};
use crate::free_move::{self, FreeMove};
use crate::kbm::{self, Bind, KeyBindings, Layout, MouseConfig};
use crate::strokes::Strokes;
use crate::window::SHARED;

pub const FOOT: u8 = 1;
pub const CAR: u8 = 2;
pub const PHONE: u8 = 4;
pub const MENUS: u8 = 8;
/// At the controls of an aircraft. `CAR` is any other vehicle.
pub const FLY: u8 = 16;

pub struct Action {
    pub key: &'static str,
    pub name: &'static str,
    /// Where the key works: two actions on one key only clash when they share a place.
    pub places: u8,
    pub group: u32,
    pub get: fn(&KeyBindings) -> Bind,
    pub set: fn(&mut KeyBindings, Bind),
}

macro_rules! actions {
    ($($field:ident, $name:literal, $places:expr, $group:expr;)*) => {
        pub const ACTIONS: &[Action] = &[$(Action {
            key: concat!("bind_", stringify!($field)),
            name: $name,
            places: $places,
            group: $group,
            get: |b| b.$field,
            set: |b, v| b.$field = v,
        }),*];
    };
}

const P_MAIN: u32 = 1;
pub const P_FOOT: u32 = 2;
pub const P_CAR: u32 = 3;
pub const P_PHONE: u32 = 4;
pub const P_MENUS: u32 = 5;
const P_MOUSE: u32 = 6;
const P_CLASHES: u32 = 7;
const P_ACTION: u32 = 8;
const P_PRESS: u32 = 9;
const P_RESET: u32 = 10;
pub const P_FLY: u32 = 11;
/// The keyboard screen, and the page over it while a key is being changed.
const P_BOARD: u32 = 20;
const P_BOARD_SUB: u32 = 21;

actions! {
    move_forward, "Move forward", FOOT, P_FOOT;
    move_back, "Move back", FOOT, P_FOOT;
    move_left, "Move left", FOOT, P_FOOT;
    move_right, "Move right", FOOT, P_FOOT;
    sprint, "Sprint", FOOT | CAR, P_FOOT;
    jump, "Jump", FOOT, P_FOOT;
    crouch, "Crouch", FOOT, P_FOOT;
    cover, "Take cover", FOOT, P_FOOT;
    dive, "Dive in water", FOOT, P_FOOT;
    enter_vehicle, "Get in or out", FOOT | CAR | FLY, P_FOOT;
    interact, "Interact", FOOT, P_FOOT;
    shoot, "Shoot, punch", FOOT, P_FOOT;
    aim, "Aim", FOOT, P_FOOT;
    reload, "Reload", FOOT, P_FOOT;
    melee_attack, "Melee attack", FOOT, P_FOOT;
    melee_block, "Melee block", FOOT, P_FOOT;
    weapon_wheel, "Weapon wheel", FOOT, P_FOOT;
    switch_shoulder, "Switch shoulder", FOOT, P_FOOT;
    sniper_zoom_in, "Next gun, zoom in", FOOT, P_FOOT;
    sniper_zoom_out, "Last gun, zoom out", FOOT, P_FOOT;
    special, "Focus", FOOT | CAR, P_FOOT;
    look_behind, "Look behind", FOOT | CAR | FLY, P_FOOT;
    detonate, "Set off explosives", FOOT, P_FOOT;
    veh_accel, "Accelerate", CAR, P_CAR;
    veh_brake, "Brake, reverse", CAR, P_CAR;
    veh_steer_left, "Steer left", CAR, P_CAR;
    veh_steer_right, "Steer right", CAR, P_CAR;
    veh_handbrake, "Handbrake", CAR, P_CAR;
    veh_shoot, "Shoot in vehicles", CAR | FLY, P_CAR;
    veh_aim, "Draw gun in vehicle", CAR | FLY, P_CAR;
    veh_weapon_cycle, "Vehicle weapons", CAR | FLY, P_CAR;
    veh_horn, "Horn", CAR, P_CAR;
    veh_headlights, "Headlights", CAR, P_CAR;
    veh_radio_next, "Radio, vehicle menu", CAR | FLY, P_CAR;
    veh_radio_prev, "Radio, second key", CAR | FLY, P_CAR;
    veh_look_behind, "Vehicle look behind", CAR | FLY, P_CAR;
    veh_cinematic, "Cinematic camera", CAR | FLY, P_CAR;
    veh_melee, "Door hit, bike kick", CAR, P_CAR;
    veh_indicator_left, "Left turn signal", CAR, P_CAR;
    veh_indicator_right, "Right turn signal", CAR, P_CAR;
    veh_lean_forward, "Stoppie", CAR, P_CAR;
    veh_lean_back, "Wheelie", CAR, P_CAR;
    veh_duck, "Duck", CAR, P_CAR;
    fly_up, "Throttle up", FLY, P_FLY;
    fly_down, "Throttle down", FLY, P_FLY;
    fly_left, "Turn left", FLY, P_FLY;
    fly_right, "Turn right", FLY, P_FLY;
    fly_nose_down, "Nose down", FLY, P_FLY;
    fly_nose_up, "Nose up", FLY, P_FLY;
    fly_roll_left, "Roll left", FLY, P_FLY;
    fly_roll_right, "Roll right", FLY, P_FLY;
    fly_gear, "Landing gear", FLY, P_FLY;
    fly_mouse, "Mouse flying, hold", FLY, P_FLY;
    camera_switch, "Change camera", FOOT | CAR | FLY, P_PHONE;
    map, "Map", FOOT | CAR | FLY | MENUS, P_PHONE;
    pause, "Pause menu", FOOT | CAR | FLY | MENUS, P_PHONE;
    character_wheel, "Switch character", FOOT | CAR | FLY, P_PHONE;
    partner_menu, "Partner menu", FOOT | CAR | FLY, P_PHONE;
    objective, "Mission objective", FOOT | CAR | FLY, P_PHONE;
    phone_open, "Open phone", FOOT | CAR | FLY, P_PHONE;
    phone_up, "Phone up", FOOT | CAR | FLY | PHONE | MENUS, P_PHONE;
    phone_down, "Phone down", FOOT | CAR | FLY | PHONE | MENUS, P_PHONE;
    phone_left, "Phone left", FOOT | CAR | FLY | PHONE | MENUS, P_PHONE;
    phone_right, "Phone right", FOOT | CAR | FLY | PHONE | MENUS, P_PHONE;
    phone_accept, "Phone pick", PHONE, P_PHONE;
    phone_back, "Phone back", PHONE, P_PHONE;
    menu_select, "Pick", MENUS, P_MENUS;
    menu_back, "Go back", MENUS, P_MENUS;
    menu_x, "X button", MENUS, P_MENUS;
    menu_y, "Y button", MENUS, P_MENUS;
    menu_tab_left, "Previous tab", MENUS, P_MENUS;
    menu_tab_right, "Next tab", MENUS, P_MENUS;
    menu_lstick, "Left stick click", MENUS, P_MENUS;
    menu_rstick, "Right stick click", MENUS, P_MENUS;
}

/// Pairs that share a key on purpose, or press the same game button anyway.
const FINE_TOGETHER: &[(&str, &str)] = &[
    ("bind_jump", "bind_melee_block"),
    ("bind_aim", "bind_melee_block"),
    ("bind_reload", "bind_melee_attack"),
    ("bind_look_behind", "bind_veh_look_behind"),
    ("bind_switch_shoulder", "bind_detonate"),
    // On the map's key there is no camera key.
    ("bind_camera_switch", "bind_map"),
    ("bind_veh_radio_next", "bind_veh_radio_prev"),
    ("bind_sprint", "bind_veh_lean_forward"),
];

/// The keys GTA V uses on PC, on top of the mod's default layout.
pub fn gta_v() -> KeyBindings {
    KeyBindings {
        crouch: Bind::Ctrl,
        dive: Bind::None,
        melee_attack: Bind::R,
        melee_block: Bind::Space,
        switch_shoulder: Bind::G,
        special: Bind::CapsLock,
        look_behind: Bind::C,
        veh_radio_next: Bind::Q,
        veh_cinematic: Bind::R,
        veh_melee: Bind::G,
        veh_duck: Bind::X,
        detonate: Bind::G,
        partner_menu: Bind::B,
        objective: Bind::Z,
        camera_switch: Bind::V,
        phone_open: Bind::Mmb,
        character_wheel: Bind::LAlt,
        ..KeyBindings::for_layout(Layout::Default)
    }
}

/// Mouse defaults: scrolling switches weapons, as in GTA V, instead of opening the wheel.
pub fn gta_v_mouse() -> MouseConfig {
    MouseConfig {
        wheel_popup: false,
        ..MouseConfig::default()
    }
}

/// Keys a press is looked up in. Right Alt is before Ctrl because AltGr sends both.
pub const PRESSABLE: &[Bind] = {
    use Bind::*;
    &[
        A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z, Digit0, Digit1, Digit2, Digit3, Digit4, Digit5,
        Digit6, Digit7, Digit8, Digit9, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, Numpad0, Numpad1, Numpad2, Numpad3, Numpad4,
        Numpad5, Numpad6, Numpad7, Numpad8, Numpad9, Space, RAlt, LAlt, Shift, Ctrl, Tab, Enter, Esc, Backspace, Up, Down, Left, Right,
        Insert, Delete, Home, End, PageUp, PageDown, CapsLock, Comma, Period, Slash, Semicolon, Quote, LBracket, RBracket, Minus, Equal,
        Grave, Backslash, Lmb, Rmb, Mmb, XButton1, XButton2,
    ]
};

/// The name written to the settings file: words for punctuation, so nothing needs escaping.
fn save_name(b: Bind) -> &'static str {
    match b {
        Bind::None => "None",
        Bind::Comma => "Comma",
        Bind::Period => "Period",
        Bind::Slash => "Slash",
        Bind::Semicolon => "Semicolon",
        Bind::Quote => "Quote",
        Bind::LBracket => "LBracket",
        Bind::RBracket => "RBracket",
        Bind::Minus => "Minus",
        Bind::Equal => "Equal",
        Bind::Grave => "Grave",
        Bind::Backslash => "Backslash",
        Bind::WheelUp => "WheelUp",
        Bind::WheelDown => "WheelDown",
        b => b.display_label(),
    }
}

pub fn shown(b: Bind) -> &'static str {
    match b {
        Bind::None => "No key",
        Bind::Lmb => "Left click",
        Bind::Rmb => "Right click",
        Bind::Mmb => "Middle click",
        b => b.display_label(),
    }
}

pub fn overlap(a: Bind, b: Bind) -> bool {
    a != Bind::None && (a == b || a.vks().iter().any(|v| b.vks().contains(v)))
}

pub fn clash(b: &KeyBindings, i: usize, j: usize) -> bool {
    let (x, y) = (&ACTIONS[i], &ACTIONS[j]);
    let fine = FINE_TOGETHER
        .iter()
        .any(|&(p, q)| (p, q) == (x.key, y.key) || (q, p) == (x.key, y.key));
    i != j && !fine && x.places & y.places != 0 && overlap((x.get)(b), (y.get)(b))
}

fn clashes(b: &KeyBindings) -> Vec<(usize, usize)> {
    (0..ACTIONS.len())
        .flat_map(|i| (i + 1..ACTIONS.len()).map(move |j| (i, j)))
        .filter(|&(i, j)| clash(b, i, j))
        .collect()
}

pub struct Dial {
    key: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    pub steps: &'static [f32],
    pub get: fn(&MouseConfig) -> f32,
    pub set: fn(&mut MouseConfig, f32),
}

impl Dial {
    /// Small steps in 1.0, for the slider: enough of them to feel smooth, few enough to hit a round number.
    pub fn per_one(&self) -> f32 {
        match self.steps[self.steps.len() - 1] {
            m if m <= 0.5 => 100.0,
            m if m <= 5.0 => 20.0,
            m if m <= 12.0 => 10.0,
            _ => 4.0,
        }
    }
}

macro_rules! dials {
    ($($key:literal, $field:ident, $name:literal, $help:literal, [$($v:literal),*];)*) => {
        pub const DIALS: &[Dial] = &[$(Dial {
            key: $key, name: $name, help: $help, steps: &[$($v),*], get: |m| m.$field, set: |m, v| m.$field = v,
        }),*];
    };
}

dials! {
    "mouse_sensitivity", sensitivity, "Sensitivity", "How fast you look around.",
        [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0];
    "mouse_y_gain", y_gain, "Up and down speed", "Lower this if looking up feels too fast.",
        [0.5, 0.8, 1.0, 1.2, 1.5, 1.8, 2.0, 2.5, 3.0];
    "mouse_accel", accel, "Acceleration", "Fast moves turn further. 0 is off.", [0.0, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 10.0];
    "mouse_aim_accel", aim_accel, "Aim acceleration", "The same while aiming. 0 is off.",
        [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 15.0, 20.0];
    "mouse_smoothing", smoothing, "Smoothing", "Higher is smoother but slower to react. 0 is off.",
        [0.0, 0.01, 0.02, 0.03, 0.05, 0.08, 0.1];
    "mouse_deadzone", deadzone, "Deadzone", "Raise this if slow moves do nothing.", [0.0, 0.05, 0.1, 0.15, 0.2, 0.3];
}

pub fn next_step(steps: &[f32], now: f32) -> f32 {
    steps.iter().copied().find(|&s| s > now + 0.001).unwrap_or(steps[0])
}

/// Why the keys might not be working, shown at the top of the menu.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Working,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Press {
    Idle,
    /// Waiting for the key that opened the page to be let go.
    LetGo(usize),
    Listening(usize),
    /// Got one (or cancelled): stay until everything is let go, so it doesn't work the menu too.
    Done(u8),
}

/// Ticks everything must be up before the menu listens to keys again.
const QUIET: u8 = 6;

/// One change to write to the settings file.
type Change = (&'static str, String);

/// The movie the game draws the keyboard screen with (`screen/build.sh`).
static MOVIE: &[u8] = include_bytes!("board.gfx");
/// Frames the movie gets to load before the plain list opens instead.
const LOAD_FRAMES: u32 = 90;
/// The keyboard screen's page holds rows only to tell the arrow keys apart: this one is
/// highlighted, and a move away from it is a move of the screen's own highlight.
const MIDDLE: usize = 20;

/// The framework's name of a key that can open the menu by itself.
pub fn menu_key_name(b: Bind) -> Option<&'static str> {
    if matches!(
        b,
        Bind::Shift | Bind::Ctrl | Bind::LAlt | Bind::RAlt | Bind::Lmb | Bind::Rmb | Bind::Mmb | Bind::XButton1 | Bind::XButton2
    ) {
        return None;
    }
    let vk = *b.vks().first()?;
    viper::Key::ALL.iter().find(|k| k.vk() == vk).map(|k| k.name())
}

/// The keys that open the menu: any of Ctrl, Shift and Alt, and one other key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Combo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: Bind,
}

impl Combo {
    pub const fn plain(key: Bind) -> Self {
        Self {
            ctrl: false,
            shift: false,
            alt: false,
            key,
        }
    }

    /// Ctrl, Shift and Alt, as far as they are part of it.
    pub fn mods(&self) -> impl Iterator<Item = (&'static str, Bind)> {
        [
            (self.ctrl, "Ctrl", Bind::Ctrl),
            (self.shift, "Shift", Bind::Shift),
            (self.alt, "Alt", Bind::LAlt),
        ]
        .into_iter()
        .filter_map(|(on, name, b)| on.then_some((name, b)))
    }

    /// For people, with `last` as the name of the other key: `Ctrl + K`.
    pub fn with(&self, last: &str) -> String {
        self.mods().map(|(n, _)| format!("{n} + ")).collect::<String>() + last
    }

    /// For the settings file: `Ctrl+K`.
    fn saved(&self) -> Option<String> {
        let last = menu_key_name(self.key)?;
        Some(self.mods().map(|(n, _)| format!("{n}+")).collect::<String>() + last)
    }

    /// From a `[keys] menu` text; no key if it is several choices or a key this menu doesn't know.
    pub fn parse(text: &str) -> Self {
        let [c] = chords(text)[..] else { return Self::plain(Bind::None) };
        match PRESSABLE.iter().copied().find(|&b| menu_key_name(b) == Some(c.key.name())) {
            Some(key) => Self {
                ctrl: c.ctrl,
                shift: c.shift,
                alt: c.alt,
                key,
            },
            None => Self::plain(Bind::None),
        }
    }
}

/// The keys that open the menu until the player picks others, and how the settings file writes them.
pub const MENU_KEY: Combo = Combo {
    ctrl: true,
    ..Combo::plain(Bind::K)
};
pub const MENU_KEY_TEXT: &str = "Ctrl+K";

/// The key presses a `[keys]` text stands for.
pub fn chords(text: &str) -> Vec<viper::Chord> {
    viper_rt::keys::parse_bindings(text).unwrap_or_default()
}

/// The presses that open the menu: `key`, or what `text` says if that is several or a key this menu doesn't know.
fn openers(key: Combo, text: &str) -> Vec<viper::Chord> {
    key.saved().map_or_else(|| chords(text), |t| chords(&t))
}

/// Whether `vk` with `mods` held is that press. Shift and Ctrl may be held as well (`while_moving`).
fn is_press(c: &viper::Chord, vk: u8, mods: Combo) -> bool {
    c.key.vk() == vk && c.alt == mods.alt && (mods.ctrl || !c.ctrl) && (mods.shift || !c.shift)
}

fn is_combo(all: &[viper::Chord], b: Bind, mods: Combo) -> bool {
    all.iter()
        .any(|c| (c.ctrl || c.shift || c.alt) && b.vks().iter().any(|&vk| is_press(c, vk, mods)))
}

/// The same keys with Shift or Ctrl also held. The framework wants exactly the keys of a binding,
/// so without these the menu wouldn't open while sprinting (Shift) or sneaking (Ctrl).
pub fn while_moving(text: &str) -> Vec<viper::Chord> {
    let plain = chords(text);
    let mut out = Vec::new();
    for c in &plain {
        for (ctrl, shift) in [(false, true), (true, false), (true, true)] {
            let more = viper::Chord {
                ctrl: c.ctrl || ctrl,
                shift: c.shift || shift,
                ..*c
            };
            if !plain.contains(&more) && !out.contains(&more) {
                out.push(more);
            }
        }
    }
    out
}

/// The action for `while_moving`.
pub const MENU_MOVING: &str = "menu_while_moving";

/// Everything the menu shows and changes, shared by the window and the in-game screen.
#[derive(Clone)]
pub struct Model {
    pub binds: KeyBindings,
    pub mouse: MouseConfig,
    pub flight: Flight,
    pub moves: FreeMove,
    pub status: Status,
    pub theme: usize,
    pub strokes: Strokes,
    pub menu_key: Combo,
    pub menu_text: String,
    /// The menu key picked here, for the settings file.
    pub picked_key: Option<Combo>,
    /// The menu key the framework listens for now.
    pub live_key: Combo,
    pub save_failed: bool,
}

impl Model {
    /// Takes over what the player changed in `from`.
    pub fn take(&mut self, from: &Model) {
        (self.binds, self.mouse, self.theme) = (from.binds, from.mouse, from.theme);
        (self.menu_key, self.picked_key) = (from.menu_key, from.picked_key);
        (self.strokes, self.flight, self.moves) = (from.strokes, from.flight, from.moves);
    }

    /// The presses that open the menu, so also close it.
    pub fn openers(&self) -> Vec<viper::Chord> {
        openers(self.menu_key, &self.menu_text)
    }

    /// Whether this key opens the menu, with `mods` held.
    pub fn opens(&self, vk: u8, mods: Combo) -> bool {
        self.openers().iter().any(|c| is_press(c, vk, mods))
    }

    /// Which of Ctrl, Shift and Alt belong to that press, not counting those that are only held as well.
    pub fn mods_of(&self, vk: u8, mods: Combo) -> Vec<Bind> {
        let all = self.openers();
        let of = |f: fn(&viper::Chord) -> bool| all.iter().any(|c| is_press(c, vk, mods) && f(c));
        [
            (Bind::Ctrl, of(|c| c.ctrl)),
            (Bind::Shift, of(|c| c.shift)),
            (Bind::LAlt, of(|c| c.alt)),
            (Bind::RAlt, of(|c| c.alt)),
        ]
        .into_iter()
        .filter_map(|(b, on)| on.then_some(b))
        .collect()
    }

    /// The same, but only as a combination: a key on its own can still be picked for something else.
    pub fn opens_as_combo(&self, b: Bind, mods: Combo) -> bool {
        is_combo(&self.openers(), b, mods)
    }

    pub fn keys(&mut self) -> Keys<'_> {
        Keys {
            binds: &mut self.binds,
            mouse: &mut self.mouse,
            flight: &mut self.flight,
            moves: &mut self.moves,
            status: self.status,
            save_failed: self.save_failed,
            theme: &mut self.theme,
            strokes: &mut self.strokes,
            menu_key: &mut self.menu_key,
            menu_text: &self.menu_text,
        }
    }
}

/// Applies and saves what the window changed. Runs as an action, on the game's thread.
pub fn save_window(g: &Game<'_>) {
    let Some(m) = SHARED.with(|s| s.clone()) else { return };
    let live = m.live_key;
    let mut k = KeysMenu::new(m, false);
    let changes = k.all_changes();
    k.save(g, changes);
    if let Some(key) = k.picked_key.filter(|&key| key != live && !k.save_failed) {
        listen_for(key);
    }
}

/// Has the framework read the menu's keys again, now that `key` is in the settings file.
fn listen_for(key: Combo) {
    SHARED.with(|s| {
        if let Some(m) = s {
            m.live_key = key;
        }
    });
    kbm::reload_keys_soon();
}

/// The settings file with `key` as the menu's key: its `[keys]` come last, with the menu's replaced.
fn with_menu_key(file: &str, key: &str) -> String {
    let mut out = String::new();
    let mut keys = String::new();
    let mut in_keys = false;
    for line in file.lines() {
        if line.trim_start().starts_with('[') {
            in_keys = line.trim().eq_ignore_ascii_case("[keys]");
            if in_keys {
                continue;
            }
        }
        let name = line.split('=').next().unwrap_or("").trim();
        if in_keys && (line.trim().is_empty() || name == "menu" || name == MENU_MOVING) {
            continue;
        }
        let to = if in_keys { &mut keys } else { &mut out };
        *to += line;
        to.push('\n');
    }
    let moving = viper_rt::keys::format_bindings(&while_moving(key));
    out + &format!("[keys]\n{keys}menu = \"{key}\"\n{MENU_MOVING} = \"{moving}\"\n")
}

pub struct KeysMenu {
    board: Board,
    /// Show the keyboard screen (off once its movie failed to load).
    screen: bool,
    theme: usize,
    strokes: Strokes,
    sent_theme: Option<usize>,
    menu_key: Combo,
    menu_text: String,
    /// The menu key picked here, for the settings file.
    picked_key: Option<Combo>,
    /// It isn't working yet: once the press is over, the framework reads its keys again.
    new_key: bool,
    movie: Option<viper::Movie>,
    waited: u32,
    /// What the movie shows.
    sent: String,
    sent_at: (f32, f32),
    /// The game's UI size the movie is fitted to.
    sent_size: (f32, f32),
    /// The key held last frame, to notice new presses.
    held: Option<Bind>,
    /// Ctrl, Shift or Alt, pressed and not let go yet.
    waiting: Option<Bind>,
    /// A press just changed a key: until it is over, it must not work the menu as well.
    settle: Option<u8>,
    binds: KeyBindings,
    mouse: MouseConfig,
    flight: Flight,
    moves: FreeMove,
    status: Status,
    press: Press,
    /// The action whose page is open.
    action: usize,
    note: String,
    save_failed: bool,
    drawn: u32,
    dirty: bool,
    /// This is the menu in the game, not a save for the window.
    screen_open: bool,
}

impl KeysMenu {
    pub fn new(m: Model, screen: bool) -> Self {
        Self {
            board: Board::new(),
            screen,
            theme: m.theme,
            strokes: m.strokes,
            sent_theme: None,
            menu_key: m.menu_key,
            menu_text: m.menu_text,
            picked_key: m.picked_key,
            new_key: false,
            movie: None,
            waited: 0,
            sent: String::new(),
            sent_at: (-1.0, -1.0),
            sent_size: (0.0, 0.0),
            held: None,
            waiting: None,
            settle: None,
            binds: m.binds,
            mouse: m.mouse,
            flight: m.flight,
            moves: m.moves,
            status: m.status,
            press: Press::Idle,
            action: 0,
            note: String::new(),
            save_failed: false,
            drawn: 0,
            dirty: false,
            screen_open: false,
        }
    }

    fn sharing(&self, i: usize) -> String {
        let names: Vec<&str> = (0..ACTIONS.len())
            .filter(|&j| clash(&self.binds, i, j))
            .map(|j| ACTIONS[j].name)
            .collect();
        if names.is_empty() {
            String::new()
        } else {
            format!("Same key as: {}", names.join(", "))
        }
    }

    fn group(group: u32) -> impl Iterator<Item = usize> {
        (0..ACTIONS.len()).filter(move |&i| ACTIONS[i].group == group)
    }

    fn action_row(&self, i: usize) -> Row {
        // An action row, though it opens a page: the menu draws "›" instead of a submenu's detail.
        Row::action(ACTIONS[i].name)
            .detail(shown((ACTIONS[i].get)(&self.binds)))
            .description(self.sharing(i))
    }

    fn rows(&self, page: u32) -> Vec<Row> {
        match page {
            P_MAIN => {
                let n = clashes(&self.binds).len();
                let mut rows = Vec::from([
                    Row::submenu("On foot"),
                    Row::submenu("Driving"),
                    Row::submenu("Flying"),
                    Row::submenu("Camera, phone, map"),
                    Row::submenu("Game menus"),
                    Row::submenu("Mouse"),
                    Row::action("Key clashes")
                        .detail(if n == 0 { "None".to_string() } else { n.to_string() })
                        .description("Keys that do two things at once."),
                    Row::submenu("Reset to GTA V"),
                ]);
                match self.status {
                    Status::Working => {}
                    Status::Failed => {
                        rows.push(Row::action("Keys not working").description("The mod couldn't hook this game version. Check the log."))
                    }
                }
                if self.save_failed {
                    rows.push(Row::action("Couldn't save").description("Your changes work until you quit the game."));
                }
                rows
            }
            P_MOUSE => {
                let mut rows: Vec<Row> = DIALS
                    .iter()
                    .map(|d| {
                        let v = ((d.get)(&self.mouse) * 100.0 + 0.5) as u32;
                        Row::action(d.name)
                            .detail(if v.is_multiple_of(100) {
                                format!("{}", v / 100)
                            } else {
                                format!("{}.{:02}", v / 100, v % 100)
                            })
                            .description(d.help)
                    })
                    .collect();
                rows.push(Row::toggle("Invert up and down", self.mouse.invert_y));
                rows.push(
                    Row::toggle("Scroll opens wheel", self.mouse.wheel_popup).description("Off: scrolling switches weapons, like GTA V."),
                );
                rows.push(Row::action("Reset mouse"));
                rows
            }
            P_CLASHES => {
                let c = clashes(&self.binds);
                if c.is_empty() {
                    return Vec::from([Row::action("No clashes")]);
                }
                c.iter()
                    .map(|&(i, j)| {
                        Row::action(ACTIONS[j].name)
                            .detail(shown((ACTIONS[j].get)(&self.binds)))
                            .description(format!("Same key as: {}. Pick this to change it.", ACTIONS[i].name))
                    })
                    .collect()
            }
            P_ACTION => Vec::from([
                Row::action("Press a new key")
                    .detail(shown((ACTIONS[self.action].get)(&self.binds)))
                    .description(self.sharing(self.action)),
                Row::action("Back to GTA V key").detail(shown((ACTIONS[self.action].get)(&gta_v()))),
                Row::action("No key"),
            ]),
            P_PRESS => Vec::from([Row::action(self.note.clone()).description("Esc cancels. Mouse buttons and scroll work too.")]),
            P_RESET => Vec::from([Row::action("No, keep my keys"), Row::action("Yes, reset every key")]),
            group => {
                let mut rows: Vec<Row> = Self::group(group).map(|i| self.action_row(i)).collect();
                if group == P_FLY {
                    rows.extend(
                        SWITCHES
                            .iter()
                            .map(|s| Row::toggle(s.name, s.is_on(self.flight)).description(s.help)),
                    );
                    rows.push(Row::action("Mouse speed").detail(self.flight.speed_name()));
                }
                if group == P_FOOT {
                    rows.extend(
                        free_move::SWITCHES
                            .iter()
                            .map(|s| Row::toggle(s.name, s.is_on(self.moves)).description(s.help)),
                    );
                }
                rows
            }
        }
    }

    fn page(&self, id: u32) -> Page {
        let title = match id {
            P_MAIN => "VI Keys",
            P_FOOT => "On foot",
            P_CAR => "Driving",
            P_FLY => "Flying",
            P_PHONE => "Camera, phone, map",
            P_MENUS => "Game menus",
            P_MOUSE => "Mouse",
            P_CLASHES => "Key clashes",
            P_RESET => "Reset every key?",
            _ => ACTIONS[self.action].name,
        };
        Page::new(id, title, self.rows(id))
    }

    fn assign(&mut self, i: usize, b: Bind) -> Vec<Change> {
        (ACTIONS[i].set)(&mut self.binds, b);
        self.dirty = true;
        Vec::from([(ACTIONS[i].key, save_name(b).to_string())])
    }

    fn mouse_changes(&self) -> Vec<Change> {
        let mut out: Vec<Change> = DIALS.iter().map(|d| (d.key, format!("{:.2}", (d.get)(&self.mouse)))).collect();
        out.push(("mouse_invert_y", self.mouse.invert_y.to_string()));
        out.push(("weapon_wheel_scroll", self.mouse.wheel_popup.to_string()));
        out
    }

    fn flight_changes(&self) -> Vec<Change> {
        let mut out: Vec<Change> = SWITCHES.iter().map(|s| (s.key, s.is_on(self.flight).to_string())).collect();
        out.push(("fly_mouse_speed", self.flight.speed_name().to_string()));
        out
    }

    fn moves_changes(&self) -> Vec<Change> {
        free_move::SWITCHES
            .iter()
            .map(|s| (s.key, s.is_on(self.moves).to_string()))
            .collect()
    }

    /// Handles a choice. Returns what to save.
    fn choose(&mut self, menu: &mut Menu, event: Event) -> Vec<Change> {
        let (page, row, on) = match event {
            Event::Selected { page, row } => (page, row, false),
            Event::Toggled { page, row, on } => (page, row, on),
            _ => return Vec::new(),
        };
        // A key being picked must not work the menu as well.
        if self.press != Press::Idle {
            return Vec::new();
        }
        match page {
            P_MAIN => {
                const NEXT: [u32; 8] = [P_FOOT, P_CAR, P_FLY, P_PHONE, P_MENUS, P_MOUSE, P_CLASHES, P_RESET];
                if let Some(&id) = NEXT.get(row) {
                    menu.push(self.page(id));
                }
            }
            P_CLASHES => {
                if let Some(&(_, j)) = clashes(&self.binds).get(row) {
                    self.action = j;
                    menu.push(self.page(P_ACTION));
                }
            }
            P_ACTION => {
                let i = self.action;
                match row {
                    0 => {
                        self.press = Press::LetGo(i);
                        self.note = "Press a key...".to_string();
                        menu.push(self.page(P_PRESS));
                    }
                    1 => return self.assign(i, (ACTIONS[i].get)(&gta_v())),
                    _ => return self.assign(i, Bind::None),
                }
            }
            P_RESET => {
                menu.input(Input::Back);
                if row == 1 {
                    self.binds = gta_v();
                    self.dirty = true;
                    return ACTIONS
                        .iter()
                        .map(|a| (a.key, save_name((a.get)(&self.binds)).to_string()))
                        .collect();
                }
            }
            P_MOUSE => {
                if let Some(d) = DIALS.get(row) {
                    let v = next_step(d.steps, (d.get)(&self.mouse));
                    (d.set)(&mut self.mouse, v);
                } else {
                    match row - DIALS.len() {
                        0 => self.mouse.invert_y = on,
                        1 => self.mouse.wheel_popup = on,
                        _ => {
                            self.mouse = MouseConfig {
                                enabled: self.mouse.enabled,
                                ..gta_v_mouse()
                            }
                        }
                    }
                }
                self.dirty = true;
                return self.mouse_changes();
            }
            P_FOOT | P_CAR | P_FLY | P_PHONE | P_MENUS => {
                if let Some(i) = Self::group(page).nth(row) {
                    self.action = i;
                    menu.push(self.page(P_ACTION));
                } else if page == P_FLY {
                    match SWITCHES.get(row - Self::group(page).count()) {
                        Some(s) => *(s.of)(&mut self.flight) = on,
                        None => self.flight.speed = (self.flight.speed + 1) % SPEEDS.len(),
                    }
                    self.dirty = true;
                    return self.flight_changes();
                } else if let Some(s) = free_move::SWITCHES.get(row - Self::group(page).count()) {
                    *(s.of)(&mut self.moves) = on;
                    self.dirty = true;
                    return self.moves_changes();
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// One frame of picking a key. `pressed` is the key held now, `wheel` the scrolling since the
    /// last frame. Returns what to save.
    fn step(&mut self, menu: &mut Menu, pressed: Option<Bind>, wheel: i32) -> Vec<Change> {
        let mut out = Vec::new();
        let on_page = menu.page().is_some_and(|p| p.id == P_PRESS);
        let alone = self.let_go_alone(pressed, matches!(self.press, Press::Listening(_)));
        match self.press {
            Press::Idle => {}
            Press::LetGo(i) => {
                if !on_page {
                    self.press = Press::Done(0);
                } else if pressed.is_none() {
                    self.press = Press::Listening(i);
                }
            }
            Press::Listening(i) => {
                let got = match wheel {
                    0 => pressed.filter(|&b| !is_mod(b) && !self.closes(b)).or(alone),
                    w if w > 0 => Some(Bind::WheelUp),
                    _ => Some(Bind::WheelDown),
                };
                match got {
                    // Esc cancels, except for the pause menu, whose key it is.
                    Some(Bind::Esc) if ACTIONS[i].key != "bind_pause" => {
                        self.note = "Cancelled".to_string();
                        self.press = Press::Done(0);
                    }
                    Some(b) => {
                        out = self.assign(i, b);
                        self.note = format!("Set to {}", shown(b));
                        self.press = Press::Done(0);
                    }
                    // Backed out with a controller.
                    None if !on_page => self.press = Press::Done(0),
                    None => {}
                }
                self.dirty = true;
            }
            Press::Done(n) => {
                if pressed.is_some() {
                    self.press = Press::Done(0);
                } else if n < QUIET {
                    self.press = Press::Done(n + 1);
                } else {
                    self.press = Press::Idle;
                    if on_page {
                        menu.input(Input::Back);
                    }
                }
            }
        }
        // The key being picked may also mean "back" in the menu (Backspace): put the page back
        // so the rest of that press can't walk further out.
        if matches!(self.press, Press::Done(_)) && !on_page && menu.page().is_some_and(|p| p.id != P_PRESS) {
            menu.push(self.page(P_PRESS));
        }
        // Pages going back shows an older page, with rows from before the change.
        let id = menu.page().map_or(0, |p| p.id);
        if id != 0 && (self.dirty || id != self.drawn) {
            let rows = self.rows(id);
            if let Some(p) = menu.page_mut() {
                p.set_rows(rows);
            }
            self.drawn = id;
            self.dirty = false;
        }
        out
    }

    fn save(&mut self, g: &Game<'_>, changes: Vec<Change>) {
        if changes.is_empty() {
            return;
        }
        self.dirty = true;
        kbm::set_active_bindings(self.binds);
        kbm::apply_mouse(&self.mouse);
        kbm::apply_flight(&self.flight);
        free_move::apply(&self.moves);
        let s = g.settings();
        let mut ok = changes.iter().all(|(k, v)| s.set(k, v).is_ok()) && s.save().is_ok();
        // The framework's settings write only `[mod]`, but it reads `[keys]` from the same file.
        if let Some(name) = self.picked_key.and_then(|c| c.saved()) {
            const FILE: &str = "settings.toml";
            ok = ok
                && g.read_mod_text(FILE)
                    .is_ok_and(|t| g.write_mod_file(FILE, with_menu_key(&t, &name).as_bytes()).is_ok());
        }
        if !ok {
            viper::log!("keys menu      couldn't save {} setting(s)", changes.len());
        }
        self.save_failed = !ok;
        self.dirty = true;
        SHARED.with(|s| {
            // The window may have changed more meanwhile: then its own save follows.
            if let Some(m) = s {
                m.save_failed = !ok;
                if self.screen_open {
                    (m.binds, m.mouse, m.theme) = (self.binds, self.mouse, self.theme);
                    (m.menu_key, m.picked_key) = (self.menu_key, self.picked_key);
                    (m.strokes, m.flight, m.moves) = (self.strokes, self.flight, self.moves);
                    crate::window::set_strokes(m.strokes.on);
                }
            }
        });
    }
}

fn key_down() -> Option<Bind> {
    viper::host::focused_window()?;
    PRESSABLE
        .iter()
        .copied()
        .find(|b| b.vks().iter().any(|&vk| viper::host::async_key_down(i32::from(vk))))
}

/// Ctrl, Shift and Alt are held, not pressed, while the menu's keys are picked.
pub fn is_mod(b: Bind) -> bool {
    matches!(b, Bind::Ctrl | Bind::Shift | Bind::LAlt | Bind::RAlt)
}

/// The held Ctrl, Shift and Alt, and another key that is down (or none).
fn combo_down() -> Combo {
    let down = |b: Bind| b.vks().iter().any(|&vk| viper::host::async_key_down(i32::from(vk)));
    if viper::host::focused_window().is_none() {
        return Combo::plain(Bind::None);
    }
    Combo {
        ctrl: down(Bind::Ctrl),
        shift: down(Bind::Shift),
        alt: down(Bind::LAlt) || down(Bind::RAlt),
        key: PRESSABLE.iter().copied().find(|&b| !is_mod(b) && down(b)).unwrap_or(Bind::None),
    }
}

/// Keys that move around the screen, so pressing them doesn't look them up.
fn moves(b: Bind) -> bool {
    use Bind::*;
    matches!(
        b,
        Up | Down
            | Left
            | Right
            | Enter
            | Esc
            | Backspace
            | PageUp
            | PageDown
            | Numpad0
            | Numpad2
            | Numpad4
            | Numpad5
            | Numpad6
            | Numpad8
            | Lmb
    )
}

/// The keyboard screen.
impl KeysMenu {
    fn board_page(id: u32) -> Page {
        let mut p = Page::new(id, "VI Keys", (0..=MIDDLE * 2).map(|_| Row::action("")).collect()).drawn_by_mod();
        p.select(MIDDLE);
        p
    }

    /// The key that is down, for the screen as it is now.
    fn read_keys(&mut self) -> Option<Bind> {
        self.hold(combo_down(), key_down())
    }

    /// `any` is the key that is down, also if it is Ctrl, Shift or Alt.
    fn hold(&mut self, c: Combo, any: Option<Bind>) -> Option<Bind> {
        self.board.mods = c;
        if self.board.mode == Mode::MenuKey {
            return (c.key != Bind::None).then_some(c.key);
        }
        any
    }

    /// Ctrl, Shift or Alt, once it is let go without another key in between. `new`: `down` wasn't yet.
    fn let_go_alone(&mut self, down: Option<Bind>, new: bool) -> Option<Bind> {
        let was = self.waiting.take();
        match down {
            Some(b) if is_mod(b) && (new || was.is_some()) => {
                self.waiting = down;
                None
            }
            Some(_) => None,
            None => was,
        }
    }

    /// The combination that closes the menu isn't a new key for the action being changed.
    fn closes(&self, b: Bind) -> bool {
        is_combo(&openers(self.menu_key, &self.menu_text), b, self.board.mods)
    }

    fn on_board<R>(&mut self, f: impl FnOnce(&mut Board, &mut Keys<'_>) -> R) -> R {
        let (status, save_failed) = (self.status, self.save_failed);
        let before = self.menu_key;
        let mut keys = Keys {
            binds: &mut self.binds,
            mouse: &mut self.mouse,
            flight: &mut self.flight,
            moves: &mut self.moves,
            status,
            save_failed,
            theme: &mut self.theme,
            strokes: &mut self.strokes,
            menu_key: &mut self.menu_key,
            menu_text: &self.menu_text,
        };
        let out = f(&mut self.board, &mut keys);
        if self.menu_key != before {
            self.picked_key = Some(self.menu_key);
            self.new_key = true;
        }
        out
    }

    /// Follows up on a click: keeps the page stack in step (so Back leaves changing a key before
    /// it leaves the menu) and returns whether there is something to save.
    fn after(&mut self, menu: &mut Menu, then: Then) -> bool {
        if then == Then::Close {
            menu.input(Input::Back);
            menu.close();
            return false;
        }
        let deep = menu.page().is_some_and(|p| p.id == P_BOARD_SUB);
        let want = self.board.mode != Mode::Normal || self.settle.is_some();
        if want && !deep {
            menu.push(Self::board_page(P_BOARD_SUB));
        } else if !want && deep {
            menu.open(Self::board_page(P_BOARD));
        }
        then == Then::Changed
    }

    /// Gives the action being changed the key `b`, pressed on the keyboard.
    fn pressed_for(&mut self, menu: &mut Menu, b: Bind) -> bool {
        self.settle = Some(0);
        let then = self.on_board(|board, k| board.give(k, b));
        self.after(menu, then)
    }

    /// Whether `b` can be the new key of the action being changed. Esc cancels, except for the
    /// pause menu, whose key it is; a left click clicks (the drawn button gives that key).
    fn takes(&self, b: Bind) -> bool {
        match self.board.mode {
            // Ctrl, Shift and Alt are taken when they are let go (`board_step`).
            Mode::Listening(i) => b != Bind::Lmb && (b != Bind::Esc || ACTIONS[i].key == "bind_pause") && !is_mod(b) && !self.closes(b),
            // The wheel and mouse buttons can't open a menu; clicks still click.
            Mode::MenuKey => !matches!(
                b,
                Bind::Esc | Bind::Lmb | Bind::Rmb | Bind::Mmb | Bind::XButton1 | Bind::XButton2 | Bind::WheelUp | Bind::WheelDown
            ),
            _ => false,
        }
    }

    /// An arrow, Enter or Back, from the keyboard or a controller. `down` is the key held now.
    fn board_event(&mut self, menu: &mut Menu, event: Event, down: Option<Bind>) -> bool {
        if let Some(p) = menu.page_mut() {
            p.select(MIDDLE);
        }
        let back = matches!(event, Event::Left { .. });
        // This press is dealt with here: the next frame must not take it for a new one.
        if down.is_some() {
            self.held = down;
        }
        if self.settle.is_some() {
            return back && self.after(menu, Then::Nothing);
        }
        if let Some(b) = down.filter(|&b| self.takes(b)) {
            return self.pressed_for(menu, b);
        }
        // Some launchers turn letter keys into controller buttons: those aren't moves.
        if !back && down.is_some_and(|b| !moves(b)) {
            return false;
        }
        let then = match event {
            Event::Moved { row, .. } => {
                let dy = if row < MIDDLE { -1.0 } else { 1.0 };
                self.on_board(|b, k| b.go(k, 0.0, dy));
                Then::Nothing
            }
            Event::Side { right, .. } => {
                self.on_board(|b, k| b.go(k, if right { 1.0 } else { -1.0 }, 0.0));
                Then::Nothing
            }
            Event::Selected { .. } if down != Some(Bind::Lmb) => self.on_board(|b, k| b.enter(k)),
            Event::Left { .. } => {
                self.board.cancel();
                Then::Nothing
            }
            _ => Then::Nothing,
        };
        self.after(menu, then)
    }

    /// One frame: the pointer, clicks and key presses.
    fn board_step(&mut self, menu: &mut Menu, down: Option<Bind>, wheel: i32, (dx, dy): (i32, i32)) -> bool {
        self.on_board(|b, k| b.point(k, dx, dy));
        let new = down.filter(|_| down != self.held);
        let alone = self.let_go_alone(down, new.is_some());
        let dragged = down == Some(Bind::Lmb) && new.is_none();
        if down != Some(Bind::Lmb) {
            self.board.let_go();
        }
        self.held = down;
        if let Some(n) = self.settle {
            self.settle = match down {
                Some(_) => Some(0),
                None if n < QUIET => Some(n + 1),
                None => None,
            };
            return self.after(menu, Then::Nothing);
        }
        if dragged && self.on_board(|b, k| b.drag(k)) == Then::Changed {
            return true;
        }
        let turned = match wheel {
            0 => None,
            w if w > 0 => Some(Bind::WheelUp),
            _ => Some(Bind::WheelDown),
        };
        if let (Some(b), Mode::Listening(_)) = (alone, self.board.mode) {
            return self.pressed_for(menu, b);
        }
        match new.or(turned) {
            Some(b) if self.takes(b) => self.pressed_for(menu, b),
            Some(Bind::Lmb) => {
                let then = self.on_board(|b, k| b.click(k));
                self.after(menu, then)
            }
            Some(b) if !moves(b) => {
                self.board.look_at(b);
                false
            }
            _ => false,
        }
    }

    /// Keeps the movie up to date. `false`: it can't be shown.
    fn draw_board(&mut self, g: &Game<'_>) -> bool {
        if self.movie.is_none() {
            match g.load_movie(MOVIE) {
                Ok(m) => self.movie = Some(m),
                Err(e) => {
                    viper::log!("keys menu      keyboard screen not loaded: {e}");
                    return false;
                }
            }
        }
        let Some(movie) = &mut self.movie else { return false };
        if !movie.is_shown() {
            if let Err(e) = movie.show(g) {
                self.waited += 1;
                if self.waited > LOAD_FRAMES {
                    viper::log!("keys menu      keyboard screen not shown: {e}");
                    return false;
                }
                return true;
            }
        }
        let keys = Keys {
            binds: &mut self.binds,
            mouse: &mut self.mouse,
            flight: &mut self.flight,
            moves: &mut self.moves,
            status: self.status,
            save_failed: self.save_failed,
            theme: &mut self.theme,
            strokes: &mut self.strokes,
            menu_key: &mut self.menu_key,
            menu_text: &self.menu_text,
        };
        let spec = self.board.spec(&keys);
        let at = (self.board.x, self.board.y);
        let pointer = self.status == Status::Working && keys.mouse.enabled;
        let mut ok = true;
        // The game's movies are as big as its UI: 3840x2160 or 3440x1440, not always 1920x1080.
        // SAFETY: menu ticks run on VIper's home thread, in the hook.
        let size = unsafe { viper_rt::ui::ui_size() }.unwrap_or((1920.0, 1080.0));
        if size != self.sent_size {
            if movie
                .call(
                    g,
                    "root.kb_fit",
                    &[viper::MovieArg::Num(f64::from(size.0)), viper::MovieArg::Num(f64::from(size.1))],
                )
                .is_ok()
            {
                viper::log!("keys menu      keyboard screen fitted to {}x{}", size.0, size.1);
                self.sent_size = size;
            } else {
                ok = false;
            }
        }
        if self.sent_theme != Some(*keys.theme) {
            if movie
                .call(g, "root.kb_theme", &[viper::MovieArg::Str(&theme_spec(*keys.theme))])
                .is_ok()
            {
                self.sent_theme = Some(*keys.theme);
            } else {
                ok = false;
            }
        }
        if at != self.sent_at {
            let args = [
                viper::MovieArg::Num(f64::from(at.0)),
                viper::MovieArg::Num(f64::from(at.1)),
                viper::MovieArg::Bool(pointer),
            ];
            ok &= movie.call(g, "root.kb_pointer", &args).is_ok();
        }
        if self.sent.is_empty() {
            ok &= movie.call(g, "root.kb_show", &[viper::MovieArg::Bool(true)]).is_ok();
        }
        if spec != self.sent {
            ok &= movie.call(g, "root.kb_set", &[viper::MovieArg::Str(&spec)]).is_ok();
        }
        if ok {
            self.sent = spec;
            self.sent_at = at;
            self.waited = 0;
        } else {
            self.waited += 1;
        }
        self.waited <= LOAD_FRAMES
    }

    /// Every key and mouse setting, after a change on the screen.
    fn all_changes(&self) -> Vec<Change> {
        let mut out = self.mouse_changes();
        out.extend(self.flight_changes());
        out.extend(self.moves_changes());
        out.push(("theme", THEMES[self.theme].name.to_string()));
        out.push(("keystrokes", if self.strokes.on { "on" } else { "off" }.to_string()));
        out.push(("keystrokes_size", self.strokes.size_name().to_string()));
        out.push(("keystrokes_corner", self.strokes.corner_name().to_string()));
        out.extend(ACTIONS.iter().map(|a| (a.key, save_name((a.get)(&self.binds)).to_string())));
        out
    }
}

fn on_board_page(menu: &Menu) -> bool {
    menu.page().is_some_and(|p| p.id == P_BOARD || p.id == P_BOARD_SUB)
}

impl MenuHandler for KeysMenu {
    fn open(&mut self, _: &Game<'_>) -> viper::Result<Page> {
        if let Some(m) = SHARED.with(|s| s.clone()) {
            (self.binds, self.mouse, self.theme, self.menu_key) = (m.binds, m.mouse, m.theme, m.menu_key);
            (self.picked_key, self.save_failed) = (m.picked_key, m.save_failed);
            (self.strokes, self.flight, self.moves) = (m.strokes, m.flight, m.moves);
        }
        self.screen_open = true;
        self.press = Press::Idle;
        self.settle = None;
        self.waiting = None;
        self.held = key_down();
        self.drawn = 0;
        self.waited = 0;
        self.sent.clear();
        self.sent_at = (-1.0, -1.0);
        self.board.reopen();
        kbm::set_own_menu(true);
        Ok(if self.screen {
            Self::board_page(P_BOARD)
        } else {
            self.page(P_MAIN)
        })
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> viper::Result<()> {
        if on_board_page(menu) {
            let down = self.read_keys();
            if self.board_event(menu, event, down) {
                let changes = self.all_changes();
                self.save(g, changes);
            }
        } else {
            let changes = self.choose(menu, event);
            self.save(g, changes);
        }
        Ok(())
    }

    fn tick(&mut self, g: &Game<'_>, menu: &mut Menu) {
        let wheel = kbm::take_menu_wheel();
        let moved = kbm::take_menu_mouse();
        if on_board_page(menu) {
            let down = self.read_keys();
            if self.board_step(menu, down, wheel, moved) {
                let changes = self.all_changes();
                self.save(g, changes);
            }
            // Not while the key is still down: the framework would take it for a press and close the menu.
            if self.new_key && self.settle.is_none() && !self.save_failed && self.held.is_none() {
                self.new_key = false;
                listen_for(self.menu_key);
            }
            if menu.is_open() && !self.draw_board(g) {
                self.screen = false;
                menu.open(self.page(P_MAIN));
            }
            return;
        }
        let pressed = if self.press == Press::Idle { None } else { self.read_keys() };
        let changes = self.step(menu, pressed, wheel);
        self.save(g, changes);
    }

    fn closed(&mut self, g: &Game<'_>) {
        if core::mem::take(&mut self.new_key) && !self.save_failed {
            listen_for(self.menu_key);
        }
        self.press = Press::Idle;
        kbm::set_own_menu(false);
        if let Some(m) = &self.movie {
            // It fades out by itself and then draws nothing.
            let _ = m.call(g, "root.kb_show", &[viper::MovieArg::Bool(false)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Act;

    fn start() -> (KeysMenu, Menu) {
        let k = KeysMenu::new(
            Model {
                binds: gta_v(),
                mouse: gta_v_mouse(),
                flight: Flight::default(),
                moves: FreeMove::default(),
                status: Status::Working,
                theme: 0,
                strokes: Strokes::OFF,
                menu_key: MENU_KEY,
                menu_text: MENU_KEY_TEXT.into(),
                picked_key: None,
                live_key: MENU_KEY,
                save_failed: false,
            },
            true,
        );
        let mut m = Menu::new();
        m.open(k.page(P_MAIN));
        (k, m)
    }
    fn input(k: &mut KeysMenu, m: &mut Menu, i: Input) -> Vec<Change> {
        m.input(i).map(|e| k.choose(m, e)).unwrap_or_default()
    }
    fn idle(k: &mut KeysMenu, m: &mut Menu, ticks: usize) {
        for _ in 0..ticks {
            assert!(k.step(m, None, 0).is_empty());
        }
    }
    /// Opens On foot > `action` > Press a new key, with Enter still held for a moment.
    fn listen(k: &mut KeysMenu, m: &mut Menu, group_row: usize, action: &str) {
        m.page_mut().unwrap().select(group_row);
        input(k, m, Input::Select);
        let row = m.page().unwrap().rows.iter().position(|r| r.label == action).unwrap();
        m.page_mut().unwrap().select(row);
        input(k, m, Input::Select);
        assert_eq!(m.page().unwrap().title, action);
        input(k, m, Input::Select);
        assert!(
            k.step(m, Some(Bind::Enter), 0).is_empty(),
            "the Enter that opened the page isn't the pick"
        );
        idle(k, m, 1);
        assert_eq!(k.press, Press::Listening(k.action));
    }

    #[test]
    fn picking_a_key_changes_and_saves_it() {
        let (mut k, mut m) = start();
        listen(&mut k, &mut m, 0, "Crouch");
        assert_eq!(k.step(&mut m, Some(Bind::J), 0), [("bind_crouch", "J".to_string())]);
        assert_eq!(k.binds.crouch, Bind::J);
        assert_eq!(m.page().unwrap().rows[0].label, "Set to J");
        idle(&mut k, &mut m, 12);
        assert_eq!((k.press, m.page().unwrap().id), (Press::Idle, P_ACTION));
        assert_eq!(m.page().unwrap().rows[0].detail, "J");
        input(&mut k, &mut m, Input::Back);
        idle(&mut k, &mut m, 1);
        assert_eq!(m.page().unwrap().rows[6].detail, "J", "the list behind it is updated too");
    }

    #[test]
    fn keys_that_work_the_menu_can_be_picked() {
        // The menu sees Backspace as "back" and Enter as "select" in the same frame, or later.
        for (key, inp) in [
            (Bind::Backspace, Input::Erase),
            (Bind::Enter, Input::Select),
            (Bind::Numpad0, Input::Back),
            (Bind::Up, Input::Up),
        ] {
            for late in [false, true] {
                let (mut k, mut m) = start();
                listen(&mut k, &mut m, 0, "Jump");
                if !late {
                    input(&mut k, &mut m, inp);
                }
                assert_eq!(k.step(&mut m, Some(key), 0).len(), 1, "{key:?}");
                if late {
                    input(&mut k, &mut m, inp);
                }
                idle(&mut k, &mut m, 14);
                assert_eq!(
                    (k.binds.jump, m.page().unwrap().id, k.press),
                    (key, P_ACTION, Press::Idle),
                    "{key:?} late={late}"
                );
            }
        }
    }

    #[test]
    fn esc_cancels_but_can_be_the_pause_key() {
        let (mut k, mut m) = start();
        listen(&mut k, &mut m, 0, "Jump");
        input(&mut k, &mut m, Input::Back);
        assert!(k.step(&mut m, Some(Bind::Esc), 0).is_empty());
        idle(&mut k, &mut m, 14);
        assert_eq!((k.binds.jump, m.page().unwrap().id), (Bind::Space, P_ACTION));
        let (mut k, mut m) = start();
        k.binds.pause = Bind::P;
        listen(&mut k, &mut m, 3, "Pause menu");
        assert_eq!(k.step(&mut m, Some(Bind::Esc), 0), [("bind_pause", "Esc".to_string())]);
    }

    #[test]
    fn scroll_and_controller_back() {
        let (mut k, mut m) = start();
        listen(&mut k, &mut m, 0, "Next gun, zoom in");
        assert_eq!(k.step(&mut m, None, -1), [("bind_sniper_zoom_in", "WheelDown".to_string())]);
        let (mut k, mut m) = start();
        listen(&mut k, &mut m, 0, "Jump");
        input(&mut k, &mut m, Input::Back);
        idle(&mut k, &mut m, 14);
        assert_eq!((k.binds, k.press, m.page().unwrap().id), (gta_v(), Press::Idle, P_ACTION));
    }

    #[test]
    fn clashes_and_reset() {
        let (mut k, mut m) = start();
        assert!(clashes(&k.binds).is_empty(), "the GTA V layout has none");
        assert!(clashes(&KeyBindings::for_layout(Layout::Default)).is_empty());
        k.assign(ACTIONS.iter().position(|a| a.name == "Crouch").unwrap(), Bind::Tab);
        assert_eq!(clashes(&k.binds).len(), 1);
        k.step(&mut m, None, 0);
        assert_eq!(m.page().unwrap().rows[6].detail, "1");
        m.page_mut().unwrap().select(7);
        input(&mut k, &mut m, Input::Select);
        assert!(input(&mut k, &mut m, Input::Select).is_empty(), "the first choice is no");
        assert_ne!(k.binds, gta_v());
        input(&mut k, &mut m, Input::Select);
        m.page_mut().unwrap().select(1);
        assert_eq!(input(&mut k, &mut m, Input::Select).len(), ACTIONS.len());
        assert_eq!((k.binds, m.page().unwrap().id), (gta_v(), P_MAIN));
    }

    #[test]
    fn flying_page() {
        let (mut k, mut m) = start();
        listen(&mut k, &mut m, 2, "Landing gear");
        assert_eq!(k.step(&mut m, Some(Bind::J), 0), [("bind_fly_gear", "J".to_string())]);
        let (mut k, mut m) = start();
        m.page_mut().unwrap().select(2);
        input(&mut k, &mut m, Input::Select);
        let first = KeysMenu::group(P_FLY).count();
        for (i, s) in SWITCHES.iter().enumerate() {
            assert_eq!(m.page().unwrap().rows[first + i].label, s.name);
            m.page_mut().unwrap().select(first + i);
            let on = !s.is_on(k.flight);
            assert!(
                input(&mut k, &mut m, Input::Select).contains(&(s.key, on.to_string())),
                "{}",
                s.name
            );
            assert_eq!(s.is_on(k.flight), on);
        }
        m.page_mut().unwrap().select(first + SWITCHES.len());
        assert!(input(&mut k, &mut m, Input::Select).contains(&("fly_mouse_speed", "Fast".to_string())));
        k.step(&mut m, None, 0);
        assert_eq!(m.page().unwrap().rows[first + SWITCHES.len()].detail, "Fast");
        let all = k.all_changes();
        for s in &SWITCHES {
            assert!(all.contains(&(s.key, s.is_on(k.flight).to_string())));
        }
    }

    #[test]
    fn sprint_and_jump_on_the_foot_page() {
        let (mut k, mut m) = start();
        m.page_mut().unwrap().select(0);
        input(&mut k, &mut m, Input::Select);
        let first = KeysMenu::group(P_FOOT).count();
        assert_eq!(m.page().unwrap().rows.len(), first + free_move::SWITCHES.len());
        for (i, s) in free_move::SWITCHES.iter().enumerate() {
            assert_eq!(m.page().unwrap().rows[first + i].label, s.name);
            m.page_mut().unwrap().select(first + i);
            let on = !s.is_on(k.moves);
            assert!(input(&mut k, &mut m, Input::Select).contains(&(s.key, on.to_string())));
            assert_eq!(s.is_on(k.moves), on);
        }
        assert_eq!(k.moves, FreeMove { on: false, missions: true });
        let all = k.all_changes();
        for change in [("free_move", "false".to_string()), ("free_move_missions", "true".to_string())] {
            assert_eq!(all.iter().filter(|c| **c == change).count(), 1);
        }
    }

    #[test]
    fn mouse_page() {
        let (mut k, mut m) = start();
        m.page_mut().unwrap().select(5);
        input(&mut k, &mut m, Input::Select);
        let c = input(&mut k, &mut m, Input::Select);
        assert!(c.contains(&("mouse_sensitivity", "1.25".to_string())), "{c:?}");
        k.step(&mut m, None, 0);
        assert_eq!(m.page().unwrap().rows[0].detail, "1.25");
        assert_eq!(next_step(DIALS[0].steps, 4.0), 0.25, "wraps");
        for d in DIALS {
            assert!(d.steps.contains(&(d.get)(&gta_v_mouse())), "{}", d.key);
        }
        m.page_mut().unwrap().select(DIALS.len());
        input(&mut k, &mut m, Input::Select);
        assert!(k.mouse.invert_y);
        m.page_mut().unwrap().select(DIALS.len() + 2);
        input(&mut k, &mut m, Input::Select);
        assert_eq!(k.mouse, gta_v_mouse());
    }

    #[test]
    fn saved_names_load_back() {
        for &b in PRESSABLE.iter().chain(&[Bind::None, Bind::WheelUp, Bind::WheelDown]) {
            assert_eq!(Bind::parse(save_name(b)), Some(b));
        }
        assert_eq!(ACTIONS.len(), 74);
        for a in ACTIONS {
            let mut b = gta_v();
            b.apply_settings(|k| (k == a.key).then_some("F9"));
            assert_eq!((a.get)(&b), Bind::F9, "{} is the setting the mod reads", a.key);
            (a.set)(&mut b, (a.get)(&gta_v()));
            assert_eq!(b, gta_v(), "{} changes only itself", a.key);
        }
    }

    /// The built-in keys are the ones in the v1.1 settings file, which has the old names of those for flying.
    #[test]
    fn same_keys_as_the_settings_file() {
        let text = std::fs::read_to_string("tests/data/gta_v_keys.toml").unwrap();
        let get = |key: &str| {
            text.lines()
                .filter(|l| !l.starts_with('#'))
                .filter_map(|l| l.split_once('='))
                .find(|(k, _)| k.trim() == key)
                .map(|(_, v)| v.split('#').next().unwrap().trim().trim_matches('"'))
        };
        let mut b = KeyBindings::for_layout(Layout::Default);
        b.apply_settings(get);
        assert_eq!(b, gta_v());
    }

    #[test]
    fn everything_can_be_drawn() {
        let mut k = start().0;
        k.status = Status::Failed;
        k.save_failed = true;
        for id in 1..=11 {
            let p = k.page(id);
            assert!(!p.rows.is_empty() || id == P_PRESS);
            for r in &p.rows {
                assert!(
                    r.detail.is_empty() || r.kind != viper::menu::RowKind::Submenu,
                    "{}: detail not drawn",
                    r.label
                );
                assert!([&r.label, &r.detail, &r.description, &p.title]
                    .into_iter()
                    .all(|t| viper::menu::drawable(t)));
            }
        }
    }

    fn board() -> (KeysMenu, Menu) {
        let (k, mut m) = start();
        m.open(KeysMenu::board_page(P_BOARD));
        (k, m)
    }
    /// What the game does with a menu key: the page takes it first, then the mod hears of it.
    fn press_key(k: &mut KeysMenu, m: &mut Menu, i: Input, down: Option<Bind>) -> bool {
        m.input(i).is_some_and(|e| on_board_page(m) && k.board_event(m, e, down))
    }
    fn frames(k: &mut KeysMenu, m: &mut Menu, n: usize) {
        for _ in 0..n {
            assert!(!k.board_step(m, None, 0, (0, 0)));
        }
    }

    #[test]
    fn board_presses_look_keys_up() {
        let (mut k, mut m) = board();
        k.board_step(&mut m, Some(Bind::Q), 0, (0, 0));
        assert_eq!(k.board.picked, Some(Bind::Q));
        k.board_step(&mut m, None, 0, (0, 0));
        press_key(&mut k, &mut m, Input::Right, Some(Bind::Right));
        k.board_step(&mut m, Some(Bind::Right), 0, (0, 0));
        assert_eq!(
            (k.board.focus, k.board.picked),
            (Act::Key(Bind::W), Some(Bind::Q)),
            "arrows only move"
        );
        press_key(&mut k, &mut m, Input::Select, None);
        assert_eq!(k.board.picked, Some(Bind::W), "a controller's A picks");
        press_key(&mut k, &mut m, Input::Down, Some(Bind::S));
        assert_eq!(k.board.focus, Act::Key(Bind::W), "S made into a stick push isn't a move");
        press_key(&mut k, &mut m, Input::Back, Some(Bind::Esc));
        assert!(!m.is_open(), "Back on the keyboard closes the menu");
    }

    #[test]
    fn board_takes_any_key_as_the_new_one() {
        let jump = ACTIONS.iter().position(|a| a.name == "Jump").unwrap();
        for (key, inp) in [
            (Bind::J, None),
            (Bind::Rmb, None),
            (Bind::Backspace, Some(Input::Erase)),
            (Bind::Enter, Some(Input::Select)),
            (Bind::Up, Some(Input::Up)),
            (Bind::Left, Some(Input::Left)),
            (Bind::Numpad0, Some(Input::Back)),
        ] {
            // The menu may see the press before the mod does, or a frame later.
            for late in [false, true] {
                let (mut k, mut m) = board();
                k.board.picked = Some(Bind::Space);
                k.board.focus = Act::Change(jump);
                press_key(&mut k, &mut m, Input::Select, Some(Bind::Enter));
                k.board_step(&mut m, Some(Bind::Enter), 0, (0, 0));
                assert_eq!(
                    (k.board.mode, m.page().unwrap().id),
                    (Mode::Listening(jump), P_BOARD_SUB),
                    "the Enter that opened it isn't it"
                );
                frames(&mut k, &mut m, 1);
                let mut saved = 0;
                if let (false, Some(i)) = (late, inp) {
                    saved += u32::from(press_key(&mut k, &mut m, i, Some(key)));
                }
                saved += u32::from(k.board_step(&mut m, Some(key), 0, (0, 0)));
                if let (true, Some(i)) = (late, inp) {
                    saved += u32::from(press_key(&mut k, &mut m, i, Some(key)));
                }
                frames(&mut k, &mut m, 12);
                assert_eq!(
                    (saved, k.binds.jump, k.board.mode, k.settle),
                    (1, key, Mode::Normal, None),
                    "{key:?} late={late}"
                );
                assert_eq!(m.page().unwrap().id, P_BOARD);
                press_key(&mut k, &mut m, Input::Back, None);
                assert!(!m.is_open(), "one Back closes it");
            }
        }
    }

    #[test]
    fn menu_key_names_and_file() {
        for &b in PRESSABLE {
            if let Some(n) = menu_key_name(b) {
                assert_eq!(Combo::parse(n), Combo::plain(b), "{n}");
            }
        }
        for text in ["Ctrl+F5", "Shift+K", "Ctrl+Shift+Alt+Grave", "Insert"] {
            let c = Combo::parse(text);
            let saved = c.saved().unwrap();
            assert_eq!(
                saved.parse::<viper::Chord>().unwrap(),
                text.parse::<viper::Chord>().unwrap(),
                "{text}"
            );
            assert_eq!(Combo::parse(&saved), c);
        }
        assert_eq!(
            Combo::parse("ctrl+f5"),
            Combo {
                ctrl: true,
                ..Combo::plain(Bind::F5)
            }
        );
        for text in ["none", "F4, M", "Ctrl"] {
            assert_eq!(Combo::parse(text).key, Bind::None, "{text}");
        }
        assert_eq!(Combo::parse(MENU_KEY_TEXT), MENU_KEY);
        assert_eq!(MENU_KEY.saved().as_deref(), Some(MENU_KEY_TEXT));
        assert_eq!(menu_key_name(Bind::Shift), None);
        let once = with_menu_key("# note\n[mod]\ntheme = \"Vice\"\n", "F7");
        assert_eq!(
            once,
            "# note\n[mod]\ntheme = \"Vice\"\n[keys]\nmenu = \"F7\"\nmenu_while_moving = \"Shift+F7, Ctrl+F7, Ctrl+Shift+F7\"\n"
        );
        assert_eq!(with_menu_key(&once, "F7"), once, "written again, it stays the same");
        // Other keys the player set there stay.
        let again = with_menu_key("[keys]\nmenu = \"F7\"\ningame_menu = \"F9\"\n\n[mod]\na = \"1\"\n", "Ctrl+K");
        assert_eq!(
            again,
            "[mod]\na = \"1\"\n[keys]\ningame_menu = \"F9\"\nmenu = \"Ctrl+K\"\nmenu_while_moving = \"Ctrl+Shift+K\"\n"
        );
        assert!(while_moving("none").is_empty());
        // The framework reads it back, and keeps it when it writes the file itself later on.
        let (c, bad) = viper_rt::config::Config::parse(&once);
        assert!(bad.is_empty());
        let (c, _) = viper_rt::config::Config::parse(&c.to_toml());
        assert_eq!((c.get("keys.menu"), c.get("mod.theme")), (Some("F7"), Some("Vice")));
    }

    #[test]
    fn board_changes_the_menu_key() {
        let (mut k, mut m) = board();
        k.board.focus = Act::MenuKey;
        k.on_board(|b, k| b.act(k, Act::MenuKey));
        k.after(&mut m, Then::Nothing);
        // Backspace is refused and the screen keeps waiting; Back then only cancels.
        assert!(!press_key(&mut k, &mut m, Input::Erase, Some(Bind::Backspace)));
        frames(&mut k, &mut m, 12);
        assert_eq!(
            (k.board.mode, k.menu_key, m.page().unwrap().id),
            (Mode::MenuKey, MENU_KEY, P_BOARD_SUB)
        );
        assert!(!k.board_step(&mut m, None, 1, (0, 0)), "the wheel isn't a key");
        assert!(k.board_step(&mut m, Some(Bind::F7), 0, (0, 0)));
        assert!(k.new_key && k.settle.is_some(), "not read again while F7 is down");
        frames(&mut k, &mut m, 12);
        assert_eq!(
            (k.menu_key, k.picked_key, k.settle, m.page().unwrap().id),
            (Combo::plain(Bind::F7), Some(Combo::plain(Bind::F7)), None, P_BOARD)
        );
        assert!(k.all_changes().contains(&("theme", "Black".to_string())));
        // Ctrl alone waits for more; with K it is the combination, and Ctrl let go last still counts as held.
        k.on_board(|b, k| b.act(k, Act::MenuKey));
        k.after(&mut m, Then::Nothing);
        let ctrl = Combo {
            ctrl: true,
            ..Combo::plain(Bind::None)
        };
        for _ in 0..5 {
            let down = k.hold(ctrl, Some(Bind::Ctrl));
            assert!(!k.board_step(&mut m, down, 0, (0, 0)));
        }
        assert_eq!(k.board.mode, Mode::MenuKey);
        let both = Combo { key: Bind::K, ..ctrl };
        let down = k.hold(both, Some(Bind::K));
        assert!(k.board_step(&mut m, down, 0, (0, 0)));
        k.board_step(&mut m, Some(Bind::Ctrl), 0, (0, 0));
        assert!((k.menu_key, k.board.mode) == (both, Mode::Normal) && k.settle.is_some() && k.held.is_some());
        frames(&mut k, &mut m, 12);
        assert_eq!((k.settle, k.board.picked, m.page().unwrap().id), (None, None, P_BOARD));
    }

    /// Every key with every mix of Ctrl, Shift and Alt: saved, read back, and seen by the menu exactly when the
    /// framework sees it.
    #[test]
    fn every_combination() {
        use viper_rt::keys::KeyState;
        struct Down(viper::Key, Combo);
        impl KeyState for Down {
            fn is_down(&self, k: viper::Key) -> bool {
                match k {
                    viper::Key::Ctrl => self.1.ctrl,
                    viper::Key::Shift => self.1.shift,
                    viper::Key::Alt => self.1.alt,
                    k => k == self.0,
                }
            }
        }
        let mixes = |key: Bind| {
            (0..8).map(move |n| Combo {
                ctrl: n & 1 != 0,
                shift: n & 2 != 0,
                alt: n & 4 != 0,
                key,
            })
        };
        let mut seen = 0;
        for c in PRESSABLE.iter().filter(|&&b| menu_key_name(b).is_some()).flat_map(|&b| mixes(b)) {
            let text = c.saved().unwrap();
            assert_eq!(Combo::parse(&text), c, "{text}");
            let file = with_menu_key("", &text);
            let (cfg, bad) = viper_rt::config::Config::parse(&file);
            assert!(bad.is_empty() && cfg.get("keys.menu") == Some(&text), "{file}");
            let [chord] = chords(&text)[..] else { panic!("{text}") };
            assert_eq!(while_moving(&text), chords(cfg.get("keys.menu_while_moving").unwrap()), "{text}");
            let all: Vec<_> = while_moving(&text).into_iter().chain([chord]).collect();
            let model = Model {
                binds: gta_v(),
                mouse: gta_v_mouse(),
                flight: Flight::default(),
                moves: FreeMove::default(),
                status: Status::Working,
                theme: 0,
                strokes: Strokes::OFF,
                menu_key: c,
                menu_text: text.clone(),
                picked_key: None,
                live_key: c,
                save_failed: false,
            };
            let part = |b| {
                model
                    .mods_of(
                        chord.key.vk(),
                        Combo {
                            ctrl: true,
                            shift: true,
                            ..c
                        },
                    )
                    .contains(&b)
            };
            assert_eq!(
                (part(Bind::Ctrl), part(Bind::Shift), part(Bind::LAlt)),
                (c.ctrl, c.shift, c.alt),
                "{text}"
            );
            for held in mixes(c.key) {
                let framework = all.iter().any(|x| x.is_held(&Down(chord.key, held)));
                let ours = is_press(&chord, chord.key.vk(), held);
                assert_eq!(framework, ours, "{text} with {held:?}");
                seen += 1;
            }
        }
        assert!(seen > 80 * 64, "{seen}");
    }

    /// Changing a key in the menu drawn by the game: Ctrl counts when it is let go, and Ctrl + K is no new key.
    #[test]
    fn board_ctrl_alone_or_in_the_combination() {
        let jump = ACTIONS.iter().position(|a| a.name == "Jump").unwrap();
        let ctrl = Combo {
            ctrl: true,
            ..Combo::plain(Bind::None)
        };
        let waits = || {
            let (mut k, mut m) = board();
            k.board.picked = Some(Bind::Space);
            k.board.focus = Act::Change(jump);
            press_key(&mut k, &mut m, Input::Select, None);
            assert_eq!(k.board.mode, Mode::Listening(jump));
            (k, m)
        };
        let hold = |k: &mut KeysMenu, m: &mut Menu, c: Combo, any| {
            let down = k.hold(c, any);
            k.board_step(m, down, 0, (0, 0))
        };
        let (mut k, mut m) = waits();
        for _ in 0..5 {
            assert!(!hold(&mut k, &mut m, ctrl, Some(Bind::Ctrl)), "still down");
        }
        assert!(hold(&mut k, &mut m, Combo::plain(Bind::None), None), "let go");
        assert_eq!(k.binds.jump, Bind::Ctrl);
        let (mut k, mut m) = waits();
        hold(&mut k, &mut m, ctrl, Some(Bind::Ctrl));
        assert!(!hold(&mut k, &mut m, Combo { key: Bind::K, ..ctrl }, Some(Bind::K)));
        assert_eq!((k.binds, k.board.mode), (gta_v(), Mode::Listening(jump)));
        // K on its own, or another key with Ctrl, is one.
        for (c, b) in [(Combo::plain(Bind::K), Bind::K), (Combo { key: Bind::J, ..ctrl }, Bind::J)] {
            let (mut k, mut m) = waits();
            if c.ctrl {
                hold(&mut k, &mut m, ctrl, Some(Bind::Ctrl));
            }
            assert!(hold(&mut k, &mut m, c, Some(b)));
            assert_eq!(k.binds.jump, b);
        }
        // The plain list.
        let (mut k, mut m) = start();
        listen(&mut k, &mut m, 0, "Crouch");
        assert!(k.step(&mut m, Some(Bind::Shift), 0).is_empty());
        assert_eq!(k.step(&mut m, None, 0), [("bind_crouch", "Shift".to_string())]);
    }

    #[test]
    fn board_cancel_scroll_click_and_close() {
        let jump = ACTIONS.iter().position(|a| a.name == "Jump").unwrap();
        let listen = || {
            let (mut k, mut m) = board();
            k.board.picked = Some(Bind::Space);
            k.board.focus = Act::Change(jump);
            press_key(&mut k, &mut m, Input::Select, None);
            (k, m)
        };
        for key in [Some(Bind::Esc), None] {
            let (mut k, mut m) = listen();
            assert!(!press_key(&mut k, &mut m, Input::Back, key));
            assert_eq!((k.binds, k.board.mode, m.page().unwrap().id), (gta_v(), Mode::Normal, P_BOARD));
        }
        let (mut k, mut m) = listen();
        assert!(k.board_step(&mut m, None, 1, (0, 0)));
        assert_eq!(k.binds.jump, Bind::WheelUp);
        // Clicking the drawn left button gives that button; the click itself doesn't.
        let (mut k, mut m) = listen();
        k.board.x = 1560.0;
        k.board.y = 260.0;
        assert!(k.board_step(&mut m, Some(Bind::Lmb), 0, (1, 0)));
        assert_eq!((k.binds.jump, m.page().unwrap().id), (Bind::Lmb, P_BOARD));
        let (mut k, mut m) = board();
        k.board.focus = Act::Close;
        press_key(&mut k, &mut m, Input::Select, None);
        assert!(!m.is_open());
    }

    /// Writes what the menu shows on a few pages, for the preview picture (`PREVIEW=file`).
    #[test]
    fn preview() {
        let Some(file) = std::option_env!("PREVIEW") else { return };
        let mut out = String::new();
        let mut shot = |m: &Menu| {
            let v = m.view().unwrap();
            out += &format!(
                "P\t{}\t{}/{}\t{}\t{}\n",
                v.title,
                v.position,
                v.count,
                v.highlighted.unwrap(),
                v.description
            );
            for r in &v.rows {
                let kind = match r.kind {
                    viper::menu::RowKind::Action => "a",
                    viper::menu::RowKind::Submenu => "s",
                    viper::menu::RowKind::Toggle(on) => {
                        if on {
                            "1"
                        } else {
                            "0"
                        }
                    }
                };
                out += &format!("R\t{kind}\t{}\t{}\n", r.label, r.detail);
            }
        };
        let (mut k, mut m) = start();
        shot(&m);
        input(&mut k, &mut m, Input::Select);
        m.page_mut().unwrap().select(6);
        shot(&m);
        input(&mut k, &mut m, Input::Select);
        shot(&m);
        input(&mut k, &mut m, Input::Select);
        shot(&m);
        let (mut k, mut m) = start();
        m.page_mut().unwrap().select(5);
        input(&mut k, &mut m, Input::Select);
        shot(&m);
        let (mut k, mut m) = start();
        k.binds.crouch = Bind::Tab;
        m.page_mut().unwrap().select(6);
        input(&mut k, &mut m, Input::Select);
        shot(&m);
        std::fs::write(file, out).unwrap();
    }
}
