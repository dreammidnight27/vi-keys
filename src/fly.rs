//! Flying with keys and the mouse. A key is up or down, and an aircraft wants a stick that moves. So
//!
//! - keys push the stick over in a moment instead of at once ([`Flight::smooth`]);
//! - the mouse can be the stick, always ([`Flight::mouse`]) or while its key is held;
//! - an aircraft that is let go levels out and keeps its height ([`Flight::steady`]).
//!
//! All of it moves the controller's stick and triggers, as a player would: the game does the flying.

/// The settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub smooth: bool,
    pub steady: bool,
    /// The mouse flies, and looks around while its key is held. Off: the other way round.
    pub mouse: bool,
    /// How far the mouse moves the stick, in `SPEEDS`.
    pub speed: usize,
    pub invert: bool,
    /// The nose keys the other way, for who changed how the game's own stick does it.
    pub swap_nose: bool,
}

pub const SPEEDS: [(&str, f32); 3] = [("Slow", 0.6), ("Normal", 1.0), ("Fast", 1.6)];

impl Default for Flight {
    fn default() -> Self {
        Self {
            smooth: true,
            steady: false,
            mouse: false,
            speed: 1,
            invert: false,
            swap_nose: false,
        }
    }
}

impl Flight {
    pub fn speed_named(name: &str) -> Option<usize> {
        SPEEDS.iter().position(|s| s.0.eq_ignore_ascii_case(name.trim()))
    }

    pub fn speed_name(&self) -> &'static str {
        SPEEDS[self.speed].0
    }

    /// In one number, so that the input tick never sees half of a change.
    pub fn encode(self) -> u32 {
        [self.smooth, self.steady, self.mouse, self.invert, self.swap_nose]
            .iter()
            .rev()
            .fold(self.speed as u32, |v, &on| v << 1 | u32::from(on))
    }

    pub fn decode(v: u32) -> Self {
        let on = |bit: u32| v >> bit & 1 != 0;
        Self {
            smooth: on(0),
            steady: on(1),
            mouse: on(2),
            invert: on(3),
            swap_nose: on(4),
            speed: (v >> 5) as usize % SPEEDS.len(),
        }
    }
}

/// A setting that is on or off, for the menus and the settings file.
pub struct Switch {
    pub key: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    pub of: fn(&mut Flight) -> &mut bool,
}

impl Switch {
    pub fn is_on(&self, mut set: Flight) -> bool {
        *(self.of)(&mut set)
    }
}

pub const SWITCHES: [Switch; 5] = [
    Switch {
        key: "fly_smooth",
        name: "Smooth keys",
        help: "A tap moves the stick a little, holding moves it all the way.",
        of: |f| &mut f.smooth,
    },
    Switch {
        key: "fly_steady",
        name: "Steady flight",
        help: "Let go and it levels out and keeps its height. Try it up high first.",
        of: |f| &mut f.steady,
    },
    Switch {
        key: "fly_mouse",
        name: "Fly with the mouse",
        help: "Off: only while its key is held.",
        of: |f| &mut f.mouse,
    },
    Switch {
        key: "fly_mouse_invert",
        name: "Invert mouse",
        help: "Off: pull the mouse back to climb.",
        of: |f| &mut f.invert,
    },
    Switch {
        key: "fly_swap_nose",
        name: "Swap nose up and down",
        help: "For when the nose keys go the wrong way in your game.",
        of: |f| &mut f.swap_nose,
    },
];

/// What the player does with the aircraft. Right and forward (the nose down) are positive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Want {
    /// The keys: -1, 0 or 1.
    pub roll: f32,
    pub nose: f32,
    pub turn: f32,
    pub up: bool,
    pub down: bool,
    /// How far the mouse moved (right and down are positive), if it is the stick now.
    pub mouse: Option<[f32; 2]>,
    /// A controller flies, or the stick is needed for something else: the weapons, a menu.
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Craft {
    Plane,
    Helicopter,
    /// Stays upright by itself.
    Blimp,
}

/// Where the aircraft is and how it lies in the air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Tells it from others.
    pub id: u32,
    pub craft: Craft,
    /// How far its right wing, its nose and its roof point up, -1 to 1.
    pub wing: f32,
    pub nose: f32,
    pub roof: f32,
    pub at: [f32; 3],
}

/// Where the stick and the triggers go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stick {
    pub x: f32,
    /// Forward is positive.
    pub y: f32,
    pub up: f32,
    pub down: f32,
}

/// A key pushes the stick this far at once, so that a tap does something, and all the way in `PUSH` seconds.
const FIRST: f32 = 0.35;
const PUSH: f32 = 0.45;
/// Let go, it is back in the middle within this.
const BACK: f32 = 0.12;

/// The mouse moves the stick from the middle to the edge in this many counts, and it goes back in about `CENTRE` seconds.
const FULL: f32 = 420.0;
const CENTRE: f32 = 0.5;
/// The game does nothing for a stick that is nearly in the middle.
const MOUSE_FROM: f32 = 0.15;

/// Level enough, and not any more.
const LEVEL: f32 = 0.035;
const TILTED: f32 = 0.08;
/// How far a plane leans into a turn.
const BANK: f32 = 0.5;

/// Eases `v` towards `to` with the time constant `tau`.
fn ease(v: &mut f32, to: f32, dt: f32, tau: f32) {
    *v += (to - *v) * dt / (dt + tau);
}

fn further(a: f32, b: f32) -> f32 {
    if b.abs() > a.abs() {
        b
    } else {
        a
    }
}

/// The stick of one key after `dt` seconds.
fn pushed(v: f32, key: f32, dt: f32) -> f32 {
    if key == 0.0 {
        let step = dt / BACK;
        return if v.abs() <= step { 0.0 } else { v - step * v.signum() };
    }
    // Coming from the other side, it starts from the middle.
    key * ((v * key).max(FIRST) + dt * (1.0 - FIRST) / PUSH).min(1.0)
}

/// Good enough for speeds.
fn root(v: f32) -> f32 {
    if v <= 0.0 {
        return 0.0;
    }
    let mut r = f32::from_bits((v.to_bits() >> 1) + 0x1FBD_1DF5);
    for _ in 0..3 {
        r = (r + v / r) * 0.5;
    }
    r
}

/// Turns what the player does into a stick, over time.
pub struct Pilot {
    keys: [f32; 2],
    mouse: [f32; 2],
    motion: Motion,
    level: Level,
    height: Height,
}

impl Pilot {
    pub const fn new() -> Self {
        Self {
            keys: [0.0; 2],
            mouse: [0.0; 2],
            motion: Motion::new(),
            level: Level::new(),
            height: Height::new(),
        }
    }

    /// Not flying, or the keys go somewhere else.
    pub fn away(&mut self) {
        let way = self.motion.way;
        *self = Self::new();
        self.motion.way = way;
    }

    /// `dt` seconds went by since the last time.
    pub fn step(&mut self, set: &Flight, want: &Want, pose: Option<&Pose>, dt: f32) -> Stick {
        if dt > 0.3 {
            // The game stood still for a moment: nothing can be told from then to now.
            self.motion.last = None;
        }
        let dt = dt.clamp(0.001, 0.1);
        let wanted = [want.roll, if set.swap_nose { -want.nose } else { want.nose }];
        for (v, key) in self.keys.iter_mut().zip(wanted) {
            *v = if set.smooth { pushed(*v, key, dt) } else { key };
        }
        let moved = want.mouse.unwrap_or_default();
        let gain = SPEEDS[set.speed].1 / FULL;
        // Pulling the mouse back raises the nose, as with a stick.
        let moved = [moved[0], if set.invert { moved[1] } else { -moved[1] }];
        for (v, by) in self.mouse.iter_mut().zip(moved) {
            ease(v, 0.0, dt, CENTRE);
            *v = (*v + by * gain).clamp(-1.0, 1.0);
        }
        let of_mouse = self.mouse.map(|v| {
            if v.abs() < 0.03 {
                0.0
            } else {
                v.signum() * (MOUSE_FROM + (1.0 - MOUSE_FROM) * v.abs())
            }
        });
        let mut out = Stick {
            x: further(self.keys[0], of_mouse[0]),
            y: further(self.keys[1], of_mouse[1]),
            up: f32::from(u8::from(want.up)),
            down: f32::from(u8::from(want.down)),
        };
        let Some(pose) = pose else {
            self.motion.last = None;
            return out;
        };
        if self.motion.look(pose, out.y, dt) {
            (self.level, self.height) = (Level::new(), Height::new());
        }
        if !set.steady || pose.craft == Craft::Blimp {
            (self.level, self.height) = (Level::new(), Height::new());
            return out;
        }
        let hands = out.x != 0.0 || out.y != 0.0;
        if hands || want.busy {
            self.level.let_go();
        } else {
            out.x = self.level.step(&self.motion, pose, want.turn, dt);
        }
        match pose.craft {
            Craft::Helicopter => {
                let by = self
                    .height
                    .helicopter(&self.motion, pose, want.up || want.down || want.busy, hands, dt);
                (out.up, out.down) = (out.up.max(by), out.down.max(-by));
            }
            _ => {
                let by = self.height.plane(&mut self.motion, pose, hands || want.busy, dt);
                if out.y == 0.0 {
                    out.y = by;
                }
            }
        }
        out
    }
}

/// How the aircraft moves, from one look to the next.
struct Motion {
    last: Option<Pose>,
    /// How far it leans to the right, -1 to 1 (anything past its side counts as all the way), and
    /// how fast that and its nose change.
    lean: f32,
    lean_rate: f32,
    nose: f32,
    nose_rate: f32,
    /// Metres per second.
    climb: f32,
    speed: f32,
    /// Since the last news: the game may read its input more often than it moves things.
    waited: f32,
    /// The height it last stood at, and how long it has been standing.
    ground: Option<f32>,
    still: f32,
    /// Off the ground, as far as can be told: until it stands still.
    flying: bool,
    /// Which way the game's stick moves the nose, learnt while the player flies: above 0, forward is down.
    way: f32,
    /// How long the stick has been well off the middle, one way.
    pushed: f32,
}

/// From here on the way is known.
const SURE: f32 = 0.05;

impl Motion {
    const fn new() -> Self {
        Self {
            last: None,
            lean: 0.0,
            lean_rate: 0.0,
            nose: 0.0,
            nose_rate: 0.0,
            climb: 0.0,
            speed: 0.0,
            waited: 0.0,
            ground: None,
            still: 0.0,
            flying: false,
            way: 0.0,
            pushed: 0.0,
        }
    }

    /// Takes in where it is now, and the stick as it was last. True: this isn't the one from before, or it was moved.
    fn look(&mut self, pose: &Pose, stick: f32, dt: f32) -> bool {
        self.pushed = if stick.abs() > 0.4 { self.pushed + dt } else { 0.0 };
        self.waited += dt;
        if self.last == Some(*pose) && self.waited < 0.1 {
            return false;
        }
        let dt = core::mem::take(&mut self.waited);
        let lean = match -pose.wing {
            wing if pose.roof > 0.0 => wing,
            wing if wing < 0.0 => -1.0,
            _ => 1.0,
        };
        let from = self.last.replace(*pose).filter(|p| p.id == pose.id);
        let was = core::mem::replace(&mut self.lean, lean);
        self.nose = pose.nose;
        let moved = from.map(|p| [0, 1, 2].map(|i| (pose.at[i] - p.at[i]) / dt));
        let fast = |v: &[f32; 3]| v.iter().any(|v| v.abs() > 400.0);
        let Some((from, by)) = from.zip(moved.filter(|v| !fast(v))) else {
            *self = Self {
                last: self.last,
                lean,
                nose: pose.nose,
                way: self.way,
                ..Self::new()
            };
            return true;
        };
        // On its side the lean stops changing here while it goes on turning.
        let rate = if pose.roof > 0.0 && from.roof > 0.0 {
            (lean - was) / dt
        } else {
            0.0
        };
        ease(&mut self.lean_rate, rate, dt, 0.05);
        ease(&mut self.nose_rate, (pose.nose - from.nose) / dt, dt, 0.05);
        ease(&mut self.climb, by[2], dt, 0.12);
        ease(&mut self.speed, root(by.iter().map(|v| v * v).sum()), dt, 0.2);

        self.still = if self.speed < 3.0 { self.still + dt } else { 0.0 };
        if self.still > 1.0 {
            (self.ground, self.flying) = (Some(pose.at[2]), false);
        }
        let off = self.ground.map_or(f32::MAX, |g| (pose.at[2] - g).abs());
        self.flying |= match pose.craft {
            Craft::Helicopter => self.speed > 6.0 || off > 1.5 && self.ground.is_some(),
            _ => self.speed > 25.0 && off > 4.0,
        };

        // What the nose does while the stick is pushed says which way the game takes it.
        // (Not of a slow plane: its nose drops whatever the stick does.)
        if self.pushed > 0.2 && pose.roof > 0.5 && self.speed > 35.0 && pose.craft == Craft::Plane {
            self.way = (self.way - stick * self.nose_rate * dt).clamp(-8.0 * SURE, 8.0 * SURE);
        }
        false
    }
}

/// Moves the stick until something is where it should be.
///
/// Nobody knows how much stick an aircraft needs, how fast it answers or how much of the stick's
/// middle does nothing. So it pushes hard from far away and brakes by how fast the thing already
/// moves; when that makes it swing to and fro, this aircraft answers faster than thought, and the
/// hand becomes calmer.
#[derive(Clone, Copy)]
struct Hand {
    /// Against what pulls all the time.
    stays: f32,
    calm: f32,
    /// The side the stick was on, and for how long.
    side: f32,
    since: f32,
    /// The least it was off, and how long ago: no progress, no more tries. In the first second it
    /// may still go on with what it did before.
    best: f32,
    tried: f32,
    age: f32,
}

/// The stick goes no further than this by itself.
const MOST: f32 = 0.7;

impl Hand {
    const NEW: Self = Self {
        stays: 0.0,
        calm: 1.0,
        side: 0.0,
        since: 0.0,
        best: f32::MAX,
        tried: 0.0,
        age: 0.0,
    };

    /// Let go. How calm this aircraft needs it is kept.
    fn rest(&mut self) {
        *self = Self {
            calm: self.calm,
            ..Self::NEW
        };
    }

    fn worse(&self, off: f32) -> bool {
        self.age > 1.0 && off.abs() > self.best + 0.3
    }

    /// `off`: how far to go, `rate`: how fast it goes there already, `reach`: where pushing hard ends.
    fn push(&mut self, off: f32, rate: f32, [near, hard, brake, stays]: [f32; 4], dt: f32) -> f32 {
        self.age += dt;
        if off.abs() < self.best - 0.02 || self.age < 1.0 {
            (self.best, self.tried) = (off.abs(), 0.0);
        } else {
            self.tried += dt;
        }
        if self.tried > 4.0 && off.abs() > 0.25 {
            return 0.0;
        }
        if (near * off).abs() < hard {
            self.stays = (self.stays + stays * off * dt).clamp(-0.4, 0.4);
        }
        let by = (self.calm * ((near * off).clamp(-hard, hard) - brake * rate) + self.stays).clamp(-MOST, MOST);
        self.since += dt;
        if by * self.side < 0.0 && by.abs() > 0.12 {
            if self.since < 0.8 {
                self.calm = (self.calm * 0.85).max(0.2);
            }
            (self.side, self.since) = (by, 0.0);
        } else if self.side == 0.0 {
            self.side = by;
        }
        by
    }
}

/// The player let go this long ago before anything happens by itself, and it takes over in this time.
const WAIT: f32 = 0.2;
const TAKE_OVER: f32 = 0.4;

/// Nearly straight up or down: there is no left and right then.
const STEEP: f32 = 0.85;

/// Keeps the wings where they belong.
struct Level {
    idle: f32,
    hand: Hand,
    resting: bool,
    turn: f32,
}

impl Level {
    const fn new() -> Self {
        Self {
            idle: 0.0,
            hand: Hand::NEW,
            resting: false,
            turn: 0.0,
        }
    }

    fn let_go(&mut self) {
        self.hand.rest();
        *self = Self {
            hand: self.hand,
            ..Self::new()
        };
    }

    fn step(&mut self, m: &Motion, pose: &Pose, turn: f32, dt: f32) -> f32 {
        self.idle += dt;
        if self.idle < WAIT || !m.flying || pose.nose.abs() > STEEP {
            return 0.0;
        }
        let turn = if pose.craft == Craft::Plane { turn } else { 0.0 };
        if turn != self.turn {
            self.hand.rest();
            (self.turn, self.resting) = (turn, false);
        }
        let off = turn * BANK - m.lean;
        self.resting = off.abs() < if self.resting { TILTED } else { LEVEL } && m.lean_rate.abs() < 0.3;
        if self.resting {
            self.hand.rest();
            return 0.0;
        }
        self.hand.push(off, m.lean_rate, ROLL, dt) * ((self.idle - WAIT) / TAKE_OVER).min(1.0)
    }
}

/// For [`Hand::push`]: the roll of any aircraft, and the nose of planes.
const ROLL: [f32; 4] = [3.3, 1.2, 0.65, 0.2];
const NOSE: [f32; 4] = [7.0, 1.5, 1.1, 0.5];

/// Keeps the height.
struct Height {
    idle: f32,
    /// The height, and whether the player has flown at all.
    keep: Option<f32>,
    flown: bool,
    stays: f32,
    stuck: f32,
    hand: Hand,
    /// How far above its way the nose of a plane points.
    trim: f32,
}

impl Height {
    const fn new() -> Self {
        Self {
            idle: 0.0,
            keep: None,
            flown: false,
            stays: 0.0,
            stuck: 0.0,
            hand: Hand::NEW,
            trim: 0.05,
        }
    }

    /// What the triggers do: up is positive.
    fn helicopter(&mut self, m: &Motion, pose: &Pose, throttle: bool, hands: bool, dt: f32) -> f32 {
        if throttle {
            *self = Self {
                flown: true,
                ..Self::new()
            };
            return 0.0;
        }
        self.idle += dt;
        if !self.flown || self.idle < 0.1 {
            return 0.0;
        }
        let z = pose.at[2];
        // It stops first, and stays where that is.
        if self.keep.is_none() && (m.climb.abs() < 1.5 || self.idle > 3.0) {
            self.keep = Some(z);
        }
        let off = self.keep.map_or(0.0, |h| h - z);
        let needed = off.abs() > 0.5 || m.speed > 4.0 || hands;
        if needed {
            self.stays = (self.stays + 0.16 * off.clamp(-4.0, 4.0) * dt).clamp(-0.6, 0.6);
        } else {
            ease(&mut self.stays, 0.0, dt, 1.0);
        }
        let by = (0.115 * (2.8 * off.clamp(-6.0, 6.0) - m.climb) + self.stays).clamp(-0.8, 0.8);
        // Standing on something, it can't get there.
        self.stuck = if by.abs() > 0.2 && m.climb.abs() < 0.3 {
            self.stuck + dt
        } else {
            0.0
        };
        if self.stuck > 2.5 {
            (self.keep, self.stays, self.stuck) = (Some(z), 0.0, 0.0);
            return 0.0;
        }
        if by.abs() < 0.04 || !needed && m.climb.abs() < 0.3 {
            return 0.0;
        }
        // The triggers do nothing before this.
        by.signum() * (0.125 + 0.875 * by.abs())
    }

    /// What the stick does: forward is positive.
    fn plane(&mut self, m: &mut Motion, pose: &Pose, hands: bool, dt: f32) -> f32 {
        self.idle += dt;
        // The way it goes, up or down, isn't where it points.
        let path = m.climb / m.speed.max(20.0);
        ease(&mut self.trim, (m.nose - path).clamp(-0.2, 0.2), dt, 20.0);
        // A slow plane needs its nose down, not up.
        let fast = ((m.speed - 28.0) / 14.0).clamp(0.0, 1.0);
        // On its side or its back, the wings come first; straight up or down, the nose does.
        let level = pose.nose.abs() > STEEP || pose.roof > 0.35 && pose.wing.abs() < 0.75;
        if hands || self.idle < WAIT || !m.flying || m.way.abs() < SURE || !level || fast == 0.0 {
            if hands {
                self.idle = 0.0;
            }
            self.keep = None;
            self.hand.rest();
            return 0.0;
        }
        let z = pose.at[2];
        if self.keep.is_none() && m.climb.abs() < 2.5 || self.keep.is_some_and(|h| (h - z).abs() > 40.0) {
            self.keep = Some(z);
        }
        let to = self.keep.map_or(0.0, |h| ((h - z) * 0.005).clamp(-0.12, 0.12));
        let nose = (to + self.trim + 0.8 * (to - path)).clamp(-0.3, 0.3);
        let off = nose - m.nose;
        if self.hand.worse(off) {
            // It makes things worse: the stick works the other way by now, or the plane falls.
            m.way = 0.0;
        }
        let up = self.hand.push(off, m.nose_rate, NOSE, dt);
        -m.way.signum() * up * fast * ((self.idle - WAIT) / TAKE_OVER).min(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::{collections::VecDeque, format, vec::Vec};

    /// An aircraft that takes a moment to do what the stick says. How the game's do it isn't known, so
    /// the tests go through many: quick and slow ones, with and without a dead middle of the stick.
    #[derive(Clone, Debug)]
    struct Sim {
        craft: Craft,
        /// Turns per second at full stick (radians), and how long until it does.
        roll: f32,
        pitch: f32,
        lag: f32,
        /// The stick does nothing before this.
        dead: f32,
        /// It rights itself by this much.
        rights: f32,
        /// How far above its way its nose points in level flight.
        above: f32,
        /// Ticks until the stick gets there.
        late: usize,
        /// Forward is down (the game's own setting).
        way: f32,
        fps: f32,
        speed: f32,
        /// Metres per second up at full throttle (helicopters).
        climbs: f32,

        lean: f32,
        lean_rate: f32,
        nose: f32,
        nose_rate: f32,
        path: f32,
        heading: f32,
        at: [f32; 3],
        sticks: VecDeque<Stick>,
    }

    fn plane() -> Sim {
        Sim {
            craft: Craft::Plane,
            roll: 2.0,
            pitch: 1.0,
            lag: 0.25,
            dead: 0.15,
            rights: 0.0,
            above: 0.05,
            late: 2,
            way: 1.0,
            fps: 60.0,
            speed: 70.0,
            climbs: 0.0,
            lean: 0.0,
            lean_rate: 0.0,
            nose: 0.05,
            nose_rate: 0.0,
            path: 0.0,
            heading: 0.0,
            at: [100.0, 200.0, 300.0],
            sticks: VecDeque::new(),
        }
    }

    fn helicopter() -> Sim {
        Sim {
            craft: Craft::Helicopter,
            roll: 1.2,
            rights: 0.4,
            speed: 0.0,
            climbs: 14.0,
            nose: 0.0,
            ..plane()
        }
    }

    impl Sim {
        fn pose(&self) -> Pose {
            let (sl, cl) = self.lean.sin_cos();
            let (sn, cn) = self.nose.sin_cos();
            Pose {
                id: 1,
                craft: self.craft,
                wing: -sl * cn,
                nose: sn,
                roof: cl * cn,
                at: self.at,
            }
        }

        fn fly(&mut self, s: Stick) {
            self.sticks.push_back(s);
            let s = if self.sticks.len() > self.late {
                self.sticks.pop_front().unwrap()
            } else {
                Stick::default()
            };
            let live = |v: f32| v.signum() * ((v.abs() - self.dead) / (1.0 - self.dead)).max(0.0);
            // Small steps: a slow frame rate must not make the aircraft itself strange.
            let steps = 8;
            let dt = 1.0 / self.fps / steps as f32;
            for _ in 0..steps {
                let p = self.roll * live(s.x) - self.rights * self.lean.sin();
                self.lean_rate += (p - self.lean_rate) * dt / self.lag;
                self.lean += self.lean_rate * dt;
                let q = -self.way * self.pitch * live(s.y);
                self.nose_rate += (q - self.nose_rate) * dt / self.lag;
                self.nose += self.nose_rate * self.lean.cos() * dt;
                match self.craft {
                    Craft::Helicopter => {
                        self.nose -= self.rights * self.nose * dt;
                        let pull = |v: f32| ((v - 0.125) / 0.875).max(0.0);
                        let tilt = 1.0 - self.nose.cos() * self.lean.cos();
                        let want = self.climbs * (pull(s.up) - pull(s.down)) - 20.0 * tilt;
                        self.path += (want - self.path) * dt / 0.6;
                        self.speed += (-self.nose * 40.0 - self.speed * 0.4) * dt;
                        self.at[2] = (self.at[2] + self.path * dt).max(0.0);
                    }
                    _ => {
                        // Lift: less of it holds the height in a bank.
                        let lift = 1.4 * (self.nose - self.above - self.path);
                        self.path += (lift * self.lean.cos() - 9.81 / self.speed * (1.0 - self.lean.cos())) * dt;
                        self.heading += 9.81 / self.speed * self.lean.tan().clamp(-3.0, 3.0) * dt;
                        self.at[2] += self.speed * self.path.sin() * dt;
                    }
                }
                self.at[0] += self.speed * self.heading.sin() * dt;
                self.at[1] += self.speed * self.heading.cos() * dt;
            }
        }
    }

    const STEADY: Flight = Flight {
        smooth: true,
        steady: true,
        mouse: false,
        speed: 1,
        invert: false,
        swap_nose: false,
    };

    /// Flies for `secs` with `want`; every stick there was.
    fn go(p: &mut Pilot, sim: &mut Sim, want: Want, secs: f32) -> Vec<(Stick, Sim)> {
        (0..(secs * sim.fps) as usize)
            .map(|_| {
                let s = p.step(&STEADY, &want, Some(&sim.pose()), 1.0 / sim.fps);
                sim.fly(s);
                (s, sim.clone())
            })
            .collect()
    }

    /// How far `v` gets from `from` in a flight.
    fn far(flight: &[(Stick, Sim)], from: f32, v: fn(&Sim) -> f32) -> f32 {
        flight.iter().map(|(_, s)| (v(s) - from).abs()).fold(0.0, f32::max)
    }

    fn lean(s: &Sim) -> f32 {
        s.lean.to_degrees()
    }

    fn height(s: &Sim) -> f32 {
        s.at[2]
    }

    /// Frames per second, and how many of them a stick takes to get to the aircraft.
    const RATES: [(f32, usize); 5] = [(20.0, 1), (30.0, 2), (60.0, 2), (60.0, 5), (120.0, 4)];
    const NOTHING: Want = Want {
        roll: 0.0,
        nose: 0.0,
        turn: 0.0,
        up: false,
        down: false,
        mouse: None,
        busy: false,
    };

    #[test]
    fn levels_out() {
        for roll in [0.8, 1.5, 3.0, 5.0] {
            for lag in [0.05, 0.2, 0.5] {
                for dead in [0.0, 0.12, 0.25] {
                    for (fps, late) in RATES {
                        for (rights, from) in [(0.0, 1.0), (0.4, -1.0), (0.0, 3.0)] {
                            let mut sim = Sim {
                                roll,
                                lag,
                                dead,
                                fps,
                                late,
                                rights,
                                ..plane()
                            };
                            let what = format!("{sim:?}");
                            let mut p = Pilot::new();
                            go(&mut p, &mut sim, NOTHING, 1.0);
                            sim.lean = from;
                            let t = go(&mut p, &mut sim, NOTHING, 14.0);
                            let end = &t[(8.0 * fps) as usize..];
                            assert!(far(end, 0.0, lean) < 7.0, "{} {what}", far(end, 0.0, lean));
                            let over = t.iter().map(|(_, s)| -lean(s) * from.signum()).fold(0.0, f32::max);
                            assert!(over < 13.0, "{over} {what}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_plane_keeps_its_height_and_leans_into_turns() {
        for pitch in [0.3, 0.7, 1.5, 2.5] {
            for (lag, dead) in [(0.1, 0.0), (0.1, 0.25), (0.3, 0.12), (0.6, 0.0), (0.6, 0.25)] {
                for speed in [45.0, 70.0, 120.0] {
                    for (fps, late) in RATES {
                        // The nose the other way round, as some have it set in the game.
                        for way in [1.0, -1.0] {
                            let mut sim = Sim {
                                pitch,
                                lag,
                                dead,
                                fps,
                                late,
                                speed,
                                way,
                                ..plane()
                            };
                            let what = format!("{sim:?}");
                            let mut p = Pilot::new();
                            let start = go(&mut p, &mut sim, NOTHING, 1.0);
                            assert!(start.iter().all(|(s, _)| s.y == 0.0), "which way is up? {what}");
                            // The player climbs, lets go, and turns after a while.
                            go(&mut p, &mut sim, Want { nose: -way, ..NOTHING }, 0.35 / pitch + 0.4);
                            assert!(sim.path > 0.0, "{what}");
                            go(&mut p, &mut sim, NOTHING, 9.0);
                            let z = height(&sim);
                            let t = go(&mut p, &mut sim, NOTHING, 9.0);
                            assert!(far(&t, z, height) < 15.0, "{} {what}", far(&t, z, height));
                            let (z, heading) = (height(&sim), sim.heading);
                            let t = go(&mut p, &mut sim, Want { turn: 1.0, ..NOTHING }, 12.0);
                            assert!(far(&t, z, height) < 15.0 && far(&t, 0.0, lean) < 42.0, "{what}");
                            assert!(sim.heading - heading > 0.4, "{} {what}", sim.heading - heading);
                            let t = go(&mut p, &mut sim, NOTHING, 9.0);
                            assert!(far(&t[t.len() * 2 / 3..], 0.0, lean) < 7.0, "{what}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_helicopter_keeps_its_height() {
        for climbs in [6.0, 12.0, 20.0] {
            for lag in [0.1, 0.3, 0.6] {
                for (fps, late) in RATES {
                    let mut sim = Sim {
                        climbs,
                        lag,
                        fps,
                        late,
                        at: [0.0; 3],
                        ..helicopter()
                    };
                    let what = format!("{sim:?}");
                    let mut p = Pilot::new();
                    // It stands there with nobody touching anything.
                    let t = go(&mut p, &mut sim, NOTHING, 3.0);
                    assert!(t.iter().all(|(s, _)| *s == Stick::default()), "{what}");
                    go(&mut p, &mut sim, Want { up: true, ..NOTHING }, 4.0);
                    go(&mut p, &mut sim, NOTHING, 3.0);
                    let z = height(&sim);
                    let t = go(&mut p, &mut sim, NOTHING, 5.0);
                    assert!(far(&t, z, height) < 0.5, "{} {what}", far(&t, z, height));
                    // Nose down it flies forward, and doesn't sink.
                    for _ in 0..8 {
                        let mut t = go(&mut p, &mut sim, Want { nose: 1.0, ..NOTHING }, 0.4);
                        t.extend(go(&mut p, &mut sim, NOTHING, 0.6));
                        assert!(far(&t, z, height) < 3.0, "{} {what}", far(&t, z, height));
                    }
                    assert!(sim.speed > 30.0, "{} {what}", sim.speed);
                    go(&mut p, &mut sim, Want { down: true, ..NOTHING }, 40.0);
                    assert_eq!(height(&sim), 0.0, "{what}");
                    // Down again, it stays down.
                    let t = go(&mut p, &mut sim, NOTHING, 5.0);
                    assert!(t.iter().all(|(s, sim)| s.up == 0.0 && height(sim) == 0.0), "{what}");
                }
            }
        }
    }

    /// Everything the pilot does by itself while the player does `want`.
    fn alone(set: &Flight, sim: &mut Sim, want: Want, secs: f32) -> Vec<Stick> {
        let mut p = Pilot::new();
        go(&mut p, &mut sim.clone(), NOTHING, 1.0);
        let mut without = Pilot::new();
        (0..(secs * sim.fps) as usize)
            .map(|_| {
                let (dt, pose) = (1.0 / sim.fps, sim.pose());
                let s = p.step(set, &want, Some(&pose), dt);
                let keys = without.step(&Flight { steady: false, ..*set }, &want, Some(&pose), dt);
                sim.fly(s);
                Stick {
                    x: s.x - keys.x,
                    y: s.y - keys.y,
                    up: s.up - keys.up,
                    down: s.down - keys.down,
                }
            })
            .collect()
    }

    #[test]
    fn leaves_the_rest_to_the_player() {
        let quiet = |sticks: Vec<Stick>| sticks.iter().all(|s| *s == Stick::default());
        let leaning = || Sim { lean: 0.8, ..plane() };
        assert!(!quiet(alone(&STEADY, &mut leaning(), NOTHING, 3.0)));
        assert!(quiet(alone(&Flight::default(), &mut leaning(), NOTHING, 3.0)));
        for want in [
            Want { roll: 1.0, ..NOTHING },
            Want { nose: -1.0, ..NOTHING },
            Want { busy: true, ..NOTHING },
        ] {
            assert!(quiet(alone(&STEADY, &mut leaning(), want, 3.0)), "{want:?}");
        }
        // Hands on the mouse count too, and a little more than a moment after.
        let mouse = Want {
            mouse: Some([3.0, 0.0]),
            ..NOTHING
        };
        assert!(quiet(alone(&STEADY, &mut leaning(), mouse, 3.0)));
        // A plane that rolls along the ground, on a slope, and one that stands there.
        for speed in [0.0, 15.0] {
            assert!(quiet(alone(
                &STEADY,
                &mut Sim {
                    lean: 0.15,
                    speed,
                    ..plane()
                },
                NOTHING,
                3.0
            )));
        }
        let blimp = Sim {
            craft: Craft::Blimp,
            ..leaning()
        };
        assert!(quiet(alone(&STEADY, &mut blimp.clone(), NOTHING, 3.0)));
        // Nothing it does helps: it stops trying.
        let mut broken = Sim { roll: 0.0, ..leaning() };
        let tries = alone(&STEADY, &mut broken, NOTHING, 8.0);
        assert!(tries[120].x < 0.0 && tries[tries.len() - 60..].iter().all(|s| s.x == 0.0));
    }

    #[test]
    fn forgets_what_it_learnt_when_that_is_wrong() {
        let mut sim = Sim { speed: 90.0, ..plane() };
        let mut p = Pilot::new();
        go(&mut p, &mut sim, NOTHING, 1.0);
        go(&mut p, &mut sim, Want { nose: -1.0, ..NOTHING }, 1.0);
        let t = go(&mut p, &mut sim, NOTHING, 5.0);
        assert!(p.motion.way > SURE && t.iter().any(|(s, _)| s.y > 0.1));
        // The player goes to the game's settings and turns the stick around.
        sim.way = -1.0;
        sim.nose += 0.1;
        let nose = sim.nose;
        let t = go(&mut p, &mut sim, NOTHING, 5.0);
        assert!(far(&t, nose, |s| s.nose) < 0.8, "{}", far(&t, nose, |s| s.nose));
        assert!(p.motion.way == 0.0 && t[t.len() / 2..].iter().all(|(s, _)| s.y == 0.0));
        // It is learnt anew, and right this time.
        let back = if sim.nose > 0.0 { -1.0 } else { 1.0 };
        go(&mut p, &mut sim, Want { nose: back, ..NOTHING }, 0.8);
        go(&mut p, &mut sim, NOTHING, 12.0);
        assert!(p.motion.way < -SURE && sim.path.abs() < 0.05, "{} {}", p.motion.way, sim.path);
    }

    #[test]
    fn the_game_may_look_more_often_than_it_moves() {
        let mut sim = Sim { lean: 1.0, ..plane() };
        let mut p = Pilot::new();
        for i in 0..60 * 8 {
            let s = p.step(&STEADY, &NOTHING, Some(&sim.pose()), 1.0 / 120.0);
            let again = p.step(&STEADY, &NOTHING, Some(&sim.pose()), 1.0 / 120.0);
            assert!((s.x - again.x).abs() < 0.1, "{i}");
            sim.fly(again);
        }
        assert!(lean(&sim).abs() < 5.0, "{}", lean(&sim));
        // Moved somewhere else, or another aircraft: it starts again and does nothing sudden.
        sim.at[2] += 5000.0;
        sim.lean = -1.0;
        assert_eq!(p.step(&STEADY, &NOTHING, Some(&sim.pose()), 1.0 / 60.0), Stick::default());
        let other = Pose { id: 2, ..sim.pose() };
        assert_eq!(p.step(&STEADY, &NOTHING, Some(&other), 1.0 / 60.0), Stick::default());
    }

    #[test]
    fn keys_push_the_stick() {
        let smooth = Flight::default();
        let mut p = Pilot::new();
        let mut hold = |set: &Flight, roll: f32, secs: f32| {
            let mut s = Stick::default();
            for _ in 0..(secs * 100.0) as usize {
                s = p.step(
                    set,
                    &Want {
                        roll,
                        nose: roll,
                        up: roll > 0.0,
                        ..NOTHING
                    },
                    None,
                    0.01,
                );
                assert!(s.x.abs() <= 1.0 && s.x == s.y);
            }
            s
        };
        // A tap moves it a little, a press all the way.
        let tap = hold(&smooth, 1.0, 0.05).x;
        assert!((FIRST..0.5).contains(&tap), "{tap}");
        assert_eq!(
            hold(&smooth, 1.0, 0.5),
            Stick {
                x: 1.0,
                y: 1.0,
                up: 1.0,
                down: 0.0
            }
        );
        // The other key at once, not after the way back.
        assert!(hold(&smooth, -1.0, 0.01).x <= -FIRST);
        hold(&smooth, -1.0, 1.0);
        assert!(hold(&smooth, 0.0, 0.06).x > -0.6);
        assert_eq!(hold(&smooth, 0.0, 0.1).x, 0.0);
        let hard = Flight { smooth: false, ..smooth };
        assert_eq!((hold(&hard, 1.0, 0.01).x, hold(&hard, 0.0, 0.01).x), (1.0, 0.0));
        let swapped = Flight { swap_nose: true, ..hard };
        let s = p.step(&swapped, &Want { nose: 1.0, ..NOTHING }, None, 0.01);
        assert_eq!((s.x, s.y), (0.0, -1.0));
    }

    #[test]
    fn the_mouse_is_a_stick() {
        // The same way of the hand moves it as far at any frame rate.
        let push = |set: &Flight, fps: f32, by: [f32; 2]| {
            let mut p = Pilot::new();
            let n = (fps * 0.1) as usize;
            let part = by.map(|v| v / n as f32);
            (0..n)
                .map(|_| {
                    p.step(
                        set,
                        &Want {
                            mouse: Some(part),
                            ..NOTHING
                        },
                        None,
                        1.0 / fps,
                    )
                })
                .last()
                .unwrap()
        };
        let set = Flight::default();
        let (slow, fast) = (push(&set, 30.0, [150.0, 0.0]), push(&set, 240.0, [150.0, 0.0]));
        assert!((slow.x - fast.x).abs() < 0.03 && (0.3..0.6).contains(&slow.x), "{slow:?} {fast:?}");
        // Pulled back, the nose comes up.
        assert!(push(&set, 60.0, [0.0, 300.0]).y < -0.5);
        assert!(push(&Flight { invert: true, ..set }, 60.0, [0.0, 300.0]).y > 0.5);
        assert_eq!(push(&set, 60.0, [-5000.0, 0.0]).x, -1.0);
        assert!(push(&Flight { speed: 2, ..set }, 60.0, [150.0, 0.0]).x > slow.x + 0.1);
        // It goes back to the middle, and a key goes further.
        let mut p = Pilot::new();
        p.step(
            &set,
            &Want {
                mouse: Some([200.0, 0.0]),
                ..NOTHING
            },
            None,
            0.01,
        );
        let kept = |p: &mut Pilot, secs: f32| {
            (0..(secs * 100.0) as usize)
                .map(|_| p.step(&set, &NOTHING, None, 0.01))
                .last()
                .unwrap()
                .x
        };
        assert!((0.2..0.5).contains(&kept(&mut p, 0.4)));
        assert_eq!(kept(&mut p, 2.0), 0.0);
    }

    #[test]
    fn settings_fit_in_a_number() {
        for bits in 0..32u32 {
            for speed in 0..SPEEDS.len() {
                let on = |i: u32| bits >> i & 1 != 0;
                let set = Flight {
                    smooth: on(0),
                    steady: on(1),
                    mouse: on(2),
                    invert: on(3),
                    swap_nose: on(4),
                    speed,
                };
                assert_eq!(Flight::decode(set.encode()), set);
                assert_eq!(Flight::speed_named(&format!(" {} ", set.speed_name().to_lowercase())), Some(speed));
            }
        }
        assert!(Flight::decode(u32::MAX).speed < SPEEDS.len());
        assert_eq!(Flight::speed_named("warp"), None);
    }
}
