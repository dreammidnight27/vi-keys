//! The keystrokes overlay's window: see-through, on top of the game, and clicks go through it.
//! It has its own thread, like the menu, and shows the keys `kbm` reads for the game.

use super::*;
use crate::kbm;
use crate::strokes::{Cell, Scene, Shown, Strokes, PAD};

/// 0: no thread yet, 1: running, 2: not possible here.
static STATE: AtomicU8 = AtomicU8::new(0);

/// Layered, click-through, always on top, never the active window, not in the taskbar.
const STYLE_EX: u32 = 0x0008_0000 | 0x20 | 0x8 | 0x0800_0000 | 0x80;
/// Milliseconds between looks at the keys, and at the settings while nothing shows.
const FAST: u32 = 10;
const SLOW: u32 = 200;
/// How long the whole overlay takes to appear.
const APPEAR: f32 = 180.0;
/// The game reads no input for this long, as while it loads: nothing counts as held.
const STILL: u64 = 500;

/// Starts the overlay if it isn't there yet.
pub fn start() {
    if STATE.load(Ordering::Acquire) != 0 || STATE.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return;
    }
    // SAFETY: `thread` is a thread's function.
    if !unsafe { spawn(thread) } {
        STATE.store(2, Ordering::Release);
        log("no thread for the keystrokes");
    }
}

unsafe extern "system" fn thread(_: P) -> u32 {
    if let Err(e) = run() {
        log(&format!("can't show the keystrokes: {e}"));
    }
    STATE.store(2, Ordering::Release);
    0
}

unsafe fn run() -> Fallible<()> {
    real_pixels();
    let api = Api::load()?;
    let draw = Draw::new(&api)?;
    let proc: unsafe extern "system" fn(P, u32, usize, isize) -> isize = core::mem::transmute(find("user32.dll", "DefWindowProcW")?);
    let instance = (api.GetModuleHandleW)(null());
    let name = wide("VIKeysStrokes");
    let class = WndClass {
        size: core::mem::size_of::<WndClass>() as u32,
        style: 0,
        proc,
        extra: [0; 2],
        instance,
        icon: null_mut(),
        cursor: null_mut(),
        background: null_mut(),
        menu: null(),
        name: name.as_ptr(),
        icon_small: null_mut(),
    };
    if (api.RegisterClassExW)(&class) == 0 {
        return Err("RegisterClassExW failed".into());
    }
    let title = wide("VI Keys keystrokes");
    let hwnd = (api.CreateWindowExW)(
        STYLE_EX,
        name.as_ptr(),
        title.as_ptr(),
        STYLE,
        0,
        0,
        10,
        10,
        null_mut(),
        null_mut(),
        instance,
        null_mut(),
    );
    if hwnd.is_null() {
        return Err("CreateWindowExW failed".into());
    }
    let mut freq = 0;
    (api.QueryPerformanceFrequency)(&mut freq);
    let mut o = Overlay {
        api,
        hwnd,
        draw,
        picture: None,
        keys: Shown::default(),
        wheel: kbm::wheel_seen(),
        game: null_mut(),
        drawn: None,
        shown: false,
        under_menu: false,
        front_at: 0,
        retry_at: 0,
        failed: false,
        top_at: 0,
        last: 0.0,
        freq: freq.max(1) as u64,
        looks: 0,
        looked_at: 0,
        appeared: 0.0,
        process: (api.GetCurrentProcessId)(),
        every: 0,
    };
    log("keystrokes on");
    o.tick();
    let mut msg: Msg = core::mem::zeroed();
    while (api.GetMessageW)(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.msg == WM_TIMER && msg.hwnd == hwnd {
            o.tick();
        } else {
            (api.DispatchMessageW)(&msg);
        }
    }
    Ok(())
}

/// The picture Windows blends over the game. Its pixels carry how see-through they are.
struct Picture {
    dc: P,
    bmp: P,
    image: P,
    g: P,
    w: i32,
    h: i32,
}

impl Picture {
    unsafe fn new(a: &Api, w: i32, h: i32) -> Fallible<Self> {
        let mut p = Self {
            dc: (a.CreateCompatibleDC)(null_mut()),
            bmp: null_mut(),
            image: null_mut(),
            g: null_mut(),
            w,
            h,
        };
        let info = Bitmap::new(w, h);
        let mut bits = null_mut();
        p.bmp = (a.CreateDIBSection)(p.dc, &info, 0, &mut bits, null_mut(), 0);
        if p.bmp.is_null() || bits.is_null() {
            p.free(a);
            return Err("no memory for the picture".into());
        }
        (a.SelectObject)(p.dc, p.bmp);
        // GDI+ on the same pixels, as 32bppPARGB: what UpdateLayeredWindow wants.
        if (a.GdipCreateBitmapFromScan0)(w, h, w * 4, 0x000E_200B, bits, &mut p.image) != 0
            || (a.GdipGetImageGraphicsContext)(p.image, &mut p.g) != 0
        {
            p.free(a);
            return Err("GDI+ can't draw".into());
        }
        (a.GdipSetSmoothingMode)(p.g, 4);
        (a.GdipSetPixelOffsetMode)(p.g, 4);
        (a.GdipSetTextRenderingHint)(p.g, 4);
        Ok(p)
    }

    unsafe fn free(self, a: &Api) {
        if !self.g.is_null() {
            (a.GdipDeleteGraphics)(self.g);
        }
        if !self.image.is_null() {
            (a.GdipDisposeImage)(self.image);
        }
        (a.DeleteDC)(self.dc);
        if !self.bmp.is_null() {
            (a.DeleteObject)(self.bmp);
        }
    }
}

struct Overlay {
    api: Api,
    hwnd: P,
    draw: Draw,
    picture: Option<Picture>,
    keys: Shown,
    /// The wheel turns already shown.
    wheel: u32,
    /// The game's window, once it was in front.
    game: P,
    /// What the window shows: the keys, theme, place and how far it has appeared.
    drawn: Option<(Vec<Cell>, usize, [i32; 4], u32)>,
    shown: bool,
    under_menu: bool,
    /// The game or the menu was in front.
    front_at: u64,
    /// It couldn't be drawn: when to try again, and whether the log says so.
    retry_at: u64,
    failed: bool,
    /// When to put it on top again. Times are in milliseconds.
    top_at: u64,
    last: f64,
    every: u32,
    /// Of the performance counter: Windows' other clock moves in steps too big for smooth lights.
    freq: u64,
    /// `kbm`'s sign of life, and when it last changed.
    looks: u32,
    looked_at: u64,
    /// Milliseconds since the overlay appeared.
    appeared: f32,
    process: u32,
}

impl Overlay {
    /// Milliseconds.
    unsafe fn now(&self) -> f64 {
        let mut t = 0;
        (self.api.QueryPerformanceCounter)(&mut t);
        t as f64 * 1000.0 / self.freq as f64
    }

    /// The game's window, if it is the one in front.
    unsafe fn front(&self) -> P {
        let hwnd = (self.api.GetForegroundWindow)();
        let mut process = 0;
        (self.api.GetWindowThreadProcessId)(hwnd, &mut process);
        if hwnd.is_null() || is_ours(hwnd) || process != self.process {
            return null_mut();
        }
        hwnd
    }

    unsafe fn tick(&mut self) {
        let clock = self.now();
        let now = clock as u64;
        if now < self.retry_at {
            return;
        }
        if let Err(e) = self.update(now, clock) {
            // Windows can refuse for a moment, as when the graphics driver restarts: try again.
            if !core::mem::replace(&mut self.failed, true) {
                log(&format!("can't show the keystrokes now: {e}; trying again"));
            }
            self.retry_at = now + 500;
            self.hide();
        }
    }

    unsafe fn update(&mut self, now: u64, clock: f64) -> Fallible<()> {
        let dt = (clock - self.last).clamp(0.0, 100.0) as f32;
        self.last = clock;
        let settings = SHARED.with(|s| s.as_ref().map(|m| (m.strokes, m.theme.min(THEMES.len() - 1), m.binds)));
        let menu = VISIBLE.load(Ordering::Acquire);
        let front = self.front();
        if !front.is_null() {
            self.game = front;
        } else if self.game.is_null() {
            self.game = GAME.load(Ordering::Acquire) as P;
        }
        let at = self.game_rect();
        let (Some((strokes, theme, binds)), Some(at)) = (settings, at) else {
            self.hide();
            return Ok(());
        };
        if !front.is_null() || menu {
            self.front_at = now;
        }
        // While windows change places there is no front window for a moment: don't blink.
        if !strokes.on || now >= self.front_at + 300 || front.is_null() && !menu && !self.shown {
            self.hide();
            return Ok(());
        }
        let (mut keys, looks) = kbm::take_keys_seen();
        if core::mem::replace(&mut self.looks, looks) != looks {
            self.looked_at = now;
        }
        // What is pressed in the menu isn't for the game.
        if menu || now >= self.looked_at + STILL {
            keys = [0; 4];
        }
        let down = |b: Bind| kbm::has_key(&keys, b);
        let scene = Scene {
            ctx: kbm::current_context(),
            phone: kbm::current_prompts().phone(),
            aiming: down(binds.aim),
        };
        let wheel = kbm::wheel_seen();
        let turned = (core::mem::replace(&mut self.wheel, wheel) != wheel && self.shown).then_some(if wheel & 1 == 1 {
            Bind::WheelUp
        } else {
            Bind::WheelDown
        });
        let api = self.api;
        self.appeared = if self.shown { self.appeared + dt } else { 0.0 };
        self.keys.step(dt, down, turned, &binds, scene);
        self.show(self.keys.cells(&binds, scene, strokes), theme, strokes, at)?;
        if menu != self.under_menu || now >= self.top_at {
            (self.under_menu, self.top_at) = (menu, now + 500);
            // Above the game, but never over the menu.
            let after = if menu { HWND.load(Ordering::Acquire) } else { -1 };
            (api.SetWindowPos)(self.hwnd, after, 0, 0, 0, 0, 0x0413);
        }
        self.look_every(FAST);
        Ok(())
    }

    unsafe fn look_every(&mut self, ms: u32) {
        if core::mem::replace(&mut self.every, ms) != ms {
            (self.api.SetTimer)(self.hwnd, 1, ms, null_mut());
        }
    }

    unsafe fn hide(&mut self) {
        if core::mem::replace(&mut self.shown, false) {
            (self.api.ShowWindow)(self.hwnd, 0);
            self.keys = Shown::default();
            self.drawn = None;
        }
        self.look_every(SLOW);
    }

    unsafe fn game_rect(&self) -> Option<[i32; 4]> {
        let mut r = Rect::default();
        let there = !self.game.is_null() && (self.api.IsIconic)(self.game) == 0 && (self.api.GetWindowRect)(self.game, &mut r) != 0;
        (there && r.r - r.l >= 400 && r.b - r.t >= 300).then_some([r.l, r.t, r.r, r.b])
    }

    unsafe fn show(&mut self, cells: Vec<Cell>, theme: usize, strokes: Strokes, game: [i32; 4]) -> Fallible<()> {
        let (place, scale) = strokes.place(game);
        let alpha = ((self.appeared / APPEAR).min(1.0) * 255.0) as u32;
        let new = Some((cells, theme, place, alpha));
        if self.drawn == new {
            return Ok(());
        }
        let a = self.api;
        let [x, y, w, h] = place;
        // Only the keys that changed are drawn again, unless the picture is new or its colours are.
        let mut old = self.drawn.take().filter(|d| d.1 == theme && d.2[2..] == place[2..]);
        if self.picture.as_ref().is_none_or(|p| (p.w, p.h) != (w, h)) {
            let fresh = Picture::new(&a, w, h)?;
            if let Some(old) = self.picture.replace(fresh) {
                old.free(&a);
            }
            old = None;
        }
        let (Some(p), Some((cells, ..))) = (&self.picture, &new) else {
            return Ok(());
        };
        let mut parts: Vec<Rect> = Vec::new();
        if let Some((was, ..)) = &old {
            // The cells keep their order; only the last one comes and goes.
            for i in 0..was.len().max(cells.len()) {
                let (o, n) = (was.get(i), cells.get(i));
                if o != n {
                    parts.extend([o, n].into_iter().flatten().map(|c| area(c, REACH, scale, w, h)));
                }
            }
            parts.dedup();
        } else {
            parts.push(Rect { l: 0, t: 0, r: w, b: h });
        }
        for r in &parts {
            (a.GdipResetWorldTransform)(p.g);
            (a.GdipSetClipRectI)(p.g, r.l, r.t, r.r - r.l, r.b - r.t, 0);
            (a.GdipGraphicsClear)(p.g, 0);
            (a.GdipScaleWorldTransform)(p.g, scale, scale, 0);
            (a.GdipTranslateWorldTransform)(p.g, PAD, PAD, 0);
            let here = |c: &Cell, reach| {
                let q = area(c, reach, scale, w, h);
                q.l < r.r && q.r > r.l && q.t < r.b && q.b > r.t
            };
            for c in cells.iter().filter(|c| here(c, REACH)) {
                self.draw.stroke_light(&a, p.g, c, &THEMES[theme].colours);
            }
            for c in cells.iter().filter(|c| here(c, 0.0)) {
                self.draw.stroke(&a, p.g, c, &THEMES[theme].colours);
            }
        }
        (a.GdipFlush)(p.g, 1);
        // Per-pixel alpha, and all of it together.
        let blend: u32 = 0x0100_0000 | alpha << 16;
        // Windows only takes over what changed, which matters on a big screen.
        let dirty = parts.iter().copied().reduce(|a, b| Rect {
            l: a.l.min(b.l),
            t: a.t.min(b.t),
            r: a.r.max(b.r),
            b: a.b.max(b.b),
        });
        let same_look = old.is_some_and(|o| o.2 == place && o.3 == alpha) && self.shown;
        let info = LayeredInfo {
            size: core::mem::size_of::<LayeredInfo>() as u32,
            to: null_mut(),
            at: &[x, y],
            wh: &[w, h],
            from: p.dc,
            from_at: &[0, 0],
            key: 0,
            blend: &blend,
            flags: 2,
            dirty: dirty.as_ref().filter(|_| same_look).map_or(null(), |r| r),
        };
        if (a.UpdateLayeredWindowIndirect)(self.hwnd, &info) == 0 {
            return Err("Windows didn't take the picture".into());
        }
        if !core::mem::replace(&mut self.shown, true) {
            // Without becoming the active window.
            (a.ShowWindow)(self.hwnd, 8);
            self.top_at = 0;
        }
        self.drawn = new;
        Ok(())
    }
}

/// How far a key's shadow and light reach: less than the gap, so a key can change without its neighbours.
const REACH: f32 = 5.0;

/// The pixels a key can touch in a picture of that size, `reach` around it.
fn area(c: &Cell, reach: f32, scale: f32, w: i32, h: i32) -> Rect {
    let [x, y, cw, ch] = c.at;
    let from = |v: f32, max: i32| (((v + PAD - reach) * scale) as i32).clamp(0, max);
    let to = |v: f32, max: i32| {
        let v = (v + PAD + reach) * scale;
        (v as i32 + i32::from(v > v as i32 as f32)).clamp(0, max)
    };
    Rect {
        l: from(x, w),
        t: from(y, h),
        r: to(x + cw, w),
        b: to(y + ch, h),
    }
}

impl Draw {
    /// What is around a key: its shadow, and its light when it is down.
    unsafe fn stroke_light(&self, a: &Api, g: P, k: &Cell, c: &[u32; 13]) {
        let [x, y, w, h] = k.at;
        let soft = |out: f32, below: f32, colour: [f32; 3], alpha: f32| {
            let d = 18.0 + 2.0 * out;
            let c = argb(colour, alpha * k.alpha);
            self.round(a, g, x - out, y - out + below, w + 2.0 * out, h + 2.0 * out, d, c);
        };
        for out in [1.0, 3.0] {
            soft(out, 2.0, [0.0; 3], 0.15 * (1.0 - 0.6 * k.lit));
        }
        if k.lit > 0.0 {
            for out in [1.5, 3.0, 5.0] {
                soft(out, 0.0, split(c[6]), 0.13 * k.lit);
            }
        }
    }

    unsafe fn stroke(&mut self, a: &Api, g: P, k: &Cell, c: &[u32; 13]) {
        let mix = |from: u32, to: u32| {
            let (from, to) = (split(from), split(to));
            [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * k.lit)
        };
        let [x, y, w, h] = k.at;
        let (fill, ink) = (mix(c[1], c[6]), argb(mix(c[4], c[7]), k.alpha));
        let faint = |v: f32| (v + (0.95 - v) * k.lit) * k.alpha;
        // The side below the face goes away as the key goes down.
        let deep = 4.0 * k.lit;
        self.round(a, g, x, y + deep, w, h - deep, 18.0, argb(fill.map(|v| v * 0.55), faint(0.75)));
        let (y, h) = (y + deep, h - 4.0);
        // A thin lighter rim, then the face.
        self.round(
            a,
            g,
            x,
            y,
            w,
            h,
            18.0,
            argb(mix(c[9], c[6]).map(|v| (v * 1.25 + 10.0).min(255.0)), faint(0.60)),
        );
        self.round(a, g, x + 1.0, y + 1.0, w - 2.0, h - 2.0, 16.0, argb(fill, faint(0.80)));
        // Letters by where they stand: they are as high above that line as their size, plus the 2 `line` adds.
        let mut line = |t: &str, bold, size: u32, align, left: f32, room: f32, foot: f32| {
            let top = y + h / 2.0 + foot - size as f32 - 2.0;
            self.line(a, g, t, bold, size, align, x + left, top, room, ink);
        };
        if k.wide {
            line(k.name, true, 21, Align::Left, 12.0, w - 24.0, 7.5);
            let name = self.width(a, g, k.name, true) * 21.0;
            let left = 20.0 + name;
            let top = y + h / 2.0 + 7.5 - 20.0;
            self.line(a, g, k.label, false, 18, Align::Right, x + left, top, w - 12.0 - left, ink);
        } else if k.label.is_empty() {
            line(k.name, true, 22, Align::Centre, 4.0, w - 8.0, 8.0);
        } else {
            line(k.name, true, 22, Align::Centre, 4.0, w - 8.0, -1.0);
            line(k.label, false, 15, Align::Centre, 3.0, w - 6.0, 16.0);
        }
    }
}
