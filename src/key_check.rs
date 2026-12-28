//! Writes to the log what the game makes of each key, the first time it is used in each situation:
//!
//! `key check      on foot, Space: A -> JUMP, FRONTEND_ACCEPT`
//!
//! After pressing every key once, `viper.log` tells which ones do what they should. There is nothing
//! to turn on. The input tick picks the key and sees when its press is over ([`Watch`]); the game's
//! own thread asks the game which of its controls are pressed meanwhile ([`Listener`]).

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};

use crate::input::{has, put, KeySet};

/// The key being watched, for the game's thread: bit 16, the situation and the key. 0: none.
static KEY: AtomicU32 = AtomicU32::new(0);
/// What the mod did for it: `PAD_*` bits, then [`LT`], [`RT`], [`STICK`] and [`ACTION`].
static SENT: AtomicU32 = AtomicU32::new(0);
static STATE: AtomicU8 = AtomicU8::new(WATCHING);

const WATCHING: u8 = 0;
/// The key is up again: what is still pressed isn't its doing.
const OVER: u8 = 1;
/// It is held on, with nothing else down.
const HELD: u8 = 2;
/// Another key came in between.
const SPOILED: u8 = 3;

pub const LT: u32 = 1 << 14;
pub const RT: u32 = 1 << 15;
pub const STICK: u32 = 1 << 16;
/// One of the game's own actions, without a button.
pub const ACTION: u32 = 1 << 17;

const SITUATIONS: [&str; 7] = ["menu", "on foot", "on foot with a gun", "driving", "passenger", "phone", "flying"];
/// Scrolling, among the virtual keys (these two aren't any).
pub const SCROLL_UP: u8 = 0x00;
pub const SCROLL_DOWN: u8 = 0xFF;

/// The input tick's side.
pub struct Watch {
    /// Keys already done in each of [`SITUATIONS`].
    tried: [KeySet; SITUATIONS.len()],
    last: KeySet,
    /// The key being watched and where.
    now: Option<(usize, u8)>,
    /// What other keys pressed when it went down, and whether there were any.
    base: u32,
    others: bool,
    since: u64,
    /// The last time the key was down or something was pressed for it.
    active: u64,
}

impl Watch {
    pub const fn new() -> Self {
        Self {
            tried: [[0; 4]; SITUATIONS.len()],
            last: [0; 4],
            now: None,
            base: 0,
            others: false,
            since: 0,
            active: 0,
        }
    }

    /// One tick: the keys that are down, and what is pressed for them.
    pub fn tick(&mut self, situation: usize, down: KeySet, sent: u32, now: u64) {
        const SETTLE_MS: u64 = 100;
        let before = core::mem::replace(&mut self.last, down);
        let mut changed: KeySet = [0, 1, 2, 3].map(|i| down[i] ^ before[i]);
        let Some((place, vk)) = self.now else {
            // One key went down and nothing else changed.
            let mut keys = (0..=255u8).filter(|&vk| has(&changed, vk));
            if let (Some(vk), None) = (keys.next(), keys.next()) {
                if has(&down, vk) && !has(&self.tried[situation], vk) && KEY.load(Ordering::Acquire) == 0 {
                    put(&mut self.tried[situation], vk, true);
                    self.now = Some((situation, vk));
                    (self.others, self.since, self.active) = (before != [0; 4], now, now);
                    SENT.store(sent & !self.base, Ordering::Relaxed);
                    STATE.store(WATCHING, Ordering::Relaxed);
                    KEY.store(1 << 16 | (situation as u32) << 8 | u32::from(vk), Ordering::Release);
                    return;
                }
            }
            self.base = sent;
            return;
        };
        if KEY.load(Ordering::Acquire) == 0 {
            self.now = None;
            self.base = sent;
            return;
        }
        if STATE.load(Ordering::Relaxed) != WATCHING {
            return;
        }
        SENT.fetch_or(sent & !self.base, Ordering::Relaxed);
        put(&mut changed, vk, false);
        if has(&down, vk) || sent & !self.base != 0 {
            self.active = now;
        }
        let state = if changed != [0; 4] || self.others && now >= self.since + 3000 {
            put(&mut self.tried[place], vk, false);
            SPOILED
        } else if now >= self.active + SETTLE_MS {
            OVER
        } else if !self.others && now >= self.since + 800 {
            HELD
        } else {
            return;
        };
        STATE.store(state, Ordering::Release);
    }
}

/// The side on the game's own thread.
#[derive(Default)]
pub struct Listener {
    controls: Vec<u32>,
    seen: Vec<bool>,
}

impl Listener {
    /// Called often. `all` lists the game's controls by the hash of their name, `pressed` asks for
    /// one, `name` finds the name of a hash, `label` that of a key.
    pub fn poll(
        &mut self,
        all: impl FnOnce() -> Vec<u32>,
        pressed: impl Fn(u32) -> bool,
        name: impl Fn(u32) -> Option<&'static str>,
        label: impl Fn(u8) -> Option<&'static str>,
    ) -> Option<String> {
        let key = KEY.load(Ordering::Acquire);
        if key == 0 {
            return None;
        }
        if self.controls.is_empty() {
            self.controls = all();
        }
        self.seen.resize(self.controls.len(), false);
        let state = STATE.load(Ordering::Acquire);
        for (seen, &control) in self.seen.iter_mut().zip(&self.controls) {
            match state {
                WATCHING | HELD => *seen |= pressed(control),
                OVER => *seen &= !pressed(control),
                _ => {}
            }
        }
        if state == WATCHING {
            return None;
        }
        let line = (state != SPOILED).then(|| {
            let mut line = String::new();
            let _ = write!(
                line,
                "{}, {}:",
                SITUATIONS[(key >> 8 & 0xFF) as usize % SITUATIONS.len()],
                label(key as u8).unwrap_or("?")
            );
            let sent = SENT.load(Ordering::Relaxed);
            for (_, n) in (0u32..).zip(SENT_NAMES).filter(|(i, _)| sent >> i & 1 != 0) {
                let _ = write!(line, " {n}");
            }
            line.push_str(if sent == 0 { " not used here ->" } else { " ->" });
            let mut hits = self
                .controls
                .iter()
                .zip(&self.seen)
                .filter(|(_, seen)| **seen)
                .map(|(c, _)| *c)
                .peekable();
            if hits.peek().is_none() {
                line.push_str(" nothing in the game reacted");
            }
            for (i, c) in hits.enumerate() {
                line.push_str(if i == 0 { " " } else { ", " });
                let _ = match name(c) {
                    Some(n) => line.write_str(n.trim_start_matches("INPUT_")),
                    None => write!(line, "#{c:08x}"),
                };
            }
            line
        });
        self.seen.clear();
        KEY.store(0, Ordering::Release);
        line
    }
}

/// By bit, as in [`SENT`].
const SENT_NAMES: [&str; 18] = [
    "Menu", "View", "A", "B", "X", "Y", "Up", "Down", "Left", "Right", "LB", "RB", "LS", "RS", "LT", "RT", "stick", "action",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_gets_one_line() {
        const SPACE: u8 = 0x20;
        let set = |keys: &[u8]| {
            let mut s = [0; 4];
            keys.iter().for_each(|&vk| put(&mut s, vk, true));
            s
        };
        let (mut w, mut l, mut now) = (Watch::new(), Listener::default(), 1000);
        // One tick and one look at the game, whose controls 1 (walk), 2 and 3 (jump) are `on`.
        let mut go = |down: &[u8], sent: u32, on: &[u32]| {
            now += 33;
            w.tick(1, set(down), sent, now);
            l.poll(
                || std::vec![1, 2, 3],
                |c| on.contains(&c),
                |c| [None, Some("INPUT_WALK"), Some("INPUT_JUMP"), None][c as usize],
                |vk| (vk == SPACE).then_some("Space"),
            )
        };
        // Space while walking: what W does isn't listed.
        go(b"W", STICK, &[1]);
        assert_eq!(go(&[], 0, &[]), None);
        assert_eq!(go(b"W", STICK, &[1]), None, "another key while W was watched");
        for _ in 0..40 {
            go(b"W", STICK, &[1]);
        }
        for _ in 0..3 {
            assert_eq!(go(&[b'W', SPACE], STICK | 4, &[1, 2, 3]), None);
        }
        let line = (0..9).find_map(|_| go(b"W", STICK, &[1]));
        assert_eq!(line.as_deref(), Some("on foot, Space: A -> JUMP, #00000003"));
        // A key with no job here says so.
        go(&[], 0, &[]);
        go(b"P", 0, &[]);
        let line = (0..9).find_map(|_| go(&[], 0, &[]));
        assert_eq!(line.as_deref(), Some("on foot, ?: not used here -> nothing in the game reacted"));
        go(b"W", STICK, &[1]);
        // Once is enough.
        go(&[b'W', SPACE], STICK | 4, &[1, 2]);
        assert!((0..60).all(|_| go(b"W", STICK, &[1]).is_none()));
    }
}
