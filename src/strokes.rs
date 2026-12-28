//! The keystrokes overlay without its window: which keys it shows, what they say and how they light up.
//! The window that draws it is `window::win::overlay`.

use alloc::vec::Vec;

use crate::board::key_label;
use crate::kbm::{Bind, KeyBindings, PlayContext};
use crate::menu_ui::PRESSABLE;

/// The overlay's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strokes {
    pub on: bool,
    /// In `SIZES`.
    pub size: usize,
    /// In `CORNERS`.
    pub corner: usize,
}

pub const SIZES: [(&str, f32); 3] = [("Small", 0.8), ("Medium", 1.0), ("Large", 1.3)];
/// GTA has its map at the bottom left, so that isn't the first choice.
pub const CORNERS: [&str; 4] = ["Bottom right", "Bottom left", "Top left", "Top right"];

impl Strokes {
    pub const OFF: Self = Self {
        on: false,
        size: 1,
        corner: 0,
    };

    /// From the settings file; what it doesn't know stays as it is by default.
    pub fn parse(on: bool, size: &str, corner: &str) -> Self {
        let is = |name: &str, text: &str| name.eq_ignore_ascii_case(text.trim());
        Self {
            on,
            size: SIZES.iter().position(|s| is(s.0, size)).unwrap_or(Self::OFF.size),
            corner: CORNERS.iter().position(|c| is(c, corner)).unwrap_or(Self::OFF.corner),
        }
    }

    pub fn size_name(&self) -> &'static str {
        SIZES[self.size].0
    }

    pub fn corner_name(&self) -> &'static str {
        CORNERS[self.corner]
    }

    fn at_top(&self) -> bool {
        self.corner >= 2
    }

    /// Where it goes on a game window (left, top, right, bottom), and the scale of the layout.
    pub fn place(&self, [l, t, r, b]: [i32; 4]) -> ([i32; 4], f32) {
        let s = (((r - l) as f32 / 1920.0).min((b - t) as f32 / 1080.0) * SIZES[self.size].1).max(0.3);
        let of = |v: f32| ((v + 2.0 * PAD) * s) as i32;
        let (w, h, gap) = (of(WIDTH), of(HEIGHT), ((MARGIN - PAD) * s) as i32);
        let x = if matches!(self.corner, 1 | 2) { l + gap } else { r - gap - w };
        let y = if self.at_top() { t + gap } else { b - gap - h };
        ([x, y, w, h], s)
    }
}

/// Of the keys, on a 1920x1080 screen.
pub const WIDTH: f32 = 210.0;
pub const HEIGHT: f32 = 378.0;
/// Room around them in the window, for their shadow and light.
pub const PAD: f32 = 8.0;
const MARGIN: f32 = 24.0;
const GAP: f32 = 6.0;
const KEY: f32 = 66.0;
const LOW: f32 = 54.0;
const HALF: f32 = (WIDTH - GAP) / 2.0;

const FIXED: [(Bind, &str); 9] = [
    (Bind::W, "W"),
    (Bind::A, "A"),
    (Bind::S, "S"),
    (Bind::D, "D"),
    (Bind::Shift, "Shift"),
    (Bind::Ctrl, "Ctrl"),
    (Bind::Space, "Space"),
    (Bind::Lmb, "LMB"),
    (Bind::Rmb, "RMB"),
];

/// A key lights up and goes dark over this long, in milliseconds.
const RISE: f32 = 40.0;
const FALL: f32 = 160.0;
/// How long the last other key takes to come, stays after it is let go, and takes to vanish.
const COME: f32 = 110.0;
const STAY: f32 = 700.0;
const VANISH: f32 = 220.0;

/// What the player is doing, as far as keys mean something else there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    pub ctx: PlayContext,
    pub phone: bool,
    /// The aim key is held.
    pub aiming: bool,
}

/// One key as it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub at: [f32; 4],
    pub name: &'static str,
    pub label: &'static str,
    /// 0: up, 1: down.
    pub lit: f32,
    pub alpha: f32,
    /// The name and what it does next to each other.
    pub wide: bool,
}

/// Starts and ends slowly.
fn ease(v: f32) -> f32 {
    v * v * (3.0 - 2.0 * v)
}

/// The light of one key. It gets as bright for a quick tap as for a long press.
#[derive(Clone, Copy, Default)]
struct Light {
    level: f32,
    rising: bool,
}

impl Light {
    fn step(&mut self, dt: f32, down: bool) {
        self.rising |= down;
        if self.rising {
            self.level = (self.level + dt / RISE).min(1.0);
            self.rising = down || self.level < 1.0;
        } else {
            self.level = (self.level - dt / FALL).max(0.0);
        }
    }
}

/// How far every key is lit.
#[derive(Default)]
pub struct Shown {
    lights: [Light; FIXED.len()],
    /// The others that were down last time, by their place in `PRESSABLE`.
    others: u128,
    last: Option<Other>,
}

struct Other {
    key: Bind,
    light: Light,
    /// Milliseconds since it came, and since it was let go.
    age: f32,
    gone: f32,
}

impl Shown {
    /// Moves on by `dt` milliseconds. `wheel`: the way it was just turned.
    pub fn step(&mut self, dt: f32, down: impl Fn(Bind) -> bool, wheel: Option<Bind>, k: &KeyBindings, scene: Scene) {
        // Only keys that do something: this isn't there to show what someone types.
        let useful = |b: Bind| key_label(k, b, scene).is_some();
        let mut others = 0;
        let (mut new, mut held) = (None, None);
        for (i, &b) in PRESSABLE.iter().enumerate() {
            if FIXED.iter().any(|f| f.0 == b) || !down(b) {
                continue;
            }
            others |= 1 << i;
            if useful(b) {
                held = Some(b);
                if self.others & 1 << i == 0 {
                    new = held;
                }
            }
        }
        self.others = others;
        // Once the newest is let go, one that is still held shows again.
        let up = self.last.as_ref().is_none_or(|o| !down(o.key));
        if let Some(key) = new.or(held.filter(|_| up)) {
            self.put(key, Light::default());
        }
        if let Some(key) = wheel.filter(|&b| useful(b)) {
            // Turned, not held: a flash.
            self.put(key, Light { level: 1.0, rising: true });
        }
        for (light, (b, _)) in self.lights.iter_mut().zip(FIXED) {
            light.step(dt, down(b));
        }
        if let Some(o) = &mut self.last {
            let down = down(o.key);
            o.light.step(dt, down);
            o.age += dt;
            o.gone = if down { 0.0 } else { o.gone + dt };
            if o.gone >= STAY + VANISH {
                self.last = None;
            }
        }
    }

    /// Shows another key there. Its box only comes in if there was none.
    fn put(&mut self, key: Bind, light: Light) {
        let age = self.last.as_ref().map_or(0.0, |o| o.age);
        self.last = Some(Other {
            key,
            light,
            age,
            gone: 0.0,
        });
    }

    pub fn cells(&self, k: &KeyBindings, scene: Scene, s: Strokes) -> Vec<Cell> {
        // The key that comes and goes is on the side away from the edge of the screen.
        let top = if s.at_top() { 0.0 } else { LOW + GAP };
        let col = |i: usize| i as f32 * (KEY + GAP);
        let low = top + 2.0 * (KEY + GAP);
        let step = LOW + GAP;
        let places = [
            [col(1), top, KEY, KEY],
            [col(0), top + KEY + GAP, KEY, KEY],
            [col(1), top + KEY + GAP, KEY, KEY],
            [col(2), top + KEY + GAP, KEY, KEY],
            [0.0, low, HALF, LOW],
            [HALF + GAP, low, HALF, LOW],
            [0.0, low + step, WIDTH, LOW],
            [0.0, low + 2.0 * step, HALF, LOW],
            [HALF + GAP, low + 2.0 * step, HALF, LOW],
        ];
        let mut out: Vec<Cell> = FIXED
            .iter()
            .zip(places)
            .zip(self.lights)
            .map(|((&(b, name), at), light)| Cell {
                at,
                name,
                label: key_label(k, b, scene).unwrap_or(""),
                lit: ease(light.level),
                alpha: 1.0,
                wide: false,
            })
            .collect();
        if let Some(o) = &self.last {
            let come = ease((o.age / COME).min(1.0));
            // It slides out from behind the others.
            let slide = (1.0 - come) * GAP;
            let y = if s.at_top() { HEIGHT - LOW - slide } else { slide };
            out.push(Cell {
                at: [0.0, y, WIDTH, LOW],
                name: match o.key {
                    Bind::WheelUp => "Scroll up",
                    Bind::WheelDown => "Scroll down",
                    b => crate::board::key_name(b),
                },
                label: key_label(k, o.key, scene).unwrap_or(""),
                lit: ease(o.light.level),
                alpha: come * ease((1.0 - (o.gone - STAY) / VANISH).clamp(0.0, 1.0)),
                wide: true,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu_ui::gta_v;

    const FOOT: Scene = Scene {
        ctx: PlayContext::OnFoot {
            armed: false,
            scoped: false,
        },
        phone: false,
        aiming: false,
    };
    const GUN: Scene = Scene {
        ctx: PlayContext::OnFoot {
            armed: true,
            scoped: false,
        },
        ..FOOT
    };
    const fn car(is_driver: bool) -> Scene {
        riding(is_driver, 0)
    }
    /// In a vehicle of the game's `kind`: 1 is a plane, 5 a helicopter, 7 a motorbike, 8 a bicycle.
    const fn riding(is_driver: bool, vehicle_kind: u8) -> Scene {
        Scene {
            ctx: PlayContext::Vehicle { is_driver, vehicle_kind },
            ..FOOT
        }
    }

    fn labels(k: &KeyBindings, scene: Scene) -> Vec<&'static str> {
        Shown::default().cells(k, scene, Strokes::OFF).iter().map(|c| c.label).collect()
    }

    #[test]
    fn says_what_the_keys_do_there() {
        let mut k = gta_v();
        assert_eq!(
            labels(&k, FOOT),
            ["Forward", "Left", "Back", "Right", "Sprint", "Crouch", "Jump", "Punch", "Lock on"]
        );
        assert_eq!(labels(&k, GUN)[7..], ["Shoot", "Aim"]);
        assert_eq!(
            labels(&k, car(true)),
            ["Gas", "Left", "Brake", "Right", "", "", "Handbrake", "Shoot", "Gun"]
        );
        assert_eq!(labels(&k, car(false)), ["", "", "", "", "", "", "", "Shoot", "Gun"]);
        for bike in [7, 8] {
            assert_eq!(labels(&k, riding(true, bike))[4..7], ["Stoppie", "Wheelie", "Handbrake"]);
        }
        assert_eq!(
            labels(&k, riding(true, 1)),
            ["Faster", "Turn L", "Slower", "Turn R", "Mouse fly", "", "", "Shoot", "Gun"]
        );
        assert_eq!(labels(&k, riding(true, 5))[..4], ["Up", "Turn L", "Down", "Turn R"]);
        assert_eq!(labels(&k, riding(false, 1)), labels(&k, car(false)), "a passenger");
        let menu = Scene {
            ctx: PlayContext::Menu,
            ..FOOT
        };
        assert_eq!(labels(&k, menu)[..4], ["Map up", "Map L", "Map dn", "Map R"]);
        let phone = Scene { phone: true, ..FOOT };
        assert_eq!(
            labels(&k, phone),
            ["Forward", "Left", "Back", "Right", "Sprint", "Crouch", "Jump", "Pick", "Back"]
        );
        // The same key, another moment.
        let aim = Scene { aiming: true, ..GUN };
        let scope = Scene {
            ctx: PlayContext::OnFoot { armed: true, scoped: true },
            ..aim
        };
        for (b, scene, want) in [
            (Bind::R, FOOT, "Punch"),
            (Bind::R, GUN, "Reload"),
            (Bind::G, GUN, "Explode"),
            (Bind::G, aim, "Shoulder"),
            (Bind::F, GUN, "Get in"),
            (Bind::F, aim, "Swap gun"),
            (Bind::WheelUp, GUN, "Next gun"),
            (Bind::WheelDown, scope, "Zoom out"),
            (Bind::WheelDown, phone, "Down"),
            (Bind::G, riding(true, 1), "Gear"),
            (Bind::F, riding(true, 5), "Get out"),
            (Bind::F, car(false), "Get out"),
            (Bind::C, car(true), "Behind"),
            (Bind::Numpad8, riding(true, 6), "Nose dn"),
            (Bind::Q, riding(true, 1), "Radio"),
        ] {
            assert_eq!(key_label(&k, b, scene), Some(want), "{b:?} {scene:?}");
        }
        for (b, scene) in [
            (Bind::O, FOOT),
            (Bind::Shift, car(true)),
            (Bind::Ctrl, car(true)),
            (Bind::H, riding(true, 1)),
            (Bind::CapsLock, riding(true, 5)),
        ] {
            assert_eq!(key_label(&k, b, scene), None, "{b:?} {scene:?}");
        }
        // The player's own keys count.
        k.jump = Bind::J;
        k.crouch = Bind::Shift;
        k.sprint = Bind::None;
        assert_eq!(labels(&k, FOOT)[4..7], ["Crouch", "", "Block"]);
    }

    #[test]
    fn lights_up_and_fades() {
        assert!(PRESSABLE.len() <= 128);
        let k = gta_v();
        let mut s = Shown::default();
        let mut step = |dt, keys: &[Bind], wheel| {
            s.step(dt, |b| keys.contains(&b), wheel, &k, GUN);
            s.cells(&k, GUN, Strokes::OFF)
        };
        assert_eq!(step(10.0, &[], None).len(), 9);
        let c = step(20.0, &[Bind::W, Bind::Shift], None);
        assert_eq!((c[0].lit, c[1].lit, c[4].lit), (0.5, 0.0, 0.5));
        // A tap that is over already still gets fully bright.
        assert_eq!(step(20.0, &[], None)[0].lit, 1.0);
        assert_eq!(step(80.0, &[], None)[0].lit, 0.5);
        assert_eq!(step(80.0, &[], None)[0].lit, 0.0);
        // Another key: comes in, stays while it is down and a bit longer, and goes.
        let c = step(55.0, &[Bind::R], None);
        assert_eq!(
            (c[9].name, c[9].label, c[9].lit, c[9].alpha, c[9].at[1]),
            ("R", "Reload", 1.0, 0.5, 3.0)
        );
        let c = step(5000.0, &[Bind::R], None);
        assert_eq!((c[9].alpha, c[9].at[1]), (1.0, 0.0));
        assert_eq!(step(600.0, &[], None)[9].alpha, 1.0);
        let c = step(210.0, &[], None);
        assert_eq!((c[9].lit, c[9].alpha), (0.0, 0.5));
        assert_eq!(step(110.0, &[], None).len(), 9);
        // The newest one shows, then the one still held; a key that does nothing never does.
        assert_eq!(step(200.0, &[Bind::Tab], None)[9].name, "Tab");
        let c = step(1.0, &[Bind::Tab, Bind::Q], None);
        assert_eq!((c[9].name, c[9].alpha), ("Q", 1.0));
        assert_eq!(step(10.0, &[Bind::Tab, Bind::Q, Bind::O], None)[9].name, "Q");
        assert_eq!(step(10.0, &[Bind::Tab], None)[9].name, "Tab");
        let c = step(10.0, &[], Some(Bind::WheelUp));
        assert_eq!((c[9].name, c[9].label, c[9].lit), ("Scroll up", "Next gun", 1.0));
        assert!(step(80.0, &[], None)[9].lit < 1.0);
        // Never gets out of bounds, whatever happens.
        for i in 0..3000u32 {
            let b = PRESSABLE[(i * 7) as usize % PRESSABLE.len()];
            for c in step(
                (i * 13 % 50) as f32,
                &[b, Bind::W][..(i % 3) as usize],
                (i % 5 == 0).then_some(Bind::WheelDown),
            ) {
                assert!((0.0..=1.0).contains(&c.lit) && (0.0..=1.0).contains(&c.alpha), "{c:?}");
            }
        }
    }

    #[test]
    fn stays_on_the_screen() {
        for game in [
            [0, 0, 1280, 720],
            [0, 0, 1920, 1080],
            [-2560, 0, 0, 1440],
            [0, 0, 3440, 1440],
            [100, 50, 3940, 2210],
        ] {
            for size in 0..SIZES.len() {
                for corner in 0..CORNERS.len() {
                    let s = Strokes { on: true, size, corner };
                    let ([x, y, w, h], scale) = s.place(game);
                    assert!(x > game[0] && y > game[1] && x + w < game[2] && y + h < game[3], "{game:?} {s:?}");
                    assert_eq!(x - game[0] < (game[2] - game[0]) / 2, s.corner_name().ends_with("left"));
                    assert_eq!(y - game[1] < (game[3] - game[1]) / 2, s.corner_name().starts_with("Top"));
                    assert!(((WIDTH + 2.0 * PAD) * scale - w as f32).abs() <= 1.0);
                    assert_eq!(Strokes::parse(true, s.size_name(), &s.corner_name().to_lowercase()), s);
                }
            }
        }
        // Beside the menu, not under it.
        let ([_, _, w, _], _) = Strokes::OFF.place([0, 0, 1920, 1080]);
        assert!(w + (MARGIN - 2.0 * PAD) as i32 <= (1920 - 1440) / 2);
        assert_eq!(Strokes::parse(false, "huge", "middle"), Strokes::OFF);
    }

    #[test]
    fn nothing_overlaps() {
        for corner in 0..CORNERS.len() {
            let mut s = Shown::default();
            s.step(1.0, |b| b == Bind::R, None, &gta_v(), FOOT);
            let cells = s.cells(&gta_v(), FOOT, Strokes { corner, ..Strokes::OFF });
            for (i, a) in cells.iter().enumerate() {
                let [x, y, w, h] = a.at;
                assert!(x >= 0.0 && y >= 0.0 && x + w <= WIDTH && y + h <= HEIGHT, "{a:?}");
                for b in &cells[i + 1..] {
                    let [p, q, r, s] = b.at;
                    assert!(x + w <= p || p + r <= x || y + h <= q || q + s <= y, "{a:?} {b:?}");
                }
            }
        }
    }
}
