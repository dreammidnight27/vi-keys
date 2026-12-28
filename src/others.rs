//! Getting along with other mods: their menus, their hotkeys and other keyboard mods.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::input::{has, put, KeySet};
use crate::window::Spin;

// ---- Menus -----------------------------------------------------------------------------------

/// Whose menu is open, if any.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Menu {
    /// One that the framework draws: worked with keys, the game's controls are off.
    Keys,
    /// One that may want the mouse.
    Mouse,
    /// One of ViceHook's: it takes the mouse and its own keys, and the player walks on with the rest.
    Beside,
}

/// Another mod's menu that is open now. Our own one drawn by the game counts too.
pub fn menu_open() -> Option<Menu> {
    let now = viper::__private::rt::sys::now_ms();
    if viper::__private::rt::bus::any_overlay_open(now) || vise_menu_open(now) {
        Some(Menu::Mouse)
    } else if viper::host::any_menu_blocking() {
        Some(Menu::Keys)
    } else {
        vicehook::has_owner().then_some(Menu::Beside)
    }
}

/// Whether a menu of VISE's trainer or of a ViceHook mod has the whole keyboard. Both have a function
/// for that (`vise_menu_get_ext_v1`); neither of them there, no menu.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn vise_menu_open(now: u64) -> bool {
    use core::ffi::c_void;
    use core::sync::atomic::AtomicU64;
    use viper::host;
    /// The start of its table: how big it is, its version, six functions, then the one we want.
    #[repr(C)]
    struct Table {
        size: u32,
        major: u16,
        minor: u16,
        _others: [usize; 6],
        is_menu_open: Option<unsafe extern "system" fn() -> i32>,
    }
    const LOOK_MS: u64 = 2000;
    static LOOKED: AtomicU64 = AtomicU64::new(0);
    static THERE: AtomicBool = AtomicBool::new(false);
    if !THERE.load(Ordering::Relaxed) && now < LOOKED.load(Ordering::Relaxed) + LOOK_MS {
        return false;
    }
    LOOKED.store(now, Ordering::Relaxed);
    let (mut there, mut open) = (false, false);
    // Looked up anew each time: VISE can load its plugins again while the game runs.
    for module in ["vise-menu.asi", vicehook::MODULE] {
        // SAFETY: reads the export table of a loaded module, and calls what it documents for this.
        unsafe {
            let get: Option<*const c_void> = host::resolve_proc(module, "vise_menu_get_ext_v1");
            let Some(get) = get else { continue };
            there = true;
            let get: unsafe extern "system" fn() -> *const Table = core::mem::transmute(get);
            open |= get().as_ref().is_some_and(|table| {
                table.major == 1
                    && table.size as usize >= core::mem::size_of::<Table>()
                    && table.is_menu_open.is_some_and(|open| open() != 0)
            });
        }
    }
    THERE.store(there, Ordering::Relaxed);
    vicehook::THERE.store(there, Ordering::Relaxed);
    open
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
fn vise_menu_open(_: u64) -> bool {
    false
}

/// Where a module is loaded, by its file's name.
#[cfg(windows)]
pub fn module(name: &str) -> Option<usize> {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: as Windows documents it; the name ends with a 0.
    unsafe {
        let find = |module: &str| viper::host::resolve_proc(module, "GetModuleHandleW");
        let handle: unsafe extern "system" fn(*const u16) -> usize =
            core::mem::transmute(find("kernel32.dll").or_else(|| find("kernelbase.dll"))?);
        Some(handle(name.as_ptr())).filter(|&at| at != 0)
    }
}

/// ViceHook, which ViceMenu, Kerosene and Lua mods run on. It answers from any thread (its `main.h`).
pub mod vicehook {
    use alloc::string::String;
    use core::sync::atomic::{AtomicBool, Ordering};
    use viper::host;

    pub const MODULE: &str = "ViceHook.dll";
    /// It may be there: it has the function that [`super::vise_menu_open`] looks for.
    pub static THERE: AtomicBool = AtomicBool::new(false);

    /// Whether a menu or window of one of its mods has the input.
    pub fn has_owner() -> bool {
        if !THERE.load(Ordering::Relaxed) {
            return false;
        }
        let mut name = [0u8; 128];
        // SAFETY: `int inputOwnerTop(char* name, int cap)`; a loaded module's export (since 0.21.0).
        unsafe {
            host::resolve_proc(MODULE, "inputOwnerTop").is_some_and(|f| {
                let top: unsafe extern "system" fn(*mut u8, i32) -> i32 = core::mem::transmute(f);
                top(name.as_mut_ptr(), name.len() as i32) != 0
            })
        }
    }

    /// What a function that fills a text and says how long it is has to say.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn text(export: &str, most: usize) -> Option<String> {
        if !THERE.load(Ordering::Relaxed) {
            return None;
        }
        let mut out = alloc::vec![0u8; most];
        // SAFETY: `(char* out, int cap)`, both; a loaded module's export. It ends the text with a 0.
        unsafe {
            let f: unsafe extern "system" fn(*mut u8, i32) -> i32 = core::mem::transmute(host::resolve_proc(MODULE, export)?);
            f(out.as_mut_ptr(), most as i32);
        }
        out.truncate(out.iter().position(|&c| c == 0)?);
        Some(String::from_utf8_lossy(&out).into_owned())
    }

    /// Its list of the keys in use (since 0.20.0).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn claims() -> Option<String> {
        text("inputClaimsText", 32 * 1024)
    }

    /// The folder it is in: its log is there too.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn folder() -> Option<String> {
        text("getLogPath", 1024)?.rsplit_once('\\').map(|(folder, _)| folder.into())
    }

    /// Whether a key is held, also one that a menu keeps from the game.
    pub fn held(vk: u8) -> bool {
        // SAFETY: `BOOL keyIsDown(int vk)`; a loaded module's export.
        unsafe {
            host::resolve_proc(MODULE, "keyIsDown").is_some_and(|f| {
                let held: unsafe extern "system" fn(i32) -> i32 = core::mem::transmute(f);
                held(i32::from(vk)) != 0
            })
        }
    }
}

/// Where a key is down now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Held {
    /// On the keyboard, as ViceHook tells its mods.
    pub really: bool,
    /// For the game: not when a menu keeps it.
    pub for_game: bool,
}

/// What ViceHook and Windows say about a key.
pub fn held(vk: u8) -> Held {
    // In this order: a key pressed in between must not look like a kept one.
    let really = vicehook::held(vk);
    Held {
        really,
        for_game: viper::host::async_key_down(i32::from(vk)),
    }
}

/// Leaves a menu that is open beside the game ([`Menu::Beside`]) its keys. Our key messages come
/// from Windows itself, so they also tell of the keys that ViceHook keeps from the game.
pub struct Beside {
    /// The menu works with these: the ones menus usually have, and those seen kept from the game.
    menus: KeySet,
    /// Kept from the game until let go, also when the menu closes meanwhile.
    kept: KeySet,
    last: KeySet,
}

impl Beside {
    /// The mouse buttons.
    const MOUSE: [u8; 5] = [0x01, 0x02, 0x04, 0x05, 0x06];

    pub const fn new() -> Self {
        // Backspace, Enter, the arrows and the numpad.
        let mut menus = [0; 4];
        menus[0] = 1 << 0x08 | 1 << 0x0D | 0xF << 0x25;
        menus[1] = 0xFFFF << (0x60 - 0x40);
        Self {
            menus,
            kept: [0; 4],
            last: [0; 4],
        }
    }

    /// The keys go to something else than the game now.
    pub fn away(&mut self) {
        (self.kept, self.last) = ([0; 4], [0; 4]);
    }

    /// The keys of `down` that are for the game.
    pub fn sort(&mut self, down: KeySet, open: bool, held: impl Fn(u8) -> Held) -> KeySet {
        for word in 0..4u8 {
            let i = usize::from(word);
            self.kept[i] &= down[i];
            let mut left = if open { down[i] & !self.kept[i] } else { 0 };
            while left != 0 {
                let vk = word << 6 | left.trailing_zeros() as u8;
                left &= left - 1;
                let theirs = if Self::MOUSE.contains(&vk) {
                    true
                } else {
                    match held(vk) {
                        Held { for_game: true, .. } => false,
                        Held { really: true, .. } => {
                            put(&mut self.menus, vk, true);
                            true
                        }
                        // A tap that is over already.
                        _ => !has(&self.last, vk) && has(&self.menus, vk),
                    }
                };
                if theirs {
                    put(&mut self.kept, vk, true);
                }
            }
        }
        self.last = down;
        core::array::from_fn(|i| down[i] & !self.kept[i])
    }
}

// ---- Hotkeys ---------------------------------------------------------------------------------

/// Ctrl, Shift and Alt held, as bits.
const CTRL: u8 = 1;
const SHIFT: u8 = 2;
const ALT: u8 = 4;
/// Each with the codes Windows has for it.
const MODS: [(u8, [u8; 3]); 3] = [(SHIFT, [0x10, 0xA0, 0xA1]), (CTRL, [0x11, 0xA2, 0xA3]), (ALT, [0x12, 0xA4, 0xA5])];

fn is_mod(vk: u8) -> bool {
    MODS.iter().any(|(_, vks)| vks.contains(&vk))
}

/// The Ctrl, Shift and Alt among keys.
pub fn mods_of(down: impl Fn(u8) -> bool) -> u8 {
    MODS.iter()
        .filter(|(_, vks)| vks.iter().any(|&vk| down(vk)))
        .fold(0, |all, (bit, _)| all | bit)
}

/// How long the other mod may take to say that a key was its hotkey.
const ANSWER_MS: u64 = 250;

/// Keeps other mods' hotkeys from the game. The framework marks the keys of a hotkey once its mod
/// has acted on it, a frame too late: the game would already have opened the map on M. So which
/// keys those are is remembered, and a key that turns out not to be one goes to the game after all.
pub struct Hotkeys {
    /// For each key, with which Ctrl, Shift and Alt it is a hotkey: a bit for each of the eight ways.
    known: [u8; 256],
    /// Kept from the game until let go.
    kept: KeySet,
    /// Since when a key waits for the other mod to act on it (0: it doesn't), and with what it was pressed.
    since: [u64; 256],
    with: [u8; 256],
    last: KeySet,
}

impl Hotkeys {
    pub const fn new() -> Self {
        Self {
            known: [0; 256],
            kept: [0; 4],
            since: [0; 256],
            with: [0; 256],
            last: [0; 4],
        }
    }

    pub fn learn(&mut self, vk: u8, mods: u8) {
        if !is_mod(vk) {
            self.known[usize::from(vk)] |= 1 << (mods & 7);
        }
    }

    /// The keys go to something else than the game now.
    pub fn away(&mut self) {
        (self.kept, self.last, self.since) = ([0; 4], [0; 4], [0; 256]);
    }

    /// The keys of `down` that are for the game. `marked`: those of hotkeys that other mods acted on.
    pub fn sort(&mut self, down: KeySet, mods: u8, marked: KeySet, now: u64) -> KeySet {
        for word in 0..4u8 {
            let mut left = down[usize::from(word)] | self.last[usize::from(word)];
            while left != 0 {
                let vk = word << 6 | left.trailing_zeros() as u8;
                left &= left - 1;
                let i = usize::from(vk);
                let is_down = has(&down, vk);
                if is_down && !has(&self.last, vk) && self.known[i] >> mods & 1 != 0 {
                    put(&mut self.kept, vk, true);
                    (self.since[i], self.with[i]) = (now.max(1), mods);
                }
                if is_down && has(&marked, vk) {
                    self.learn(vk, mods_of(|m| has(&marked, m)));
                    put(&mut self.kept, vk, true);
                    self.since[i] = 0;
                }
                if self.since[i] != 0 && (!is_down || now >= self.since[i] + ANSWER_MS) {
                    // Not a hotkey any more, or its mod is gone: the game gets it.
                    self.known[i] &= !(1 << self.with[i]);
                    self.since[i] = 0;
                    put(&mut self.kept, vk, false);
                }
                if !is_down {
                    put(&mut self.kept, vk, false);
                }
            }
        }
        self.last = down;
        core::array::from_fn(|i| down[i] & !self.kept[i])
    }
}

/// A hotkey of another mod.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theirs {
    pub who: String,
    pub vk: u8,
    pub mods: u8,
    /// A VIper mod's: the game doesn't get the key. Others share it.
    pub first: bool,
}

/// The hotkeys of the other mods that are known.
#[cfg(not(test))]
static THEIRS: Spin<Vec<Theirs>> = Spin::new(Vec::new());
#[cfg(test)]
static THEIRS: tests::Mine = tests::Mine;
/// Whether one of a VIper mod was found that wasn't known before.
static NEW: AtomicBool = AtomicBool::new(false);

/// Puts what [`crate::their_keys`] found in place of what was known.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn found(all: Vec<Theirs>, new: bool) {
    THEIRS.with(|t| *t = all);
    if new {
        NEW.store(true, Ordering::Release);
    }
}

impl Hotkeys {
    /// Learns what [`found`] got since the last time.
    pub fn catch_up(&mut self) {
        if NEW.swap(false, Ordering::AcqRel) {
            THEIRS.with(|all| all.iter().filter(|t| t.first).for_each(|t| self.learn(t.vk, t.mods)));
        }
    }
}

/// Whether `vk` is among these; Windows also has a code for either Shift, either Ctrl and either Alt.
pub fn is_one_of(vk: u8, vks: &[u8]) -> bool {
    let either = MODS.iter().find(|(_, group)| group[0] == vk);
    vks.contains(&vk) || either.is_some_and(|(_, group)| group.iter().any(|k| vks.contains(k)))
}

/// The mod that has `vk` with exactly these as its hotkey.
pub fn owner(vks: &[u8], mods: u8) -> Option<String> {
    THEIRS.with(|all| {
        let t = all.iter().find(|t| is_one_of(t.vk, vks) && t.mods == mods)?;
        Some(t.who.clone())
    })
}

/// Every hotkey of another mod on this key: the key alone first, then with Ctrl, Shift or Alt, and those
/// of one mod after each other.
pub fn on_key(vks: &[u8]) -> Vec<Theirs> {
    let mut out: Vec<Theirs> = THEIRS.with(|all| all.iter().filter(|t| is_one_of(t.vk, vks)).cloned().collect());
    out.sort_by_key(|t| t.mods);
    let mods: Vec<String> = out.iter().map(|t| t.who.clone()).collect();
    out.sort_by_key(|t| mods.iter().position(|m| *m == t.who));
    out
}

#[cfg(test)]
pub fn set_theirs(all: Vec<Theirs>) {
    THEIRS.with(|t| *t = all);
}

/// How [`owner`] and [`Theirs`] write Ctrl, Shift and Alt.
pub fn bits(ctrl: bool, shift: bool, alt: bool) -> u8 {
    (u8::from(ctrl) * CTRL) | (u8::from(shift) * SHIFT) | (u8::from(alt) * ALT)
}

/// Ctrl, Shift and Alt in what [`bits`] gives.
pub fn held_with(mods: u8) -> [bool; 3] {
    [CTRL, SHIFT, ALT].map(|bit| mods & bit != 0)
}

// ---- Other keyboard mods ---------------------------------------------------------------------

const BRANCH: usize = 5;

/// `call` (E8) or `jmp` (E9) from `from` to `to`, as the game has it.
fn branch(opcode: u8, from: usize, to: usize) -> Option<[u8; BRANCH]> {
    let far = i32::try_from(to as i64 - (from + BRANCH) as i64).ok()?;
    let mut code = [opcode; BRANCH];
    code[1..].copy_from_slice(&far.to_le_bytes());
    Some(code)
}

/// One place in the game's code, with what the game itself has there.
pub struct Place {
    pub rva: u32,
    pub code: Code,
}

pub enum Code {
    Call(u32),
    Jump(u32),
    /// The start of a function.
    Start(&'static [u8]),
}

/// What must be written so that `places` are the game's own again; `Err`: that place holds something
/// that isn't a hook. A hook is a call or jump to elsewhere, or a function that starts with a jump.
///
/// # Safety
/// `base..base + size` must be readable.
unsafe fn plan(base: usize, size: usize, places: &[Place]) -> Result<Vec<(usize, Vec<u8>)>, u32> {
    let mut out = Vec::new();
    for p in places {
        let at = base + p.rva as usize;
        let own: Vec<u8> = match p.code {
            Code::Call(to) => branch(0xE8, at, base + to as usize).ok_or(p.rva)?.into(),
            Code::Jump(to) => branch(0xE9, at, base + to as usize).ok_or(p.rva)?.into(),
            Code::Start(code) => code.into(),
        };
        if p.rva as usize + own.len() > size {
            return Err(p.rva);
        }
        let now = core::slice::from_raw_parts(at as *const u8, own.len());
        if now == own {
            continue;
        }
        let is_hook = match p.code {
            Code::Start(_) => now[0] == 0xE9 || now[..2] == [0xFF, 0x25],
            _ => now[0] == own[0],
        };
        if !is_hook {
            return Err(p.rva);
        }
        out.push((at, own));
    }
    Ok(out)
}

/// Takes the hooks of another keyboard mod out of `places`, so that ours can go in: two of them would
/// press everything twice. Its code isn't called any more then, so it does nothing. All or nothing;
/// returns how many there were.
///
/// # Safety
/// `base..base + size` must be the mapped game image, and `places` right for this build.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub unsafe fn unhook(base: usize, size: usize, places: &[Place]) -> Result<usize, String> {
    use viper::host::{api, PAGE_EXECUTE_READWRITE};
    let todo = plan(base, size, places).map_err(|rva| alloc::format!("{rva:#x} isn't a hook"))?;
    let api = api().ok_or("no Windows functions")?;
    for (at, own) in &todo {
        let mut old = 0;
        if (api.virtual_protect)(*at as _, own.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(alloc::format!("{:#x} is locked", at - base));
        }
        core::ptr::copy_nonoverlapping(own.as_ptr(), *at as *mut u8, own.len());
        let mut unused = 0;
        (api.virtual_protect)(*at as _, own.len(), old, &mut unused);
        (api.flush_instruction_cache)((api.get_current_process)(), *at as _, own.len());
    }
    Ok(todo.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    std::thread_local!(static LIST: Spin<Vec<Theirs>> = Spin::new(
        // For a look at the real window (`live`).
        if std::env::var_os("OTHER_MODS").is_some() { crate::their_keys::sample() } else { Vec::new() }
    ));
    /// Every test has its own list.
    pub struct Mine;
    impl Mine {
        pub fn with<R>(&self, f: impl FnOnce(&mut Vec<Theirs>) -> R) -> R {
            LIST.with(|list| list.with(f))
        }
    }

    const M: u8 = b'M';

    fn keys(vks: &[u8]) -> KeySet {
        let mut k = [0; 4];
        vks.iter().for_each(|&vk| put(&mut k, vk, true));
        k
    }

    /// A key that is really down, and whether ViceHook keeps it from the game.
    fn pressed(kept: &'static [u8]) -> impl Fn(u8) -> Held {
        move |vk| Held {
            really: true,
            for_game: !kept.contains(&vk),
        }
    }

    #[test]
    fn either_shift_is_both() {
        assert!(is_one_of(0x10, &[0xA0]) && is_one_of(0x10, &[0xA1]) && is_one_of(0xA5, &[0xA5]));
        assert!(!is_one_of(0xA0, &[0xA1]) && !is_one_of(0x10, &[0xA2]) && !is_one_of(M, &[]));
    }

    #[test]
    fn only_viper_mods_go_first() {
        let t = |vk, first| Theirs {
            who: "X".into(),
            vk,
            mods: 0,
            first,
        };
        set_theirs([t(M, false), t(b'N', true)].into());
        let mut h = Hotkeys::new();
        THEIRS.with(|all| all.iter().filter(|t| t.first).for_each(|t| h.learn(t.vk, t.mods)));
        assert_eq!(
            h.sort(keys(&[M, b'N']), 0, keys(&[]), 1),
            keys(&[M]),
            "a key that is only shared works at once"
        );
    }

    #[test]
    fn a_menu_beside_the_game_gets_its_keys_and_the_mouse() {
        const UP: u8 = 0x26;
        let mut b = Beside::new();
        let all = keys(&[1, UP, b'W', b'L']);
        assert_eq!(b.sort(all, false, pressed(&[UP])), all, "no menu: nothing is asked");
        assert_eq!(b.sort(all, true, pressed(&[UP, b'L'])), keys(&[b'W']), "the menu opens");
        assert_eq!(
            b.sort(all, false, pressed(&[])),
            keys(&[b'W']),
            "it closes: its keys are spent until let go"
        );
        assert_eq!(b.sort(keys(&[]), false, pressed(&[])), keys(&[]));
        assert_eq!(b.sort(all, false, pressed(&[])), all, "pressed anew");
    }

    #[test]
    fn a_quick_tap_in_a_menu_beside_the_game() {
        const ENTER: u8 = 0x0D;
        let over = |_| Held {
            really: false,
            for_game: false,
        };
        let mut b = Beside::new();
        assert_eq!(
            b.sort(keys(&[ENTER, b'E']), true, over),
            keys(&[b'E']),
            "Enter is a menu's, E isn't"
        );
        b.away();
        b.sort(keys(&[b'E']), true, pressed(&[b'E']));
        b.away();
        assert_eq!(b.sort(keys(&[b'E']), true, over), keys(&[]), "now E was seen to be");
        b.away();
        b.sort(keys(&[ENTER]), true, pressed(&[]));
        assert_eq!(
            b.sort(keys(&[ENTER]), true, over),
            keys(&[ENTER]),
            "it was the game's while it was down"
        );
    }

    #[test]
    fn a_known_hotkey_never_reaches_the_game() {
        let mut h = Hotkeys::new();
        h.learn(M, 0);
        assert_eq!(
            h.sort(keys(&[M, b'W']), 0, keys(&[]), 1000),
            keys(&[b'W']),
            "before the other mod says so"
        );
        for t in 1..40 {
            assert_eq!(h.sort(keys(&[M, b'W']), 0, keys(&[M]), 1000 + t * 16), keys(&[b'W']));
        }
        // The mark goes first: still nothing until M is let go.
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[]), 1700), keys(&[]));
        assert_eq!(h.sort(keys(&[]), 0, keys(&[]), 1716), keys(&[]));
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[]), 1732), keys(&[]), "and it is remembered");
    }

    #[test]
    fn hotkeys_are_learned_from_the_first_press() {
        let mut h = Hotkeys::new();
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[]), 0), keys(&[M]));
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[M]), 16), keys(&[]));
        h.sort(keys(&[]), 0, keys(&[]), 32);
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[]), 500), keys(&[]));
    }

    #[test]
    fn only_with_its_own_ctrl_shift_and_alt() {
        let mut h = Hotkeys::new();
        h.learn(M, SHIFT);
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[]), 0), keys(&[M]), "M alone is the map");
        h.sort(keys(&[]), 0, keys(&[]), 16);
        assert_eq!(h.sort(keys(&[M, 0xA0]), SHIFT, keys(&[]), 32), keys(&[0xA0]));
        // Pressed with Shift, which is let go first: still the same press.
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[M, 0x10, 0xA0]), 48), keys(&[]));
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[]), 64), keys(&[]));
    }

    #[test]
    fn a_key_nobody_answers_for_goes_to_the_game() {
        let mut h = Hotkeys::new();
        h.learn(M, 0);
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[]), 1000), keys(&[]));
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[]), 1000 + ANSWER_MS), keys(&[M]), "late, but it works");
        h.sort(keys(&[]), 0, keys(&[]), 1300);
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[]), 1400), keys(&[M]), "at once from now on");
        // The same when it was only tapped.
        h.sort(keys(&[]), 0, keys(&[]), 1500);
        h.learn(M, 0);
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[]), 2000), keys(&[]));
        h.sort(keys(&[]), 0, keys(&[]), 2050);
        assert_eq!(h.sort(keys(&[M]), 0, keys(&[]), 2100), keys(&[M]));
    }

    #[test]
    fn ctrl_shift_and_alt_alone_are_never_hotkeys() {
        let mut h = Hotkeys::new();
        let ctrl_f9 = keys(&[0x11, 0xA2, 0xA3, 0x78]);
        assert_eq!(h.sort(keys(&[0xA2]), CTRL, ctrl_f9, 0), keys(&[]), "held for Ctrl + F9");
        h.sort(keys(&[]), 0, keys(&[]), 16);
        assert_eq!(h.sort(keys(&[0xA2]), CTRL, keys(&[]), 32), keys(&[0xA2]), "crouches again");
    }

    #[test]
    fn only_hooks_are_taken_out() {
        const START: [u8; 14] = [0x48, 0x83, 0xEC, 0x28, 0x41, 0x89, 0xD0, 0x89, 0xCA, 0x48, 0x8D, 0x4C, 0x24, 0x20];
        let mut code = alloc::vec![0u8; 0x400];
        let base = code.as_ptr() as usize;
        let put = |code: &mut Vec<u8>, at: usize, b: &[u8]| code[at..at + b.len()].copy_from_slice(b);
        put(&mut code, 0x100, &branch(0xE8, base + 0x100, base + 0x300).unwrap());
        put(&mut code, 0x110, &branch(0xE8, base + 0x110, base + 0x380).unwrap());
        put(&mut code, 0x120, &branch(0xE9, base + 0x120, base + 0x390).unwrap());
        put(&mut code, 0x200, &[0xFF, 0x25, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]);
        let places = |bad: Option<Place>| {
            let mut v = alloc::vec![
                Place {
                    rva: 0x100,
                    code: Code::Call(0x300)
                },
                Place {
                    rva: 0x110,
                    code: Code::Call(0x300)
                },
                Place {
                    rva: 0x120,
                    code: Code::Jump(0x300)
                },
                Place {
                    rva: 0x200,
                    code: Code::Start(&START)
                },
            ];
            v.extend(bad);
            v
        };
        // SAFETY: `code` is that long.
        unsafe {
            let todo = plan(base, code.len(), &places(None)).unwrap();
            assert_eq!(todo.iter().map(|(at, _)| at - base).collect::<Vec<_>>(), [0x110, 0x120, 0x200]);
            for (at, own) in todo {
                put(&mut code, at - base, &own);
            }
            assert!(plan(base, code.len(), &places(None)).unwrap().is_empty(), "the game's own again");
            let bad = Place {
                rva: 0x150,
                code: Code::Call(0x300),
            };
            assert_eq!(plan(base, code.len(), &places(Some(bad))), Err(0x150), "another game version");
            let end = Place {
                rva: 0x3FE,
                code: Code::Call(0x300),
            };
            assert_eq!(plan(base, code.len(), &places(Some(end))), Err(0x3FE));
        }
    }
}
