//! Sprinting, jumping and climbing where the game makes the player walk: in safehouses, hotels and other
//! places indoors, and in some spots outside.
//!
//! The game does that in several ways at once, and the player walks as long as one of them is left:
//!
//! - the rules of the place, bits that are put together from the map for everybody in every frame
//!   ([`PLACE_BITS`]), and what the movement code copies from them ([`LIMITS`]);
//! - it asks "is this indoors?" before it lets anybody sprint or jump;
//! - a tuning whose top speed is a walk ([`Tunings`]);
//! - zones without sprinting, and a slow way of walking for at home ([`Gait`]);
//! - a speed limit that a script sets ([`lifts_cap`]).
//!
//! Only the player's own are lifted, and nothing else about a place: no weapons where the game wants none.
//!
//! Where all of this is in build 1.0.2.1 was found by timmyty (SprintJumpMantle 1.1.3, MIT) and
//! viper-mods (mod-safehouses 0.3.1, GPL-3.0-or-later), and the mission flag by letilav0 (VISE, MIT). This is
//! written anew, after what they found.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

use crate::switch::Switch;

/// The settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreeMove {
    pub on: bool,
    /// Also lift the speed limits that a story mission sets.
    pub missions: bool,
}

impl Default for FreeMove {
    fn default() -> Self {
        Self { on: true, missions: false }
    }
}

pub const SWITCHES: [Switch<FreeMove>; 2] = [
    Switch {
        key: "free_move",
        name: "Sprint and jump anywhere",
        help: "Also in safehouses, hotels and shops, where the game makes you walk.",
        of: |f| &mut f.on,
    },
    Switch {
        key: "free_move_missions",
        name: "In slow missions too",
        help: "A mission can slow you down. Turn this off if one gets stuck.",
        of: |f| &mut f.missions,
    },
];

/// The bits in the rules of a place that are about running, jumping and climbing. The others are left
/// alone: some are about weapons.
const PLACE_BITS: [u32; 3] = [0, 0x0021_186E, 0x0020_0080];

/// Those, and what the game itself looks at before it lets anybody sprint (`game`; all ones until it
/// has loaded that).
fn place_bits(game: [u32; 3]) -> [u32; 3] {
    core::array::from_fn(|i| PLACE_BITS[i] | if game[i] == u32::MAX { 0 } else { game[i] })
}

/// The player's limits as the movement code has them.
const LIMITS: u32 = 0x0001_0CE0;
/// The one of them that is about jumping.
const NO_JUMP: u32 = 0x400;

/// The top speed of a tuning that lets people sprint. A walk is 1.
const SPRINTS: f32 = 3.0;
/// The name of the tuning that people have in the street.
const STREET_TUNING: u32 = 0xC64C_984F;

/// The kind of zone on the map that sprinting stops in.
const NO_SPRINT_ZONE: u32 = 0xA3;

/// Whether a script's speed limit (in metres a second) goes. One faster than a run isn't in the way, and
/// a mission may mean it. `held_back`: the place makes the player walk in other ways, too.
fn lifts_cap(set: FreeMove, limit: f32, mission: Option<bool>, held_back: bool) -> bool {
    set.on && limit.is_finite() && limit < 3.0 && (set.missions || mission.map_or(held_back, |m| !m))
}

/// Where the game keeps whether a story mission is running, from the code that sets it.
fn mission_flag(rva: u32, code: &[u8; 15]) -> Option<u32> {
    // cmp [rip + a], cl; je over; mov [rip + b], cl; ret
    let distance = |at: usize| i32::from_le_bytes([code[at], code[at + 1], code[at + 2], code[at + 3]]);
    let read = rva.wrapping_add(6).wrapping_add_signed(distance(2));
    let written = rva.wrapping_add(14).wrapping_add_signed(distance(10));
    (code[..2] == [0x38, 0x0D] && code[6..10] == [0x74, 0x06, 0x88, 0x0D] && code[14] == 0xC3 && read == written).then_some(read)
}

/// The street's tuning in a piece of memory that starts at a multiple of 8.
fn find_tuning(memory: &[u8]) -> Option<usize> {
    let word = |at: usize| u32::from_le_bytes([memory[at], memory[at + 1], memory[at + 2], memory[at + 3]]);
    (0..(memory.len() + 1).saturating_sub(TUNING_LEN))
        .step_by(8)
        .find(|&at| word(at) == STREET_TUNING && word(at + TUNING_TOP) == SPRINTS.to_bits())
}

/// Where a tuning has its top speed, and how much of one is looked at.
const TUNING_TOP: usize = 0x40;
const TUNING_LEN: usize = TUNING_TOP + 4;

/// Which tuning the player has, and which one they would have.
struct Tunings {
    /// One that sprints (0: none has been seen yet).
    good: AtomicUsize,
    /// What the player would have now, if they didn't have `good` instead (0: they have what the game wants).
    instead_of: AtomicUsize,
}

impl Tunings {
    const fn new() -> Self {
        Self {
            good: AtomicUsize::new(0),
            instead_of: AtomicUsize::new(0),
        }
    }

    /// The game gives somebody the tuning `given`, called `name`, with that top speed. Returns what they get.
    fn give(&self, given: usize, name: u32, top: f32, player: bool, on: bool) -> usize {
        if top >= SPRINTS {
            // The street's is the one to have; any other that sprints is better than none.
            if name == STREET_TUNING {
                self.good.store(given, Relaxed);
            } else if player {
                let _ = self.good.compare_exchange(0, given, Relaxed, Relaxed);
            }
        }
        if !player {
            return given;
        }
        let good = self.good.load(Relaxed);
        let swap = on && good != 0 && top < SPRINTS;
        self.instead_of.store(if swap { given } else { 0 }, Relaxed);
        if swap {
            good
        } else {
            given
        }
    }

    fn forget(&self) {
        self.good.store(0, Relaxed);
        self.instead_of.store(0, Relaxed);
    }
}

/// The way of walking that the player has outdoors, to have it at home, too.
struct Gait {
    /// Whose it is: it isn't the same for everybody.
    whose: AtomicU32,
    outdoors: AtomicUsize,
    /// What the game picks now, and since when.
    now: AtomicUsize,
    since: AtomicU64,
}

impl Gait {
    /// A pick that stays for so long outdoors isn't left over from a place that the player just left or enters.
    const STAYS_MS: u64 = 3000;

    const fn new() -> Self {
        Self {
            whose: AtomicU32::new(0),
            outdoors: AtomicUsize::new(0),
            now: AtomicUsize::new(0),
            since: AtomicU64::new(0),
        }
    }

    /// The game picks `picked` for the player `whose`. Returns what they get: at home (`held_back`) what they
    /// have outdoors, or if that isn't known, the game's `usual` one (0: it has none).
    fn pick(&self, whose: u32, picked: usize, usual: usize, held_back: bool, on: bool, time: u64) -> usize {
        if self.whose.swap(whose, Relaxed) != whose {
            self.outdoors.store(0, Relaxed);
            self.now.store(0, Relaxed);
        }
        if held_back {
            self.now.store(0, Relaxed);
            let better = match self.outdoors.load(Relaxed) {
                0 => usual,
                known => known,
            };
            return if on && better != 0 { better } else { picked };
        }
        if self.now.swap(picked, Relaxed) != picked {
            self.since.store(time, Relaxed);
        } else if time >= self.since.load(Relaxed) + Self::STAYS_MS {
            self.outdoors.store(picked, Relaxed);
        }
        picked
    }
}

/// What was lifted, for the log.
const PLACE: u32 = 0;
const INDOORS: u32 = 1;
const JUMPING: u32 = 2;
const TUNING: u32 = 3;
const ZONE: u32 = 4;
const GAIT: u32 = 5;
const LIMIT: u32 = 6;
const NAMES: [&str; 7] = [
    "the place's rules",
    "no sprinting indoors",
    "no jumping indoors",
    "a tuning that walks",
    "a zone without sprinting",
    "a slow gait",
    "a script's speed limit",
];

/// The settings, as the game's threads read them.
static ON: AtomicBool = AtomicBool::new(false);
static MISSIONS: AtomicBool = AtomicBool::new(false);
/// The pieces are in place: they can't be added while the game runs, so that needs a restart.
static READY: AtomicBool = AtomicBool::new(false);

pub fn apply(set: &FreeMove) {
    ON.store(set.on, Relaxed);
    MISSIONS.store(set.missions, Relaxed);
}

/// Whether turning it on does something before the game is started anew.
pub fn is_ready() -> bool {
    READY.load(Relaxed) || cfg!(test)
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub use runtime::{install, jumps, moves, Keeper};

/// Where all of it is in the game, and what goes there.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod runtime {
    use super::*;
    use alloc::string::String;
    use alloc::vec::Vec;
    use alloc::{format, vec};
    use core::ffi::c_void;
    use viper::__private::rt::math::Vec3;
    use viper::__private::rt::{engine, sys};
    use viper::hooks::{detour_prologue, redirect_with_tail_jumps, CallSite, HookStatus};
    use viper::{controls, Game};

    // ---- Build 1.0.2.1 -------------------------------------------------------------------------

    const LOCAL_PLAYER: usize = 0x0AB5_6E38;
    /// Of a ped: its number, and the place it is in.
    const PED_NUMBER: usize = 0x9C;
    const PED_PLACE: usize = 0xA0;

    /// `(number) -> component`: the one that has the rules of the place, and the one that moves the ped.
    const RULES_OF: u32 = 0x04DA_6540;
    const MOTION_OF: u32 = 0x04D9_F7C0;
    const RULES: usize = 0x1080;
    const RULES_BITS: usize = 0x18;
    /// What the game itself looks at in those bits before it lets anybody sprint.
    const GAME_BITS: usize = 0x099A_A0D4;
    const MOTION_LIMITS: usize = 0x16C;
    /// Whether a script has set a speed limit, and which.
    const MOTION_SCRIPT: usize = 0x1628;
    const MOTION_SCRIPT_LIMIT: usize = 0x162C;
    /// Inside of the component that moves the ped: what the ped means to do, and in there the ped, and
    /// whether it may jump and climb.
    const INTENT: usize = 0x1730;
    const INTENT_PED: usize = 0x450;
    const INTENT_MAY: usize = 0x441;

    /// `(place, place >> 16) -> bool`: indoors?
    const IS_INDOORS: u32 = 0x04D9_D7A0;
    /// `(intent) -> bool`: does this place indoors let people jump?
    const JUMPS_INDOORS: u32 = 0x009F_5600;

    /// The slot of the component with the tuning. In it: whose it is, a tuning set from outside, and the one now.
    const TUNING_SLOT: usize = 0x22;
    const TUNING_PED: usize = 0x08;
    const TUNING_SET: usize = 0x128;
    const TUNING_NOW: usize = 0x138;
    const DEFAULT_TUNING: usize = 0x087B_A1D0;
    /// Components by slot.
    const SLOT_TABLE: usize = 0x0ABB_EED8;
    const SLOT_POOLS: usize = 0x0ABB_EEE8;
    const SLOTS_EACH: usize = 0x0ABB_EECC;

    /// The usual gait of a ped.
    const GAIT_INDEX: usize = 0x0801_0BC9;
    const GAITS: usize = 0x0801_0BB0;
    const GAIT_TABLE: usize = 0x158;

    /// The code that sets whether a story mission is running.
    const SET_MISSION: u32 = 0x03E9_5DE0;

    /// The mods that lift some of this themselves, at the same places, and more there.
    const THEIRS: [&str; 2] = ["SprintJumpMantle.asi", "freemove.asi"];

    static BASE: AtomicUsize = AtomicUsize::new(0);
    /// The place of the mission flag (0: not known).
    static MISSION: AtomicU32 = AtomicU32::new(0);
    static TUNINGS: Tunings = Tunings::new();
    static GAIT_NOW: Gait = Gait::new();
    /// The player's rules.
    static PLAYER_RULES: AtomicUsize = AtomicUsize::new(0);
    /// The rules as they were, for the log.
    static RULES_WERE: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
    /// What was lifted since the log last looked, as bits.
    static LIFTED: AtomicU32 = AtomicU32::new(0);
    /// When the place last made the player walk, or would have.
    static HELD_AT: AtomicU64 = AtomicU64::new(0);
    /// The player sprints: from the key until they stand.
    static SPRINTS_NOW: AtomicBool = AtomicBool::new(false);
    /// Since when the key is held and the player moves (0: not now).
    static HELD_KEY: AtomicU64 = AtomicU64::new(0);
    static JUMPED: AtomicBool = AtomicBool::new(false);
    /// What a script has turned off: 1 jumping, 2 sprinting.
    static TURNED_OFF: AtomicU32 = AtomicU32::new(0);

    /// What the original of each piece is reached by.
    static NEXT_RULES: AtomicUsize = AtomicUsize::new(0);
    static NEXT_REBUILT: AtomicUsize = AtomicUsize::new(0);
    static NEXT_TUNING: AtomicUsize = AtomicUsize::new(0);
    static NEXT_ZONE: AtomicUsize = AtomicUsize::new(0);
    static NEXT_SLOW_ZONE: AtomicUsize = AtomicUsize::new(0);
    static NEXT_GAIT: AtomicUsize = AtomicUsize::new(0);

    fn on() -> bool {
        ON.load(Relaxed)
    }

    /// The function at `rva` in the game.
    unsafe fn game<F: Copy>(rva: u32) -> F {
        core::mem::transmute_copy(&(BASE.load(Relaxed) + rva as usize))
    }

    unsafe fn next<F: Copy>(slot: &AtomicUsize) -> F {
        core::mem::transmute_copy(&slot.load(Relaxed))
    }

    /// For what the game reads there itself at that moment.
    unsafe fn peek<T: Copy>(at: usize) -> T {
        (at as *const T).read_unaligned()
    }

    unsafe fn poke<T>(at: usize, v: T) {
        (at as *mut T).write_unaligned(v);
    }

    /// For everything else: `None` if there is nothing.
    fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
        let mut to = [0; N];
        // SAFETY: it says so if it can't be read; `to` is our own.
        unsafe { sys::try_read_bytes(at, &mut to) }.then_some(to)
    }

    fn word(at: usize) -> Option<u32> {
        read(at).map(u32::from_le_bytes)
    }

    fn address(at: usize) -> Option<usize> {
        read(at).map(usize::from_le_bytes)
    }

    fn real(at: usize) -> Option<usize> {
        (0x1_0000..0x7FFF_FFFF_0000).contains(&at).then_some(at)
    }

    /// The name and the top speed of a tuning.
    fn tuning(at: usize) -> Option<(u32, f32)> {
        let top = f32::from_bits(word(real(at)? + TUNING_TOP)?);
        (at & 7 == 0 && (0.0..100.0).contains(&top)).then_some((word(at)?, top))
    }

    /// The tuning that sprints, if it is one still.
    fn good_tuning() -> Option<usize> {
        let good = real(TUNINGS.good.load(Relaxed))?;
        if tuning(good).is_some_and(|(_, top)| top >= SPRINTS) {
            return Some(good);
        }
        TUNINGS.forget();
        None
    }

    unsafe fn player() -> usize {
        match BASE.load(Relaxed) {
            0 => 0,
            base => ((base + LOCAL_PLAYER) as *const usize).read_volatile(),
        }
    }

    /// Whether `intent` is the player's.
    unsafe fn is_players(intent: usize) -> bool {
        let ped = player();
        ped != 0 && peek::<usize>(intent + INTENT_PED) == ped
    }

    /// Whether the player is in `place`.
    unsafe fn is_here(place: u32) -> bool {
        let ped = player();
        ped != 0 && peek::<u32>(ped + PED_PLACE) == place
    }

    /// The place makes the player walk. `what`: how.
    fn held(what: u32) {
        HELD_AT.store(sys::now_ms(), Relaxed);
        if on() {
            LIFTED.fetch_or(1 << what, Relaxed);
        }
    }

    /// Whether the place makes the player walk, or would have.
    fn is_held() -> bool {
        const LATELY_MS: u64 = 500;
        TUNINGS.instead_of.load(Relaxed) != 0 || sys::now_ms() < HELD_AT.load(Relaxed) + LATELY_MS
    }

    unsafe fn is_indoors(ped: usize) -> bool {
        let original: unsafe extern "system" fn(u32, u32) -> u8 = game(IS_INDOORS);
        let place: u32 = peek(ped + PED_PLACE);
        original(place, place >> 16) != 0
    }

    fn in_mission() -> Option<bool> {
        match MISSION.load(Relaxed) {
            0 => None,
            rva => Some(read::<1>(BASE.load(Relaxed) + rva as usize)?[0] != 0),
        }
    }

    // ---- What goes into the game ---------------------------------------------------------------

    /// Takes out what the player's `rules` say about moving.
    unsafe fn lift_rules(rules: usize) {
        let base = BASE.load(Relaxed);
        let bits = place_bits(peek(base + GAME_BITS));
        let were: [u32; 3] = peek(rules + RULES_BITS);
        if (0..3).all(|i| were[i] & bits[i] == 0) {
            return;
        }
        held(PLACE);
        if !on() {
            return;
        }
        for i in 0..3 {
            RULES_WERE[i].store(were[i], Relaxed);
            if were[i] & bits[i] != 0 {
                poke(rules + RULES_BITS + 4 * i, were[i] & !bits[i]);
            }
        }
    }

    /// Lifts the limits in the player's `motion`.
    unsafe fn lift_limits(motion: usize) {
        if !on() {
            return;
        }
        let limits: u32 = peek(motion + MOTION_LIMITS);
        if limits & LIMITS != 0 {
            poke(motion + MOTION_LIMITS, limits & !LIMITS);
        }
        let set = FreeMove {
            on: true,
            missions: MISSIONS.load(Relaxed),
        };
        if peek::<u8>(motion + MOTION_SCRIPT) != 0 && lifts_cap(set, peek(motion + MOTION_SCRIPT_LIMIT), in_mission(), is_held()) {
            poke(motion + MOTION_SCRIPT, 0u8);
            LIFTED.fetch_or(1 << LIMIT, Relaxed);
        }
    }

    /// The game makes the rules of a place into a ped's limits, once a frame.
    unsafe extern "system" fn rules_into_limits(intent: usize) -> u64 {
        let ours = is_players(intent);
        if ours {
            let rules_of: unsafe extern "system" fn(u32) -> usize = game(RULES_OF);
            let component = rules_of(peek(player() + PED_NUMBER));
            if component != 0 {
                let rules = peek::<usize>(component + RULES);
                PLAYER_RULES.store(rules, Relaxed);
                if rules != 0 {
                    lift_rules(rules);
                }
            }
        }
        let original: unsafe extern "system" fn(usize) -> u64 = next(&NEXT_RULES);
        let answer = original(intent);
        if ours {
            lift_limits(intent - INTENT);
        }
        answer
    }

    /// The rules of a place have just been put together, and are compared with what they were.
    unsafe extern "system" fn rules_made(rules: usize) {
        if rules != 0 && rules == PLAYER_RULES.load(Relaxed) {
            lift_rules(rules);
        }
    }

    /// Comes in the middle of a function, with the rules at `r15 - 0x18`: every register that it may
    /// still need stays as it is.
    #[unsafe(naked)]
    unsafe extern "system" fn rebuilt() {
        core::arch::naked_asm!(
            "push rax", "push rcx", "push rdx", "push r8", "push r9", "push r10", "push r11",
            "sub rsp, 0x88",
            "movups [rsp + 0x20], xmm0", "movups [rsp + 0x30], xmm1", "movups [rsp + 0x40], xmm2",
            "movups [rsp + 0x50], xmm3", "movups [rsp + 0x60], xmm4", "movups [rsp + 0x70], xmm5",
            "lea rcx, [r15 - 0x18]",
            "call {ours}",
            "movups xmm0, [rsp + 0x20]", "movups xmm1, [rsp + 0x30]", "movups xmm2, [rsp + 0x40]",
            "movups xmm3, [rsp + 0x50]", "movups xmm4, [rsp + 0x60]", "movups xmm5, [rsp + 0x70]",
            "add rsp, 0x88",
            "pop r11", "pop r10", "pop r9", "pop r8", "pop rdx", "pop rcx", "pop rax",
            "jmp qword ptr [rip + {next}]",
            ours = sym rules_made,
            next = sym NEXT_REBUILT,
        );
    }

    /// "Is this indoors?", asked before anybody sprints: not where the player is.
    unsafe extern "system" fn outdoors(place: u32, high: u32) -> u8 {
        let original: unsafe extern "system" fn(u32, u32) -> u8 = game(IS_INDOORS);
        let indoors = original(place, high);
        if indoors != 0 && is_here(place) {
            held(INDOORS);
            if on() {
                return 0;
            }
        }
        indoors
    }

    /// The same question for "the player is indoors", which more in the game goes by: only while they sprint.
    unsafe extern "system" fn outdoors_sprinting(place: u32, high: u32) -> u8 {
        let original: unsafe extern "system" fn(u32, u32) -> u8 = game(IS_INDOORS);
        let indoors = original(place, high);
        if indoors != 0 && on() && SPRINTS_NOW.load(Relaxed) && is_here(place) {
            return 0;
        }
        indoors
    }

    /// Asked only indoors. The game then lets the player jump and climb, and stops when they go out.
    unsafe extern "system" fn jumps_indoors(intent: usize) -> u8 {
        let original: unsafe extern "system" fn(usize) -> u8 = game(JUMPS_INDOORS);
        let may = original(intent);
        if may == 0 && on() && is_players(intent) {
            LIFTED.fetch_or(1 << JUMPING, Relaxed);
            return 1;
        }
        may
    }

    /// The game gives a ped a tuning.
    unsafe extern "system" fn give_tuning(component: usize, given: usize, how: u64, more: u64) -> u64 {
        let original: unsafe extern "system" fn(usize, usize, u64, u64) -> u64 = next(&NEXT_TUNING);
        let ped = player();
        let ours = ped != 0 && component != 0 && peek::<usize>(component + TUNING_PED) & !0xF == ped;
        let Some((name, top)) = tuning(given) else {
            return original(component, given, how, more);
        };
        let on = on() && (!ours || top >= SPRINTS || good_tuning().is_some());
        let gets = TUNINGS.give(given, name, top, ours, on);
        if gets == given {
            return original(component, given, how, more);
        }
        LIFTED.fetch_or(1 << TUNING, Relaxed);
        original(component, gets, 0, more)
    }

    /// Looks for a kind of thing in a zone of the map: `(how many, things, kind) -> thing`.
    unsafe extern "system" fn in_zone(count: u32, things: usize, kind: u32) -> usize {
        let original: unsafe extern "system" fn(u32, usize, u32) -> usize = next(&NEXT_ZONE);
        let found = original(count, things, kind);
        // It isn't known whose zone it is. So only at home, or when the player wants to sprint.
        if kind == NO_SPRINT_ZONE && found != 0 && on() && (SPRINTS_NOW.load(Relaxed) || TUNINGS.instead_of.load(Relaxed) != 0) {
            LIFTED.fetch_or(1 << ZONE, Relaxed);
            return 0;
        }
        found
    }

    /// `(ped) -> bool`: in another kind of zone that makes people walk?
    unsafe extern "system" fn in_slow_zone(ped: usize) -> u64 {
        let original: unsafe extern "system" fn(usize) -> u64 = next(&NEXT_SLOW_ZONE);
        let answer = original(ped);
        if answer & 0xFF != 0 && on() && ped != 0 && ped == player() {
            LIFTED.fetch_or(1 << ZONE, Relaxed);
            return 0;
        }
        answer
    }

    /// The gait that the game falls back to.
    unsafe fn usual_gait(picker: usize) -> usize {
        let base = BASE.load(Relaxed);
        let (table, gaits) = (peek::<usize>(picker + GAIT_TABLE), peek::<usize>(base + GAITS));
        if table == 0 || gaits == 0 {
            return 0;
        }
        match peek::<u16>(table + 2 * usize::from(peek::<u8>(base + GAIT_INDEX))) {
            u16::MAX => 0,
            i => peek(gaits + 8 * usize::from(i)),
        }
    }

    /// The game picks how a ped walks.
    unsafe extern "system" fn pick_gait(picker: usize, number: u32) -> usize {
        let original: unsafe extern "system" fn(usize, u32) -> usize = next(&NEXT_GAIT);
        let picked = original(picker, number);
        let ped = player();
        if ped == 0 || picked == 0 || peek::<u32>(ped + PED_NUMBER) != number {
            return picked;
        }
        let held_back = is_held() || is_indoors(ped);
        let gets = GAIT_NOW.pick(number, picked, usual_gait(picker), held_back, on(), sys::now_ms());
        if gets != picked {
            LIFTED.fetch_or(1 << GAIT, Relaxed);
        }
        gets
    }

    // ---- Getting there -------------------------------------------------------------------------

    /// Puts the pieces in place, each only where the game's own code is: another mod may have been there first.
    ///
    /// # Safety
    /// `base..base + size` is the game's image. To be called as long as nobody walks in it, so that no thread
    /// is in the middle of what changes.
    pub unsafe fn install(base: usize, size: usize, set: &FreeMove) {
        apply(set);
        if !set.on {
            viper::log!("free move      off");
            return;
        }
        let is = |rva: u32, code: &[u8]| core::slice::from_raw_parts((base + rva as usize) as *const u8, code.len()) == code;
        if !is(RULES_OF, &[0x89, 0xC8, 0x25, 0, 0, 0x3E]) || !is(MOTION_OF, &[0x89, 0xC8, 0x25, 0]) {
            viper::log!("free move      not for this build of the game: nothing done");
            return;
        }
        BASE.store(base, Relaxed);
        MISSION.store(mission_flag(SET_MISSION, &peek(base + SET_MISSION as usize)).unwrap_or(0), Relaxed);

        let (mut pieces, mut left) = (0, Vec::<String>::new());
        let mut count = |ours: bool, rva: u32| {
            pieces += u32::from(ours);
            if !ours {
                left.push(format!("{rva:x}"));
            }
        };
        for (call_rva, original_rva, replacement) in [
            // Before sprinting: what the ped means to do, the ped itself, and how it moves.
            (0x040D_FA59, IS_INDOORS, outdoors as *const c_void),
            (0x00BC_208F, IS_INDOORS, outdoors as *const c_void),
            (0x00C9_7204, IS_INDOORS, outdoors as *const c_void),
            (0x02BF_AEFA, IS_INDOORS, outdoors_sprinting as *const c_void),
            // Before jumping and climbing.
            (0x009F_4F12, JUMPS_INDOORS, jumps_indoors as *const c_void),
        ] {
            let call = CallSite {
                call_rva,
                original_rva,
                replacement,
            };
            count(
                matches!(redirect_with_tail_jumps(base, size, &[call], &[]), Ok(HookStatus::Installed)),
                call_rva,
            );
        }
        let theirs = THEIRS.into_iter().find(|name| crate::others::module(name).is_some());
        if let Some(name) = theirs {
            viper::log!("free move      {name} is here: it keeps its places");
        } else {
            type Piece = (u32, &'static [u8], *const c_void, &'static AtomicUsize);
            let pieces: [Piece; 6] = [
                (
                    0x009F_4F90,
                    &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x20],
                    rules_into_limits as *const c_void,
                    &NEXT_RULES,
                ),
                (
                    0x040F_2FD7,
                    &[
                        0x8B, 0x4C, 0x24, 0x38, 0x48, 0x8B, 0x44, 0x24, 0x30, 0x49, 0x33, 0x07, 0x41, 0x33, 0x4F, 0x08,
                    ],
                    rebuilt as *const c_void,
                    &NEXT_REBUILT,
                ),
                (
                    0x0086_3EA0,
                    &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x60],
                    give_tuning as *const c_void,
                    &NEXT_TUNING,
                ),
                (
                    0x04F9_3D60,
                    &[
                        0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x85, 0xC9,
                    ],
                    in_zone as *const c_void,
                    &NEXT_ZONE,
                ),
                (
                    0x00B4_1F40,
                    &[
                        0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x8B, 0xB9, 0x9C, 0, 0, 0, 0x48, 0x89, 0xCE,
                    ],
                    in_slow_zone as *const c_void,
                    &NEXT_SLOW_ZONE,
                ),
                (
                    0x0057_5910,
                    &[
                        0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x8D, 0x7C, 0x24, 0x24, 0x48, 0x89, 0xCE, 0x48, 0x89, 0xF9,
                    ],
                    pick_gait as *const c_void,
                    &NEXT_GAIT,
                ),
            ];
            for (rva, code, ours, next) in pieces {
                count(matches!(detour_prologue(base, size, rva, code, ours, Some(next)), Ok(Some(_))), rva);
            }
        }
        READY.store(true, Relaxed);
        viper::log!("free move      ready, {pieces} places in the game");
        if !left.is_empty() {
            viper::log!("free move      left alone, as another mod has them: {}", left.join(" "));
        }
        if MISSION.load(Relaxed) == 0 {
            viper::log!("free move      can't tell whether a mission is running");
        }
    }

    /// What the player does, once per look at the keyboard. `off`: what a script has turned off, 1 jumping, 2 sprinting.
    pub fn moves(on_foot: bool, sprint: bool, moving: bool, off: u32) {
        let sprints = on_foot && (sprint || moving && SPRINTS_NOW.load(Relaxed));
        SPRINTS_NOW.store(sprints, Relaxed);
        TURNED_OFF.store(off, Relaxed);
        if !(on_foot && sprint && moving) {
            HELD_KEY.store(0, Relaxed);
        } else if HELD_KEY.load(Relaxed) == 0 {
            HELD_KEY.store(sys::now_ms(), Relaxed);
        }
    }

    /// The jump key went down, on foot.
    pub fn jumps() {
        JUMPED.store(true, Relaxed);
    }

    /// Looks for the street's tuning around the game's default one, a little at a time: it is needed when
    /// the game is loaded at home, where it hasn't been used yet.
    struct Search {
        /// Pieces of memory, the nearest last. While they are being found: from where on, and up to where.
        places: Vec<(usize, usize)>,
        from: usize,
        to: usize,
        middle: usize,
        sorted: bool,
        read: Vec<u8>,
    }

    impl Search {
        const REACH: usize = 512 << 20;
        const PIECE: usize = 64 << 10;
        /// Out of a frame.
        const TIME_US: u64 = 1500;

        fn around(middle: usize) -> Self {
            Self {
                places: Vec::new(),
                from: middle.saturating_sub(Self::REACH).max(0x1_0000) & !0xFFFF,
                to: middle + Self::REACH,
                middle,
                sorted: false,
                read: vec![0; Self::PIECE + TUNING_LEN],
            }
        }

        /// `Some` when it is over: where the tuning is, if it is anywhere.
        fn go_on(&mut self) -> Option<Option<usize>> {
            let end = sys::now_us() + Self::TIME_US;
            while self.from < self.to {
                let Some(r) = sys::query(self.from) else { break };
                let next = (r.base + r.size).max(self.from + 0x1000).min(self.to);
                // Not the graphics card's memory: reading that takes ages.
                const SLOW: u32 = 0x600;
                if r.readable() && r.protect & SLOW == 0 {
                    self.places.push((self.from, next));
                }
                self.from = next;
                if sys::now_us() >= end {
                    return None;
                }
            }
            self.from = self.to;
            if !self.sorted {
                self.sorted = true;
                let middle = self.middle;
                self.places
                    .sort_unstable_by_key(|&(from, to)| core::cmp::Reverse(from.saturating_sub(middle).max(middle.saturating_sub(to))));
            }
            while let Some((from, to)) = self.places.pop() {
                let len = (to - from).min(self.read.len());
                // SAFETY: it says so if it can't be read; the buffer is our own.
                if unsafe { sys::try_read_bytes(from, &mut self.read[..len]) } {
                    if let Some(at) = find_tuning(&self.read[..len]) {
                        return Some(Some(from + at));
                    }
                }
                if to - from > Self::PIECE {
                    self.places.push((from + Self::PIECE, to));
                }
                if sys::now_us() >= end {
                    return None;
                }
            }
            Some(None)
        }
    }

    /// Looks after the player many times a second: what isn't done where the game does it, and the log.
    #[derive(Default)]
    pub struct Keeper {
        /// When to give the player the tuning again, if the game didn't take it.
        again: u64,
        search: Option<Search>,
        searched: u32,
        search_from: u64,
        /// What was lifted in this second, until when that is, and what the log knows of.
        lifted: u32,
        until: u64,
        told: u32,
        lines: u32,
        /// Where the player was, when, and when the log last said that they are slow.
        was: Option<(Vec3, u64)>,
        slow_at: u64,
        slow_lines: u32,
    }

    impl Keeper {
        pub fn look(&mut self, g: &Game<'_>) {
            // SAFETY: the game's own code is only called with a ped that is there, on its own thread; every
            // address that isn't checked by the game first is read in a way that can fail.
            unsafe {
                let ped = player();
                let Some(number) = real(ped).and_then(|ped| word(ped + PED_NUMBER)) else {
                    self.was = None;
                    return;
                };
                let time = sys::now_ms();
                // A script may have turned sprinting off in there, too.
                let may = MISSIONS.load(Relaxed) || in_mission() != Some(true);
                if on() && may && (is_held() || is_indoors(ped)) {
                    controls::enable(g, controls::SPRINT);
                }
                self.keep(number);
                self.tuning(ped, number, time);
                self.tell(ped, number, time);
            }
        }

        /// What the pieces in the game do themselves, unless another mod has their place.
        unsafe fn keep(&self, number: u32) {
            let rules_of: unsafe extern "system" fn(u32) -> usize = game(RULES_OF);
            if let Some(rules) = real(rules_of(number)).and_then(|c| address(c + RULES)).and_then(real) {
                PLAYER_RULES.store(rules, Relaxed);
                if read::<12>(rules + RULES_BITS).is_some() {
                    lift_rules(rules);
                }
            }
            let motion_of: unsafe extern "system" fn(u32) -> usize = game(MOTION_OF);
            if let Some(motion) = real(motion_of(number)).filter(|m| word(m + MOTION_SCRIPT_LIMIT).is_some()) {
                lift_limits(motion);
            }
        }

        /// The component of a ped in `slot`.
        fn component(number: u32, slot: usize) -> Option<usize> {
            let base = BASE.load(Relaxed);
            let (table, pools, each) = (address(base + SLOT_TABLE)?, address(base + SLOT_POOLS)?, word(base + SLOTS_EACH)?);
            let entry = 2 * (each as usize * (number & 0x1_FFFF) as usize + slot);
            let index = u16::from_le_bytes(read(real(table)? + entry)?);
            let pool = real(pools)? + 0x10 * slot;
            let (first, size) = (real(address(pool)?)?, address(pool + 8)?);
            (index != u16::MAX && size != 0).then(|| first + usize::from(index) * size)
        }

        /// The game may have given the player a slow tuning before there was a better one, and it has to get its
        /// own back when this is turned off.
        unsafe fn tuning(&mut self, ped: usize, number: u32, time: u64) {
            let next = NEXT_TUNING.load(Relaxed);
            let Some(c) = Self::component(number, TUNING_SLOT).filter(|c| address(c + TUNING_PED).is_some_and(|p| p & !0xF == ped)) else {
                return;
            };
            let (Some(0), Some(now)) = (address(c + TUNING_SET), address(c + TUNING_NOW)) else {
                return;
            };
            let Some((name, top)) = tuning(now) else { return };
            if next == 0 {
                return;
            }
            let give: unsafe extern "system" fn(usize, usize, u64, u64) -> u64 = core::mem::transmute(next);
            let theirs = TUNINGS.instead_of.load(Relaxed);
            if top >= SPRINTS {
                if theirs == 0 {
                    TUNINGS.give(now, name, top, true, on());
                } else if !on() {
                    TUNINGS.instead_of.store(0, Relaxed);
                    if now == TUNINGS.good.load(Relaxed) && tuning(theirs).is_some_and(|(_, top)| top < SPRINTS) {
                        give(c, theirs, 0, 0);
                    }
                }
                return;
            }
            if !on() {
                return;
            }
            let Some(good) = good_tuning() else {
                self.search(time);
                return;
            };
            if time >= self.again {
                const AGAIN_MS: u64 = 2000;
                self.again = time + AGAIN_MS;
                TUNINGS.instead_of.store(now, Relaxed);
                give(c, good, 0, 0);
                LIFTED.fetch_or(1 << TUNING, Relaxed);
            }
        }

        fn search(&mut self, time: u64) {
            const TIMES: u32 = 3;
            const PAUSE_MS: u64 = 60_000;
            if self.search.is_none() {
                let Some(middle) = address(BASE.load(Relaxed) + DEFAULT_TUNING).and_then(real) else {
                    return;
                };
                if self.searched >= TIMES || time < self.search_from {
                    return;
                }
                self.searched += 1;
                self.search = Some(Search::around(middle));
            }
            let Some(found) = self.search.as_mut().and_then(Search::go_on) else {
                return;
            };
            self.search = None;
            self.search_from = time + PAUSE_MS;
            viper::log!(
                "free move      the street's tuning is {}",
                if found.is_some() { "found" } else { "nowhere to be found" }
            );
            if let Some(at) = found {
                TUNINGS.good.store(at, Relaxed);
            }
        }

        /// Says in the log what was lifted, once per place, and when the player can't move freely all the same.
        unsafe fn tell(&mut self, ped: usize, number: u32, time: u64) {
            const SECOND_MS: u64 = 1000;
            self.lifted |= LIFTED.swap(0, Relaxed);
            if time >= self.until {
                let lifted = core::mem::take(&mut self.lifted);
                self.until = time + SECOND_MS;
                if lifted & !self.told != 0 && self.lines < 40 {
                    self.lines += 1;
                    let names: Vec<&str> = (0..NAMES.len()).filter(|i| lifted >> i & 1 != 0).map(|i| NAMES[i]).collect();
                    viper::log!("free move      lifted here: {}", names.join(", "));
                    viper::log!("free move      {}", Self::facts(ped, number));
                }
                self.told = lifted;
            }

            let jumped = JUMPED.swap(false, Relaxed);
            let motion_of: unsafe extern "system" fn(u32) -> usize = game(MOTION_OF);
            if jumped && on() {
                if let Some(motion) = real(motion_of(number)) {
                    let may = read::<1>(motion + INTENT + INTENT_MAY).map_or(0, |b| b[0]);
                    let barred = word(motion + MOTION_LIMITS).is_some_and(|l| l & NO_JUMP != 0);
                    if barred || TURNED_OFF.load(Relaxed) & 1 != 0 || is_indoors(ped) && may & 1 == 0 {
                        self.slow("jump is pressed, but the game doesn't allow it", ped, number, time);
                    }
                }
            }

            // Sprint is held, the player moves, but not fast: that is for the log, to find out why.
            const LOOK_MS: u64 = 1000;
            const FAST: f32 = 2.6;
            let since = HELD_KEY.load(Relaxed);
            if since == 0 || !on() {
                self.was = None;
                return;
            }
            let at = engine::position(ped);
            match self.was {
                Some((from, when)) if time >= when + LOOK_MS => {
                    let speed = at.distance(from) * 1000.0 / (time - when) as f32;
                    if speed < FAST {
                        self.slow(
                            &format!("sprint is held, but the player moves at {speed:.1} m/s"),
                            ped,
                            number,
                            time,
                        );
                    }
                    self.was = Some((at, time));
                }
                None if time >= since + LOOK_MS => self.was = Some((at, time)),
                _ => {}
            }
        }

        unsafe fn slow(&mut self, what: &str, ped: usize, number: u32, time: u64) {
            const PAUSE_MS: u64 = 10_000;
            if self.slow_lines >= 12 || self.slow_lines != 0 && time < self.slow_at + PAUSE_MS {
                return;
            }
            (self.slow_lines, self.slow_at) = (self.slow_lines + 1, time);
            viper::log!("free move      {what}");
            viper::log!("free move      {}", Self::facts(ped, number));
        }

        /// Everything that makes the player walk, as it is now.
        unsafe fn facts(ped: usize, number: u32) -> String {
            let motion_of: unsafe extern "system" fn(u32) -> usize = game(MOTION_OF);
            let motion = motion_of(number);
            let script = read::<1>(motion + MOTION_SCRIPT).map_or(0, |b| b[0]);
            let c = Self::component(number, TUNING_SLOT);
            let now = c.and_then(|c| address(c + TUNING_NOW)).and_then(tuning).unwrap_or_default();
            format!(
                "place {:x} indoors {} rules {:x} {:x} {:x} limits {:x} may {:x} script {script} {:.2} tuning {:x} {:.1} set {:x} mission {:?} off {}",
                word(ped + PED_PLACE).unwrap_or(0),
                is_indoors(ped),
                RULES_WERE[0].load(Relaxed),
                RULES_WERE[1].load(Relaxed),
                RULES_WERE[2].load(Relaxed),
                word(motion + MOTION_LIMITS).unwrap_or(0),
                read::<1>(motion + INTENT + INTENT_MAY).map_or(0, |b| b[0]),
                f32::from_bits(word(motion + MOTION_SCRIPT_LIMIT).unwrap_or(0)),
                now.0,
                now.1,
                c.and_then(|c| address(c + TUNING_SET)).unwrap_or(0),
                in_mission(),
                TURNED_OFF.load(Relaxed),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_about_moving() {
        const LOBBY: [u32; 3] = [0x06EE_6772, 0x4BC4_C145, 0x0001_0C49];
        const STREET: [u32; 3] = [0x10EE_4E63, 0x0380_0000, 0x0000_0009];
        // The game's own bits count too, but not before it has them.
        for (game, is) in [
            ([0; 3], PLACE_BITS),
            ([u32::MAX; 3], PLACE_BITS),
            ([0x10, u32::MAX, 0x1], [0x10, 0x0021_186E, 0x0020_0081]),
        ] {
            assert_eq!(place_bits(game), is);
        }
        let left = |rules: [u32; 3]| core::array::from_fn(|i| rules[i] & !place_bits([0; 3])[i]);
        assert_eq!(left(STREET), STREET, "nothing to do in the street");
        assert_eq!(left(LOBBY), [0x06EE_6772, 0x4BC4_C101, 0x0001_0C49]);
        assert_ne!(LIMITS & NO_JUMP, 0);
    }

    #[test]
    fn speed_limits_of_scripts() {
        let on = FreeMove::default();
        let all = FreeMove { missions: true, ..on };
        let off = FreeMove { on: false, ..all };
        for (mission, held_back, lifts) in [
            (Some(false), false, true),
            (Some(false), true, true),
            (Some(true), false, false),
            (Some(true), true, false),
            // Not known: only where the place makes the player walk anyway.
            (None, false, false),
            (None, true, true),
        ] {
            assert_eq!(lifts_cap(on, 1.4, mission, held_back), lifts, "{mission:?} {held_back}");
            assert!(lifts_cap(all, 1.4, mission, held_back));
            assert!(!lifts_cap(off, 1.4, mission, held_back));
            // Fast enough, or no number.
            for limit in [3.0, 7.5, f32::NAN, f32::INFINITY] {
                assert!(!lifts_cap(all, limit, mission, held_back), "{limit}");
            }
        }
    }

    #[test]
    fn finds_the_mission_flag() {
        let code = |a: i32, b: i32| {
            let mut c = [0x38, 0x0D, 0, 0, 0, 0, 0x74, 0x06, 0x88, 0x0D, 0, 0, 0, 0, 0xC3];
            c[2..6].copy_from_slice(&a.to_le_bytes());
            c[10..14].copy_from_slice(&b.to_le_bytes());
            c
        };
        assert_eq!(mission_flag(0x1000, &code(0x500, 0x4F8)), Some(0x1506));
        assert_eq!(mission_flag(0x1000, &code(-0x500, -0x508)), Some(0xB06));
        assert_eq!(mission_flag(0x1000, &code(0x500, 0x500)), None, "two different ones");
        for at in [0, 1, 6, 7, 8, 9, 14] {
            let mut c = code(0x500, 0x4F8);
            c[at] ^= 1;
            assert_eq!(mission_flag(0x1000, &c), None, "byte {at}");
        }
    }

    #[test]
    fn finds_the_streets_tuning() {
        let mut memory = std::vec![0u8; 0x400];
        let mut put = |at: usize, v: u32| memory[at..at + 4].copy_from_slice(&v.to_le_bytes());
        // One that walks, one at an odd place, and the right one at the very end.
        put(0x40, STREET_TUNING);
        put(0x80, 1.0f32.to_bits());
        put(0x104, STREET_TUNING);
        put(0x144, SPRINTS.to_bits());
        put(0x3B8, STREET_TUNING);
        put(0x3F8, SPRINTS.to_bits());
        assert_eq!(find_tuning(&memory[..0x3F8]), None);
        assert_eq!(find_tuning(&memory[..0x3FC]), Some(0x3B8));
        assert_eq!(find_tuning(&memory), Some(0x3B8));
        for len in 0..TUNING_LEN {
            assert_eq!(find_tuning(&memory[..len]), None);
        }
    }

    #[test]
    fn a_tuning_that_sprints_instead_of_one_that_walks() {
        const OTHER: u32 = 0x1234_5678;
        let t = Tunings::new();
        // Nothing to give yet.
        assert_eq!(t.give(1, OTHER, 1.0, true, true), 1);
        assert_eq!(t.instead_of.load(Relaxed), 0);
        // Others keep theirs, but show where the street's is.
        assert_eq!(t.give(2, OTHER, 3.0, false, true), 2);
        assert_eq!(t.good.load(Relaxed), 0);
        assert_eq!(t.give(3, STREET_TUNING, 3.0, false, true), 3);
        assert_eq!(t.give(1, OTHER, 1.0, false, true), 1);
        assert_eq!(t.give(1, OTHER, 1.0, true, true), 3);
        assert_eq!(t.instead_of.load(Relaxed), 1);
        // Out again: the player has what the game wants. Another one that sprints doesn't replace the street's.
        assert_eq!(t.give(5, OTHER, 4.0, true, true), 5);
        assert_eq!((t.good.load(Relaxed), t.instead_of.load(Relaxed)), (3, 0));
        // Turned off.
        assert_eq!(t.give(1, OTHER, 1.0, true, false), 1);
        assert_eq!(t.instead_of.load(Relaxed), 0);
        t.forget();
        assert_eq!(t.give(1, OTHER, 1.0, true, true), 1);
        assert_eq!(t.give(5, OTHER, 4.0, true, true), 5);
        assert_eq!(t.give(1, OTHER, 1.0, true, true), 5, "better than none");
    }

    #[test]
    fn walks_at_home_as_outdoors() {
        const USUAL: usize = 1;
        const OUTDOORS: usize = 2;
        const HOME: usize = 3;
        let g = Gait::new();
        // Loaded at home: the usual one, until the player's own is known.
        assert_eq!(g.pick(7, HOME, USUAL, true, true, 0), USUAL);
        assert_eq!(g.pick(7, HOME, 0, true, true, 0), HOME, "no usual one: the game's");
        // Out of the door: for a moment it is still the one from home.
        for time in [100, 200, 1000] {
            assert_eq!(g.pick(7, HOME, USUAL, false, true, time), HOME);
        }
        assert_eq!(g.pick(7, OUTDOORS, USUAL, false, true, 2000), OUTDOORS);
        assert_eq!(g.pick(7, HOME, USUAL, true, true, 2100), USUAL, "not known for sure");
        assert_eq!(g.pick(7, OUTDOORS, USUAL, false, true, 3000), OUTDOORS);
        assert_eq!(g.pick(7, OUTDOORS, USUAL, false, true, 6000), OUTDOORS);
        assert_eq!(g.pick(7, HOME, USUAL, true, true, 6100), OUTDOORS);
        // Turned off, and somebody else.
        assert_eq!(g.pick(7, HOME, USUAL, true, false, 6200), HOME);
        assert_eq!(g.pick(8, HOME, USUAL, true, true, 6300), USUAL);
    }

    #[test]
    fn settings() {
        let mut set = FreeMove::default();
        assert_eq!((set.on, set.missions), (true, false));
        for s in &SWITCHES {
            let was = s.is_on(set);
            *(s.of)(&mut set) = !was;
            assert_eq!(s.is_on(set), !was);
        }
        assert_eq!((set.on, set.missions), (false, true));
        assert_eq!(SWITCHES.map(|s| s.key), ["free_move", "free_move_missions"]);
        apply(&set);
        assert!(!ON.load(Relaxed) && MISSIONS.load(Relaxed));
        apply(&FreeMove::default());
        assert!(ON.load(Relaxed) && !MISSIONS.load(Relaxed));
    }
}
