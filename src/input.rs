//! Between the keyboard and [`crate::kbm`]: which keys count as down, and which controller input
//! is really a controller's.
//!
//! * [`Messages`] and [`Keys`]: every press counts once, also one shorter than an input tick, one a
//!   launcher hides from `GetAsyncKeyState`, and the numpad with Num Lock off.
//! * [`Places`]: a key that is down keeps doing what it did when it was pressed, as a button on a
//!   controller does. The Esc that opened the pause menu must not close it again, and the click that
//!   closed the phone must not shoot.
//! * [`AltTab`]: Alt+Tab is Windows', not the game's.
//! * [`Scroll`]: every notch of the wheel is one press.
//! * [`gate`]: launchers turn keys into controller buttons themselves. When one of our keys is
//!   down, what starts on the controller is that copy, not a controller.
//!
//! Nothing here calls Windows or the game, so all of it is tested on any computer.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

/// One bit per Win32 virtual key.
pub type KeySet = [u64; 4];

#[inline]
pub fn has(set: &KeySet, vk: u8) -> bool {
    set[usize::from(vk >> 6)] >> (vk & 63) & 1 != 0
}

#[inline]
pub fn put(set: &mut KeySet, vk: u8, on: bool) {
    let (word, bit) = (&mut set[usize::from(vk >> 6)], 1u64 << (vk & 63));
    if on {
        *word |= bit;
    } else {
        *word &= !bit;
    }
}

struct Shared([AtomicU64; 4]);

impl Shared {
    const fn new() -> Self {
        Self([const { AtomicU64::new(0) }; 4])
    }
    fn put(&self, vk: u8, on: bool) {
        let (word, bit) = (&self.0[usize::from(vk >> 6)], 1u64 << (vk & 63));
        if on {
            word.fetch_or(bit, Relaxed);
        } else {
            word.fetch_and(!bit, Relaxed);
        }
    }
    fn has(&self, vk: u8) -> bool {
        self.0[usize::from(vk >> 6)].load(Relaxed) >> (vk & 63) & 1 != 0
    }
    fn take(&self, vk: u8) -> bool {
        let bit = 1u64 << (vk & 63);
        self.0[usize::from(vk >> 6)].fetch_and(!bit, Relaxed) & bit != 0
    }
    fn clear(&self) {
        self.0.iter().for_each(|w| w.store(0, Relaxed));
    }
}

const NUMPAD0: u8 = 0x60;

/// The numpad key that sends this cursor key while Num Lock is off or Shift is down, and its scan code.
const fn numpad_of(vk: u8) -> Option<(u8, isize)> {
    Some(match vk {
        0x2D => (NUMPAD0, 0x52),
        0x23 => (NUMPAD0 + 1, 0x4F),
        0x28 => (NUMPAD0 + 2, 0x50),
        0x22 => (NUMPAD0 + 3, 0x51),
        0x25 => (NUMPAD0 + 4, 0x4B),
        0x0C => (NUMPAD0 + 5, 0x4C),
        0x27 => (NUMPAD0 + 6, 0x4D),
        0x24 => (NUMPAD0 + 7, 0x47),
        0x26 => (NUMPAD0 + 8, 0x48),
        0x21 => (NUMPAD0 + 9, 0x49),
        0x2E => (0x6E, 0x53),
        _ => return None,
    })
}

/// What the game window's messages say about the keys. The window's thread writes, the input tick
/// reads.
pub struct Messages {
    down: Shared,
    /// Went down since the tick last looked.
    hit: Shared,
    /// Cursor keys that are down because of the numpad.
    from_numpad: Shared,
    /// Key messages do arrive here.
    alive: AtomicBool,
}

impl Messages {
    pub const fn new() -> Self {
        Self {
            down: Shared::new(),
            hit: Shared::new(),
            from_numpad: Shared::new(),
            alive: AtomicBool::new(false),
        }
    }

    /// A `WM_(SYS)KEYDOWN` or `WM_(SYS)KEYUP`.
    pub fn key(&self, vk: usize, lparam: isize, down: bool) {
        self.alive.store(true, Relaxed);
        let (scan, extended, repeat) = (lparam >> 16 & 0xFF, lparam >> 24 & 1 != 0, lparam >> 30 & 1 != 0);
        let Ok(vk) = u8::try_from(vk) else { return };
        let vk = match vk {
            0x10 => 0xA0 + u8::from(scan == 0x36),
            0x11 => 0xA2 + u8::from(extended),
            0x12 => 0xA4 + u8::from(extended),
            _ => vk,
        };
        match numpad_of(vk) {
            // The numpad sends its cursor keys without the "extended" mark.
            Some((numpad, code)) if !extended && scan == code => {
                self.from_numpad.put(vk, down);
                self.set(numpad, down, repeat);
            }
            _ => self.set(vk, down, repeat),
        }
    }

    /// Any key or button at all is down, also one the mod has no use for.
    pub fn any(&self) -> bool {
        self.down.0.iter().any(|w| w.load(Relaxed) != 0)
    }

    /// A mouse button message.
    pub fn button(&self, vk: u8, down: bool) {
        self.set(vk, down, false);
    }

    fn set(&self, vk: u8, down: bool, repeat: bool) {
        self.down.put(vk, down);
        if down && !repeat {
            self.hit.put(vk, true);
        }
    }

    /// The game lost the focus: the messages of keys let go now go elsewhere.
    pub fn clear(&self) {
        for set in [&self.down, &self.hit, &self.from_numpad] {
            set.clear();
        }
    }
}

/// A press lasts at least this long, so the game sees even the quickest one.
const SHORTEST_PRESS_MS: u64 = 40;
/// How much later than `GetAsyncKeyState` a key's message may arrive.
const MESSAGE_LATE_MS: u64 = 250;
/// How long to wait for the message that tells an arrow key from the numpad.
const NUMPAD_WAIT_MS: u64 = 60;

/// Which keys count as down, from both sources.
pub struct Keys {
    /// Down for the game on the last tick.
    down: KeySet,
    /// `GetAsyncKeyState` had it down on the last tick.
    polled: KeySet,
    /// Only the messages know about this press.
    hidden: KeySet,
    /// `GetAsyncKeyState` showed the press first: its message is still to come.
    expected: KeySet,
    /// A second press came before the game could see the first one end.
    owed: KeySet,
    /// When the press began, by the caller's clock.
    since: [u64; 256],
}

impl Keys {
    pub const fn new() -> Self {
        Self {
            down: [0; 4],
            polled: [0; 4],
            hidden: [0; 4],
            expected: [0; 4],
            owed: [0; 4],
            since: [0; 256],
        }
    }

    /// Forgets everything: the keyboard belongs to another window.
    pub fn away(&mut self) {
        (self.down, self.polled, self.hidden, self.expected, self.owed) = ([0; 4], [0; 4], [0; 4], [0; 4], [0; 4]);
    }

    /// One key on this tick.
    pub fn key(&mut self, vk: u8, polled: bool, m: &Messages, now: u64) -> bool {
        let i = usize::from(vk);
        // With Num Lock off the numpad sends arrow keys: those aren't arrows.
        let mut polled = polled && (!m.from_numpad.has(vk) || m.down.has(vk));
        let was_polled = has(&self.polled, vk);
        let was_down = has(&self.down, vk);
        let mut hit = m.hit.take(vk);
        if polled && !was_polled && !hit && m.alive.load(Relaxed) && numpad_of(vk).is_some() && !m.down.has(vk) {
            // An arrow or the numpad: the message is about to say.
            if !has(&self.expected, vk) {
                put(&mut self.expected, vk, true);
                self.since[i] = now;
            }
            if now < self.since[i] + NUMPAD_WAIT_MS {
                return false;
            }
        }
        if !polled && !hit && numpad_of(vk).is_some() && !was_polled && !was_down {
            put(&mut self.expected, vk, false);
        }
        let mut edge = false;
        if polled && !was_polled {
            // The two sources tell of the same press, in either order.
            if has(&self.hidden, vk) {
                put(&mut self.hidden, vk, false);
            } else {
                edge = true;
                put(&mut self.expected, vk, !hit);
            }
            hit = false;
        } else if hit && has(&self.expected, vk) {
            put(&mut self.expected, vk, false);
            hit = now >= self.since[i] + MESSAGE_LATE_MS;
        }
        if hit {
            edge = true;
            put(&mut self.hidden, vk, !polled);
        }
        put(&mut self.polled, vk, polled);
        if !m.down.has(vk) {
            put(&mut self.hidden, vk, false);
        }
        polled |= has(&self.hidden, vk);
        edge |= has(&self.owed, vk);
        put(&mut self.owed, vk, edge && was_down);
        let down = if edge && was_down {
            // Up for one tick, so the game sees two presses.
            false
        } else if edge {
            self.since[i] = now;
            true
        } else {
            polled || was_down && now < self.since[i] + SHORTEST_PRESS_MS
        };
        put(&mut self.down, vk, down);
        down
    }
}

/// What a key does depends on this.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Place {
    /// Another window is in front, or our own menu.
    #[default]
    Elsewhere,
    Menu,
    Foot,
    Driver,
    Passenger,
    /// At the controls of an aircraft.
    Pilot,
}

/// Where a key was pressed: the place and, in the low four bits, what else decides its job.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Home(u8);

impl Home {
    /// Not in the game, or the press is over.
    const NOWHERE: Self = Self(0);
    /// Pressed for something on screen (a gun to pick up): over when that is gone.
    pub const WHILE_SHOWN: u8 = 1;

    pub const fn new(place: Place, more: u8) -> Self {
        Self((place as u8) << 4 | more & 15)
    }

    pub const fn place(self) -> Place {
        match self.0 >> 4 {
            1 => Place::Menu,
            2 => Place::Foot,
            3 => Place::Driver,
            4 => Place::Passenger,
            5 => Place::Pilot,
            _ => Place::Elsewhere,
        }
    }

    pub const fn more(self) -> u8 {
        self.0 & 15
    }
}

/// How a key takes a change of place while it is down.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Walking, driving, running: goes on with what it does in the new place.
    Move,
    /// Aiming, shooting: does nothing elsewhere, and goes on when its place is back.
    Hold,
    /// Keeps its button down until it is let go, and does nothing new.
    Press,
}

/// The keys that act.
#[derive(Default)]
pub struct Acting {
    /// With what they mean here.
    pub here: KeySet,
    /// With what they meant where they were pressed.
    pub kept: [(Home, KeySet); 4],
}

/// Keeps every key to the place it was pressed in.
pub struct Places {
    home: [Home; 256],
    /// What the key was there.
    kind: [Kind; 256],
    last: KeySet,
    here: Place,
    /// The game got the focus back.
    back_at: u64,
}

/// A mouse press this soon after the game came to the front is the click that brought it there.
const FOCUS_CLICK_MS: u64 = 150;

impl Places {
    pub const fn new() -> Self {
        Self {
            home: [Home::NOWHERE; 256],
            kind: [Kind::Press; 256],
            last: [0; 4],
            here: Place::Elsewhere,
            back_at: 0,
        }
    }

    /// Sorts the keys of `down`. `about(vk)` gives a key's [`Kind`] in `here` and what else its job
    /// depends on now (see [`Home`]).
    pub fn settle(&mut self, here: Place, down: KeySet, now: u64, about: impl Fn(u8) -> (Kind, u8)) -> Acting {
        let arrived = self.here == Place::Elsewhere && here != Place::Elsewhere;
        if arrived {
            self.back_at = now;
        }
        self.here = here;
        let mut act = Acting::default();
        for word in 0..4u8 {
            let mut left = down[usize::from(word)];
            while left != 0 {
                let vk = word << 6 | left.trailing_zeros() as u8;
                left &= left - 1;
                let i = usize::from(vk);
                let (kind, more) = about(vk);
                let code = Home::new(here, more);
                if !has(&self.last, vk) {
                    // What was down before the game came to the front was meant for something else.
                    let old = arrived || vk < 7 && now < self.back_at + FOCUS_CLICK_MS;
                    self.home[i] = if old { Home::NOWHERE } else { code };
                    self.kind[i] = kind;
                }
                let home = self.home[i];
                if kind == Kind::Move || home == code {
                    put(&mut act.here, vk, true);
                } else if home.more() & !more & Home::WHILE_SHOWN != 0 {
                    self.home[i] = Home::NOWHERE;
                } else if home != Home::NOWHERE && self.kind[i] == Kind::Press {
                    if let Some((h, keys)) = act.kept.iter_mut().find(|(h, _)| *h == home || *h == Home::NOWHERE) {
                        *h = home;
                        put(keys, vk, true);
                    }
                }
            }
        }
        self.last = down;
        act
    }
}

const ALTS: [u8; 2] = [0xA4, 0xA5];
/// Tab, Enter, Esc and F4: with Alt they are for Windows or the launcher.
const WITH_ALT: [u8; 4] = [0x09, 0x0D, 0x1B, 0x73];
const ALT_WAIT_MS: u64 = 250;

/// Alt acts when it is let go, or after a moment: until then it may become Alt+Tab.
pub struct AltTab {
    alt: u8,
    since: Option<u64>,
    /// Alt is part of a shortcut.
    shortcut: bool,
    /// Acts until then, after a short tap.
    until: u64,
}

impl AltTab {
    pub const fn new() -> Self {
        Self {
            alt: 0,
            since: None,
            shortcut: false,
            until: 0,
        }
    }

    /// `wait`: what is on Alt mustn't start by accident.
    pub fn settle(&mut self, keys: &mut KeySet, wait: bool, now: u64) {
        let Some(alt) = ALTS.into_iter().find(|&vk| has(keys, vk)) else {
            if self.since.take().is_some_and(|t| wait && !self.shortcut && now < t + ALT_WAIT_MS) {
                self.until = now + SHORTEST_PRESS_MS;
            }
            self.shortcut = false;
            if now < self.until {
                put(keys, self.alt, true);
            }
            return;
        };
        self.alt = alt;
        let since = *self.since.get_or_insert(now);
        self.shortcut |= WITH_ALT.into_iter().any(|vk| has(keys, vk));
        if self.shortcut {
            WITH_ALT.into_iter().for_each(|vk| put(keys, vk, false));
        }
        if self.shortcut || wait && now < since + ALT_WAIT_MS {
            put(keys, alt, false);
        }
    }
}

/// Windows' size of one notch of the wheel.
const NOTCH: i32 = 120;
/// Notches kept for later: more would go on after the hand stopped.
const MOST_NOTCHES: i32 = 5;
const NOTCH_MS: u64 = 40;
/// A notch that zooms, which goes on for as long as it is held.
const ZOOM_MS: u64 = 100;

/// Plays the notches of the wheel one after the other.
pub struct Scroll {
    /// Movement that isn't a whole notch yet: some wheels turn in small steps.
    rest: i32,
    left: i32,
    now: i32,
    until: u64,
}

impl Scroll {
    pub const fn new() -> Self {
        Self {
            rest: 0,
            left: 0,
            now: 0,
            until: 0,
        }
    }

    /// Whole notches of `moved`, the wheel's movement since the last call.
    pub fn notches(&mut self, moved: i32) -> i32 {
        if moved != 0 && moved.signum() != self.rest.signum() {
            self.rest = 0;
        }
        self.rest += moved;
        let whole = self.rest / NOTCH;
        self.rest %= NOTCH;
        whole
    }

    /// What the last [`Self::tick`] gave.
    pub fn now(&self) -> i32 {
        self.now
    }

    /// 1 (up), -1 (down) or 0 on this tick.
    pub fn tick(&mut self, moved: i32, zooms: bool, now: u64) -> i32 {
        if moved != 0 {
            if moved.signum() != self.left.signum() {
                self.left = 0;
            }
            self.left = (self.left + self.notches(moved)).clamp(-MOST_NOTCHES, MOST_NOTCHES);
        }
        if self.now != 0 {
            if now < self.until {
                return self.now;
            }
            // Up for a tick between two notches.
            self.now = 0;
        } else if self.left != 0 {
            self.now = self.left.signum();
            self.left -= self.now;
            self.until = now + if zooms { ZOOM_MS } else { NOTCH_MS };
        }
        self.now
    }
}

/// Where one controller button, trigger or stick stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Gate {
    #[default]
    Up = 0,
    /// Just went down, with the keyboard in use: a key may be about to show up.
    Wait,
    /// A controller's: passes.
    Real,
    /// The launcher's copy of a key, or not meant for the game: nothing of it passes until it's up.
    Copy,
    /// Let go while waiting, and no key showed up: passes for this tick.
    Late,
}

impl Gate {
    pub const fn from(v: u8) -> Self {
        match v {
            1 => Self::Wait,
            2 => Self::Real,
            3 => Self::Copy,
            4 => Self::Late,
            _ => Self::Up,
        }
    }

    pub fn passes(self) -> bool {
        matches!(self, Self::Real | Self::Late)
    }
}

/// What decides where controller input comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Around {
    /// One of our keys is down, or was a moment ago.
    pub busy: bool,
    /// The game must not get anything now: our menu is in front.
    pub shut: bool,
    /// The keyboard or mouse is what the player uses.
    pub typing: bool,
}

/// One tick of one button, trigger or stick of the controller the launcher reports.
pub fn gate(was: Gate, down: bool, a: Around) -> Gate {
    let copy = a.busy || a.shut;
    match was {
        Gate::Wait if !down => {
            if copy {
                Gate::Up
            } else {
                Gate::Late
            }
        }
        _ if !down => Gate::Up,
        Gate::Copy => Gate::Copy,
        Gate::Real if !a.shut => Gate::Real,
        _ if copy => Gate::Copy,
        Gate::Wait => Gate::Real,
        _ if a.typing => Gate::Wait,
        _ => Gate::Real,
    }
}

/// Milliseconds that go by at most 50 a tick: when the game stands still for a moment, a hold isn't
/// over before the game has seen it.
pub struct Clock {
    now: u64,
    real: u64,
}

impl Clock {
    const STEP_MS: u64 = 50;

    pub const fn new() -> Self {
        Self { now: 1000, real: 0 }
    }

    pub fn tick(&mut self, real: u64) -> u64 {
        self.now += real.saturating_sub(self.real).min(Self::STEP_MS);
        self.real = real;
        self.now
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    /// `lparam` of a key message.
    fn lp(scan: isize, extended: bool, repeat: bool) -> isize {
        scan << 16 | isize::from(extended) << 24 | isize::from(repeat) << 30
    }

    /// One key over time. `script`: at each tick, (polled, messages before it).
    fn play(vk: u8, step: u64, script: &[(bool, &[bool])]) -> Vec<bool> {
        let (mut k, m) = (Keys::new(), Messages::new());
        script
            .iter()
            .enumerate()
            .map(|(i, (polled, messages))| {
                for &down in *messages {
                    m.key(usize::from(vk), lp(0x12, false, false), down);
                }
                k.key(vk, *polled, &m, 1000 + i as u64 * step)
            })
            .collect()
    }

    fn presses(v: &[bool]) -> usize {
        v.iter()
            .zip(core::iter::once(&false).chain(v))
            .filter(|(now, before)| **now && !**before)
            .count()
    }

    const NONE: &[bool] = &[];
    const DOWN: &[bool] = &[true];
    const UP: &[bool] = &[false];
    const TAP: &[bool] = &[true, false];

    #[test]
    fn every_press_counts_once() {
        const E: u8 = b'E';
        // An ordinary press, its messages on time or a tick or two late.
        let ordinary = [
            play(
                E,
                33,
                &[
                    (false, NONE),
                    (true, DOWN),
                    (true, NONE),
                    (true, NONE),
                    (false, UP),
                    (false, NONE),
                    (false, NONE),
                ],
            ),
            play(
                E,
                33,
                &[
                    (false, NONE),
                    (true, NONE),
                    (true, DOWN),
                    (true, NONE),
                    (false, NONE),
                    (false, UP),
                    (false, NONE),
                ],
            ),
            play(
                E,
                16,
                &[
                    (false, NONE),
                    (true, NONE),
                    (true, NONE),
                    (true, DOWN),
                    (false, NONE),
                    (false, NONE),
                    (false, UP),
                ],
            ),
            // Only one of the two sources works.
            play(
                E,
                33,
                &[
                    (false, NONE),
                    (true, NONE),
                    (true, NONE),
                    (true, NONE),
                    (false, NONE),
                    (false, NONE),
                    (false, NONE),
                ],
            ),
            play(
                E,
                33,
                &[
                    (false, NONE),
                    (false, DOWN),
                    (false, NONE),
                    (false, NONE),
                    (false, UP),
                    (false, NONE),
                    (false, NONE),
                ],
            ),
        ];
        for (i, v) in ordinary.iter().enumerate() {
            assert_eq!(presses(v), 1, "{i}: {v:?}");
            assert_eq!(v.iter().filter(|&&d| d).count(), 3, "{i}: {v:?}");
        }
        // Down and up again between two ticks: still long enough for the game.
        for (step, ticks) in [(33, 2), (16, 3), (8, 5)] {
            let mut script = [(false, NONE); 12];
            script[1] = (false, TAP);
            let v = play(E, step, &script);
            assert_eq!((presses(&v), v.iter().filter(|&&d| d).count()), (1, ticks), "{step}: {v:?}");
        }
        // Polling caught it, its messages came after it ended.
        assert_eq!(
            presses(&play(
                E,
                33,
                &[(true, NONE), (false, TAP), (false, NONE), (false, NONE), (false, NONE)]
            )),
            1
        );
        // Held down: the repeated messages are no new presses.
        let (mut k, m) = (Keys::new(), Messages::new());
        let held: Vec<bool> = (0..30)
            .map(|i| {
                m.key(E.into(), lp(0x12, false, i > 0), true);
                k.key(E, true, &m, 1000 + i * 33)
            })
            .collect();
        assert!(held.iter().all(|&d| d));
    }

    #[test]
    fn fast_clicks_all_count() {
        // Let go and pressed again between two ticks: polling sees one long press.
        let v = play(
            b'R',
            33,
            &[
                (true, DOWN),
                (true, &[false, true]),
                (true, NONE),
                (false, UP),
                (false, NONE),
                (false, NONE),
            ],
        );
        assert_eq!(v[..3], [true, false, true]);
        assert_eq!(presses(&v), 2);
        // Three quick clicks, each shorter than a tick.
        let v = play(
            b'R',
            33,
            &[
                (false, TAP),
                (false, NONE),
                (false, TAP),
                (false, NONE),
                (false, NONE),
                (false, TAP),
                (false, NONE),
                (false, NONE),
                (false, NONE),
            ],
        );
        assert_eq!(presses(&v), 3, "{v:?}");
        // The second one already over when the first has been seen to end.
        let v = play(b'R', 33, &[(false, TAP), (false, TAP), (false, NONE), (false, NONE), (false, NONE)]);
        assert_eq!(presses(&v), 2, "{v:?}");
    }

    #[test]
    fn left_and_right_keys_and_the_numpad_are_told_apart() {
        let down = |vk: usize, lparam: isize| -> Vec<u8> {
            let m = Messages::new();
            m.key(vk, lparam, true);
            let v = (0..=255).filter(|&k| m.down.has(k)).collect();
            m.key(vk, lparam, false);
            assert!((0..=255).all(|k| !m.down.has(k) && !m.from_numpad.has(k)));
            v
        };
        assert_eq!(down(0x10, lp(0x2A, false, false)), [0xA0]);
        assert_eq!(down(0x10, lp(0x36, false, false)), [0xA1]);
        assert_eq!(down(0x11, lp(0x1D, false, false)), [0xA2]);
        assert_eq!(down(0x11, lp(0x1D, true, false)), [0xA3]);
        assert_eq!(down(0x12, lp(0x38, false, false)), [0xA4]);
        assert_eq!(down(0x12, lp(0x38, true, false)), [0xA5]);
        // Numpad 8 without Num Lock, the arrow, an arrow from a tool that gives no scan code, and
        // numpad 5 and 8.
        assert_eq!(down(0x26, lp(0x48, false, false)), [0x68]);
        assert_eq!(down(0x26, lp(0x48, true, false)), [0x26]);
        assert_eq!(down(0x26, 0), [0x26]);
        assert_eq!(down(0x0C, lp(0x4C, false, false)), [0x65]);
        assert_eq!(down(0x68, lp(0x48, false, false)), [0x68]);
        assert_eq!(down(0x1_0000, 0), []);
    }

    #[test]
    fn the_numpad_never_presses_an_arrow() {
        // Num Lock off, numpad 8. `GetAsyncKeyState` shows the up arrow, a tick before the message.
        let (mut k, m) = (Keys::new(), Messages::new());
        m.key(b'W'.into(), lp(0x11, false, false), true);
        m.key(b'W'.into(), lp(0x11, false, false), false);
        for i in 0..12u64 {
            match i {
                3 => m.key(0x26, lp(0x48, false, false), true),
                8 => m.key(0x26, lp(0x48, false, false), false),
                _ => {}
            }
            let (now, polled) = (1000 + i * 33, (2..8).contains(&i));
            assert!(!k.key(0x26, polled, &m, now), "the arrow, tick {i}");
            assert_eq!(k.key(0x68, false, &m, now), (3..8).contains(&i), "numpad 8, tick {i}");
        }
        // The real arrow: at once with its message, a moment later when that doesn't come, and at
        // once where no key has a message.
        let (mut k, m) = (Keys::new(), Messages::new());
        m.key(0x26, lp(0x48, true, false), true);
        assert!(k.key(0x26, true, &m, 1000));
        let run = |alive: bool| -> Vec<bool> {
            let (mut k, m) = (Keys::new(), Messages::new());
            m.alive.store(alive, Relaxed);
            (0..6).map(|i| k.key(0x26, i > 0, &m, 1000 + i * 33)).collect()
        };
        assert_eq!(run(true), [false, false, false, true, true, true]);
        assert_eq!(run(false), [false, true, true, true, true, true]);
    }

    const LMB: u8 = 0x01;
    const RMB: u8 = 0x02;
    const ESC: u8 = 0x1B;

    fn set(keys: &[u8]) -> KeySet {
        let mut s = [0; 4];
        keys.iter().for_each(|&vk| put(&mut s, vk, true));
        s
    }

    /// Each step a fifth of a second after the last: the place and the keys that are down. Gives the
    /// keys that act there and those that keep what they did elsewhere.
    struct Play(Places, u64);

    impl Play {
        fn new() -> Self {
            let mut p = Self(Places::new(), 0);
            p.go(Place::Foot, 0, &[]);
            p
        }
        fn go(&mut self, here: Place, more: u8, keys: &[u8]) -> (Vec<u8>, Vec<(Place, u8, u8)>) {
            self.1 += 200;
            let act = self.0.settle(here, set(keys), self.1, |vk| {
                let kind = match vk {
                    b'W' if here != Place::Menu => Kind::Move,
                    RMB => Kind::Hold,
                    _ => Kind::Press,
                };
                (kind, more)
            });
            let list = |s: KeySet| (0..=255u8).filter(move |&k| has(&s, k));
            let kept = act
                .kept
                .into_iter()
                .flat_map(|(h, s)| list(s).map(move |k| (h.place(), h.more(), k)));
            (list(act.here).collect(), kept.collect())
        }
    }

    #[test]
    fn a_key_keeps_doing_what_it_did_when_it_was_pressed() {
        use Place::*;
        let mut p = Play::new();
        let none = || (alloc::vec![], alloc::vec![]);
        assert_eq!(p.go(Foot, 0, &[ESC, b'W', RMB]), (alloc::vec![RMB, ESC, b'W'], alloc::vec![]));
        // Esc opened the menu. Until it is let go it is still that press, not the one that closes it,
        // and what was held for walking and aiming does nothing in there.
        assert_eq!(p.go(Menu, 0, &[ESC, b'W', RMB]), (alloc::vec![], alloc::vec![(Foot, 0, ESC)]));
        assert_eq!(p.go(Menu, 0, &[b'W', RMB]), none());
        assert_eq!(p.go(Menu, 0, &[ESC, b'W', RMB]), (alloc::vec![ESC], alloc::vec![]));
        // Closed: walking and aiming go on.
        assert_eq!(
            p.go(Foot, 0, &[ESC, b'W', RMB]),
            (alloc::vec![RMB, b'W'], alloc::vec![(Menu, 0, ESC)])
        );
        assert_eq!(p.go(Foot, 0, &[]), none());
        // Moving through a menu and walking on when it closes.
        assert_eq!(p.go(Menu, 0, b"W").0, [b'W']);
        assert_eq!(p.go(Foot, 0, b"W").0, [b'W']);
        // F gets in, and isn't the F that gets out.
        p.go(Foot, 0, &[]);
        assert_eq!(p.go(Foot, 0, b"F").0, [b'F']);
        assert_eq!(p.go(Passenger, 0, b"F").1, [(Foot, 0, b'F')]);
        assert_eq!(p.go(Driver, 0, b"F").1, [(Foot, 0, b'F')]);
        assert_eq!(p.go(Driver, 0, &[]), none());
        assert_eq!(p.go(Driver, 0, b"F").0, [b'F']);
    }

    #[test]
    fn a_change_around_a_key_does_not_change_its_job() {
        // The phone comes up while Tab is down, and goes away again.
        let mut p = Play::new();
        assert_eq!(p.go(Place::Foot, 0, &[9]).0, [9]);
        assert_eq!(p.go(Place::Foot, 4, &[9]).1, [(Place::Foot, 0, 9)]);
        assert_eq!(p.go(Place::Foot, 0, &[9]).0, [9]);
        // E picks up a gun. The prompt goes: over, also when the next one shows up.
        p.go(Place::Foot, 0, &[]);
        assert_eq!(p.go(Place::Foot, Home::WHILE_SHOWN, b"E").0, [b'E']);
        assert_eq!(p.go(Place::Foot, 0, b"E"), (alloc::vec![], alloc::vec![]));
        assert_eq!(p.go(Place::Foot, Home::WHILE_SHOWN, b"E"), (alloc::vec![], alloc::vec![]));
        p.go(Place::Foot, 0, &[]);
        assert_eq!(p.go(Place::Foot, 0, b"E").0, [b'E']);
        assert_eq!(p.go(Place::Foot, Home::WHILE_SHOWN, b"E").1, [(Place::Foot, 0, b'E')]);
    }

    #[test]
    fn what_brought_the_game_to_the_front_does_nothing_in_it() {
        let mut p = Places::new();
        let mut go = |here, keys: &[u8], now| {
            let act = p.settle(here, set(keys), now, |vk| (if vk == b'W' { Kind::Move } else { Kind::Press }, 0));
            assert!(act.kept.iter().all(|k| k.1 == [0; 4]));
            act.here
        };
        // The click on the game's window, W still down, and a click that comes a moment late.
        assert_eq!(go(Place::Foot, &[LMB, b'W'], 1000), set(b"W"));
        assert_eq!(go(Place::Foot, &[LMB, b'W'], 1033), set(b"W"));
        assert_eq!(go(Place::Menu, &[LMB], 1050), set(&[]));
        assert_eq!(go(Place::Foot, &[], 1066), set(&[]));
        assert_eq!(go(Place::Foot, &[LMB], 1099), set(&[]));
        assert_eq!(go(Place::Foot, &[], 1200), set(&[]));
        assert_eq!(go(Place::Foot, &[LMB], 1300), set(&[LMB]));
        // Away with Esc down and back.
        assert_eq!(
            Places::new().settle(Place::Menu, set(&[ESC]), 2000, |_| (Kind::Press, 0)).here,
            set(&[])
        );
    }

    #[test]
    fn alt_tab_is_not_for_the_game() {
        const ALT: u8 = 0xA4;
        const TAB: u8 = 0x09;
        // When Alt acts, over ticks of 33 ms; `keys(i)` are the keys down at tick i.
        let run = |wait: bool, keys: &dyn Fn(usize) -> Vec<u8>| -> (Vec<usize>, bool) {
            let (mut a, mut tab) = (AltTab::new(), false);
            let alt = (0..20)
                .filter(|&i| {
                    let mut k = set(&keys(i));
                    a.settle(&mut k, wait, 1000 + i as u64 * 33);
                    tab |= has(&k, TAB);
                    has(&k, ALT)
                })
                .collect();
            (alt, tab)
        };
        let only = |on: bool, vk: u8| if on { alloc::vec![vk] } else { Vec::new() };
        // A tap acts when it ends, a long press after a quarter of a second, once.
        assert_eq!(run(true, &|i| only(i < 3, ALT)).0, [3, 4]);
        assert_eq!(run(true, &|i| only(i < 14, ALT)).0, (8..14).collect::<Vec<_>>());
        // Alt+Tab: neither key.
        let both = |i: usize| match i {
            0..2 => alloc::vec![ALT],
            2..4 => alloc::vec![ALT, TAB],
            4..6 => alloc::vec![ALT],
            _ => Vec::new(),
        };
        assert_eq!(run(true, &both), (alloc::vec![], false));
        // Something else on Alt acts at once, and Tab alone is the weapon wheel.
        assert_eq!(run(false, &|i| only(i < 3, ALT)).0, [0, 1, 2]);
        assert!(run(true, &|i| only(i < 3, TAB)).1);
    }

    #[test]
    fn every_notch_of_the_wheel_is_one_press() {
        let run = |moves: &[(usize, i32)], zooms: bool, step: u64| -> Vec<i32> {
            let mut s = Scroll::new();
            (0..120)
                .map(|i| s.tick(moves.iter().filter(|m| m.0 == i).map(|m| m.1).sum(), zooms, 1000 + i as u64 * step))
                .collect()
        };
        let count = |v: &[i32], dir: i32| {
            let v: Vec<bool> = v.iter().map(|&x| x == dir).collect();
            presses(&v)
        };
        for step in [8, 16, 33, 50] {
            for zooms in [false, true] {
                let v = run(&[(1, 120)], zooms, step);
                assert_eq!((count(&v, 1), count(&v, -1), v[1]), (1, 0, 1));
                assert_eq!(count(&run(&[(1, 360)], zooms, step), 1), 3, "three notches at once");
                assert_eq!(count(&run(&[(1, -120), (2, -120)], zooms, step), -1), 2);
                assert!(run(&[(1, 5000)], zooms, step)[100..].iter().all(|&x| x == 0), "it ends");
                // A wheel that turns in small steps: one press a notch, not one a step.
                let fine: Vec<(usize, i32)> = (0..16).map(|i| (i, 15)).collect();
                assert_eq!(count(&run(&fine, zooms, step), 1), 2);
            }
        }
        // Turned back: the old direction stops.
        let v = run(&[(1, 600), (3, -120)], false, 33);
        assert_eq!(count(&v, -1), 1);
        assert!(count(&v, 1) <= 2, "{v:?}");
    }

    #[test]
    fn launcher_copies_are_told_from_a_controller() {
        let idle = Around::default();
        let typing = Around { typing: true, ..idle };
        let busy = Around {
            busy: true,
            typing: true,
            ..idle
        };
        let shut = Around { shut: true, ..idle };
        // What passes at each tick.
        let run = |ticks: &[(bool, Around)]| -> Vec<bool> {
            let mut g = Gate::Up;
            ticks
                .iter()
                .map(|&(down, a)| {
                    g = gate(g, down, a);
                    assert_eq!(Gate::from(g as u8), g);
                    g.passes()
                })
                .collect()
        };
        let (on, off) = (true, false);
        // A controller, nothing on the keyboard: at once, and as long as it is down.
        assert_eq!(run(&[(on, idle), (on, idle), (off, idle)]), [on, on, off]);
        // Also when a key goes down later.
        assert_eq!(run(&[(on, idle), (on, busy), (on, busy)]), [on, on, on]);
        // The copy of a key: never, however long it lasts.
        assert_eq!(run(&[(on, busy), (on, busy), (on, typing), (on, typing), (off, typing)]), [off; 5]);
        // The key shows up a tick after its copy.
        assert_eq!(run(&[(on, typing), (on, busy), (on, busy), (off, typing)]), [off; 4]);
        assert_eq!(run(&[(on, typing), (off, busy), (off, typing)]), [off; 3]);
        // A controller while the keyboard is in use: one tick later, and even a quick press arrives.
        assert_eq!(run(&[(on, typing), (on, typing), (on, typing), (off, typing)]), [off, on, on, off]);
        assert_eq!(run(&[(on, typing), (off, typing), (off, typing)]), [off, on, off]);
        // Our menu in front: nothing, not even what was down already, until it is let go.
        assert_eq!(
            run(&[(on, idle), (on, shut), (on, idle), (off, idle), (on, idle)]),
            [on, off, off, off, on]
        );
    }

    #[test]
    fn a_freeze_does_not_use_up_a_hold() {
        let mut c = Clock::new();
        let start = c.tick(5_000_000);
        assert_eq!(c.tick(5_000_033) - start, 33);
        assert_eq!(c.tick(5_000_733) - start, 83, "a freeze of 700 ms counts as one slow frame");
        assert_eq!(c.tick(5_000_000) - start, 83, "never backwards");
    }
}
