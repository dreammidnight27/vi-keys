//! The menu as a window of its own, over the game and everything else, with the normal mouse.
//! It shows the same boxes as the in-game screen (`board`), drawn here with GDI+.
//!
//! The window has its own thread, so it keeps working when the game stops running while it isn't
//! in front. Saving needs the game's thread: the window leaves its state in `SHARED` and queues the
//! `save_keys` action. While the window is in front the game gets no keys (`kbm` asks `is_ours`).

use alloc::string::String;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::board::{Board, Keys, Mode, Then};
use crate::kbm::Bind;
use crate::menu_ui::{is_mod, Combo, Model, ACTIONS, PRESSABLE};

/// A lock for short copies only (the framework's needs the game's imports).
pub struct Spin<T> {
    busy: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: `with` gives one thread at a time the value.
unsafe impl<T: Send> Sync for Spin<T> {}

impl<T> Spin<T> {
    pub const fn new(value: T) -> Self {
        Self {
            busy: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        let mut tries = 0;
        while self.busy.swap(true, Ordering::Acquire) {
            tries += 1;
            if tries < 100 {
                core::hint::spin_loop();
            } else {
                // Windows stopped the thread that has it: let that one go on.
                rest();
            }
        }
        // SAFETY: `busy` is held.
        let out = f(unsafe { &mut *self.value.get() });
        self.busy.store(false, Ordering::Release);
        out
    }
}

fn rest() {
    #[cfg(not(test))]
    viper_rt::sys::sleep_ms(1);
    #[cfg(test)]
    std::thread::sleep(std::time::Duration::from_millis(1));
}

/// The keys and settings as last changed, by the window or by the in-game screen.
pub static SHARED: Spin<Option<Model>> = Spin::new(None);

/// What a key press, click or movement asks the window to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    Nothing,
    Save,
    Close,
}

/// The window's contents, without the window.
pub struct Ui {
    pub board: Board,
    pub model: Model,
    /// Ctrl, Shift or Alt, down while a new key is waited for. It is that key once it is let go: until
    /// then it may be a part of the menu's own keys, or of Alt+Tab.
    waiting: Option<Bind>,
}

impl Ui {
    pub fn new(model: Model) -> Self {
        let mut board = Board::new();
        board.in_window = true;
        Self {
            board,
            model,
            waiting: None,
        }
    }

    fn on(&mut self, f: impl FnOnce(&mut Board, &mut Keys<'_>) -> Then) -> Does {
        let before = self.model.menu_key;
        let then = f(&mut self.board, &mut self.model.keys());
        if self.model.menu_key != before {
            // Also when it is the first one again: the file may hold the one in between.
            self.model.picked_key = Some(self.model.menu_key);
        }
        match then {
            Then::Nothing => Does::Nothing,
            Then::Changed => Does::Save,
            Then::Close => Does::Close,
        }
    }

    /// The pointer is at `x`, `y` on the 1920x1080 screen the boxes are laid out on.
    pub fn point(&mut self, x: f32, y: f32) -> Does {
        self.on(|b, k| {
            b.point_at(k, x, y);
            b.drag(k)
        })
    }

    pub fn click(&mut self) -> Does {
        self.waiting = None;
        self.on(|b, k| b.click(k))
    }

    /// A key was let go.
    pub fn release(&mut self, b: Bind) -> Does {
        if self.waiting != Some(b) {
            return Does::Nothing;
        }
        self.waiting = None;
        if !matches!(self.board.mode, Mode::Listening(_)) {
            return Does::Nothing;
        }
        self.on(|board, k| board.give(k, b))
    }

    /// The keyboard went to another window.
    pub fn away(&mut self) {
        self.waiting = None;
    }

    /// Waiting for a new key, so none of them work the menu.
    pub fn listening(&self) -> bool {
        matches!(self.board.mode, Mode::MenuKey | Mode::Listening(_))
    }

    /// A key, mouse button (not the left one) or wheel turn, with the Ctrl, Shift and Alt held.
    pub fn press(&mut self, b: Bind, mods: Combo) -> Does {
        use Bind::*;
        let mouse = matches!(b, Rmb | Mmb | XButton1 | XButton2 | WheelUp | WheelDown);
        match self.board.mode {
            Mode::MenuKey => {
                self.board.mods = mods;
                if b == Esc {
                    self.board.cancel();
                } else if !mouse && !is_mod(b) {
                    return self.on(|board, k| board.give(k, b));
                }
                return Does::Nothing;
            }
            Mode::Listening(i) => {
                if b == Esc && ACTIONS[i].key != "bind_pause" {
                    self.waiting.take();
                    self.board.cancel();
                    return Does::Nothing;
                }
                if is_mod(b) {
                    self.waiting = Some(b);
                    return Does::Nothing;
                }
                self.waiting.take();
                // A key on its own is the new key, even the menu's.
                if self.model.opens_as_combo(b, mods) {
                    self.board.cancel();
                    return Does::Close;
                }
                return self.on(|board, k| board.give(k, b));
            }
            _ => {}
        }
        if b.vks().iter().any(|&vk| self.model.opens(vk, mods)) {
            return Does::Close;
        }
        let going_back = self.board.mode != Mode::Normal;
        self.on(|board, k| {
            match b {
                Esc | Backspace if going_back => board.cancel(),
                Up => board.go(k, 0.0, -1.0),
                Down => board.go(k, 0.0, 1.0),
                Left => board.go(k, -1.0, 0.0),
                Right => board.go(k, 1.0, 0.0),
                Enter => return board.enter(k),
                WheelUp | WheelDown => return board.wheel(k, b == WheelUp),
                _ => board.look_at(b),
            }
            Then::Nothing
        })
    }
}

/// Size of the window on a screen of `w` by `h` pixels, as a scale of the layout: about three
/// quarters of the screen, but still readable on a small one.
fn fit(w: f32, h: f32) -> f32 {
    let share = |s: f32| (w * s / AREA_W).min(h * (s + 0.03) / AREA_H);
    share(0.75).max(0.7).min(share(0.9)).max(0.1)
}

/// The part of the 1920x1080 layout inside its panel.
const AREA_W: f32 = 1640.0;
const AREA_H: f32 = 940.0;

/// The key for a virtual-key code from a window message.
pub fn bind_of(vk: u8) -> Option<Bind> {
    match vk {
        0x10 | 0xA0 | 0xA1 => Some(Bind::Shift),
        0x11 | 0xA2 | 0xA3 => Some(Bind::Ctrl),
        0x12 | 0xA4 => Some(Bind::LAlt),
        0xA5 => Some(Bind::RAlt),
        _ => PRESSABLE.iter().copied().find(|b| !is_mod(*b) && b.vks().contains(&vk)),
    }
}

/// Whether `hwnd` is the menu's window, so not the game's.
pub fn is_ours(hwnd: *mut core::ffi::c_void) -> bool {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return !hwnd.is_null() && hwnd as isize == win::HWND.load(Ordering::Acquire);
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
    {
        let _ = hwnd;
        false
    }
}

/// Opens the window with what is in `SHARED`, or brings it to the front. `false`: no window here.
pub fn open() -> bool {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return win::open();
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
    false
}

/// The keystrokes overlay is turned on. Apart from `SHARED`, so that the game's thread never waits to know.
static STROKES_ON: AtomicBool = AtomicBool::new(false);

/// Notes whether the keystrokes overlay is turned on; whoever changes the setting in `SHARED` calls this.
pub fn set_strokes(on: bool) {
    STROKES_ON.store(on, Ordering::Release);
}

/// Starts the keystrokes overlay once it is turned on. After that it looks at the settings itself.
pub fn show_strokes() {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    if STROKES_ON.load(Ordering::Acquire) {
        win::overlay::start();
    }
}

/// The action that opens the in-game screen instead.
pub const INGAME: &str = "ingame_menu";
pub const SAVE: &str = "save_keys";

fn log(text: &str) {
    if cfg!(not(test)) {
        viper::log!("keys window    {text}");
    }
    #[cfg(test)]
    std::println!("log: {text}");
}

/// For errors: what went wrong, in the log.
type Fallible<T> = Result<T, String>;

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod win {
    use super::*;
    use crate::board::{Box, CLASH, FOCUS, PICKED, THEIRS, THEMES, USED};
    use crate::logo::{Logo, LETTERS, LOGOS};
    use alloc::collections::BTreeMap;
    use alloc::format;
    use alloc::string::ToString;
    use alloc::vec::Vec;
    use core::ffi::c_void;
    use core::ptr::{null, null_mut};
    use core::sync::atomic::{AtomicIsize, AtomicPtr, AtomicU64, AtomicU8};
    use viper::host;

    pub(super) mod overlay;

    type P = *mut c_void;

    macro_rules! api {
        ($($dll:literal { $($name:ident($($t:ty),*) -> $r:ty;)* })*) => {
            /// Windows functions: a VIper mod has no imports, so they are looked up.
            #[allow(non_snake_case)]
            #[derive(Clone, Copy)]
            struct Api { $($($name: unsafe extern "system" fn($($t),*) -> $r,)*)* }
            impl Api {
                #[allow(clippy::missing_transmute_annotations)]
                unsafe fn load() -> Fallible<Self> {
                    $(need($dll)?;)*
                    Ok(Self { $($($name: core::mem::transmute(find($dll, stringify!($name))?),)*)* })
                }
            }
        };
    }

    api! {
        "kernel32.dll" {
            GetModuleHandleW(*const u16) -> P;
            GetCurrentProcessId() -> u32;
            QueryPerformanceCounter(*mut i64) -> i32;
            QueryPerformanceFrequency(*mut i64) -> i32;
            SetThreadPriority(isize, i32) -> i32;
        }
        "user32.dll" {
            RegisterClassExW(*const WndClass) -> u16;
            CreateWindowExW(u32, *const u16, *const u16, u32, i32, i32, i32, i32, P, P, P, P) -> P;
            GetMessageW(*mut Msg, P, u32, u32) -> i32;
            DispatchMessageW(*const Msg) -> isize;
            LoadCursorW(P, usize) -> P;
            ShowWindow(P, i32) -> i32;
            SetForegroundWindow(P) -> i32;
            GetForegroundWindow() -> P;
            GetWindowThreadProcessId(P, *mut u32) -> u32;
            SetTimer(P, usize, u32, P) -> usize;
            KillTimer(P, usize) -> i32;
            BeginPaint(P, *mut Paint) -> P;
            EndPaint(P, *const Paint) -> i32;
            GetDC(P) -> P;
            ReleaseDC(P, P) -> i32;
            GetWindowRect(P, *mut Rect) -> i32;
            SetWindowPos(P, isize, i32, i32, i32, i32, u32) -> i32;
            ShowWindowAsync(P, i32) -> i32;
            IsWindow(P) -> i32;
            IsIconic(P) -> i32;
            MonitorFromWindow(P, u32) -> P;
            GetMonitorInfoW(P, *mut Monitor) -> i32;
            SetCapture(P) -> P;
            ReleaseCapture() -> i32;
            ClipCursor(*const Rect) -> i32;
            GetClipCursor(*mut Rect) -> i32;
            GetCursorPos(*mut [i32; 2]) -> i32;
            SetCursorPos(i32, i32) -> i32;
            SetCursor(P) -> P;
            GetAsyncKeyState(i32) -> i16;
            GetKeyState(i32) -> i16;
            UpdateLayeredWindowIndirect(P, *const LayeredInfo) -> i32;
        }
        "gdi32.dll" {
            CreateCompatibleDC(P) -> P;
            CreateDIBSection(P, *const Bitmap, u32, *mut *mut u8, P, u32) -> P;
            SelectObject(P, P) -> P;
            DeleteObject(P) -> i32;
            DeleteDC(P) -> i32;
            BitBlt(P, i32, i32, i32, i32, P, i32, i32, u32) -> i32;
        }
        "gdiplus.dll" {
            GdiplusStartup(*mut usize, *const Startup, P) -> i32;
            GdipCreateFromHDC(P, *mut P) -> i32;
            GdipDeleteGraphics(P) -> i32;
            GdipCreateBitmapFromScan0(i32, i32, i32, i32, *mut u8, *mut P) -> i32;
            GdipGetImageGraphicsContext(P, *mut P) -> i32;
            GdipDisposeImage(P) -> i32;
            GdipFlush(P, i32) -> i32;
            GdipResetWorldTransform(P) -> i32;
            GdipSetClipRectI(P, i32, i32, i32, i32, i32) -> i32;
            GdipFillRectangle(P, P, f32, f32, f32, f32) -> i32;
            GdipSetSmoothingMode(P, i32) -> i32;
            GdipSetPixelOffsetMode(P, i32) -> i32;
            GdipSetTextRenderingHint(P, i32) -> i32;
            GdipGraphicsClear(P, u32) -> i32;
            GdipScaleWorldTransform(P, f32, f32, i32) -> i32;
            GdipTranslateWorldTransform(P, f32, f32, i32) -> i32;
            GdipCreateSolidFill(u32, *mut P) -> i32;
            GdipSetSolidFillColor(P, u32) -> i32;
            GdipCreatePath(i32, *mut P) -> i32;
            GdipResetPath(P) -> i32;
            GdipAddPathArc(P, f32, f32, f32, f32, f32, f32) -> i32;
            GdipAddPathLine(P, f32, f32, f32, f32) -> i32;
            GdipClosePathFigure(P) -> i32;
            GdipFillPath(P, P, P) -> i32;
            GdipAddPathLine2(P, *const [f32; 2], i32) -> i32;
            GdipCreateLineBrush(*const [f32; 2], *const [f32; 2], u32, u32, i32, *mut P) -> i32;
            GdipSetLinePresetBlend(P, *const u32, *const f32, i32) -> i32;
            GdipDeleteBrush(P) -> i32;
            GdipFillEllipse(P, P, f32, f32, f32, f32) -> i32;
            GdipNewPrivateFontCollection(*mut P) -> i32;
            GdipPrivateAddMemoryFont(P, *const u8, i32) -> i32;
            GdipGetFontCollectionFamilyList(P, i32, *mut P, *mut i32) -> i32;
            GdipGetGenericFontFamilySansSerif(*mut P) -> i32;
            GdipCreateFont(P, f32, i32, i32, *mut P) -> i32;
            GdipStringFormatGetGenericTypographic(*mut P) -> i32;
            GdipDrawString(P, *const u16, i32, P, *const RectF, P, P) -> i32;
            GdipMeasureString(P, *const u16, i32, P, *const RectF, P, *mut RectF, *mut i32, *mut i32) -> i32;
        }
    }

    #[repr(C)]
    struct WndClass {
        size: u32,
        style: u32,
        proc: unsafe extern "system" fn(P, u32, usize, isize) -> isize,
        extra: [i32; 2],
        instance: P,
        icon: P,
        cursor: P,
        background: P,
        menu: *const u16,
        name: *const u16,
        icon_small: P,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default, PartialEq, Debug)]
    struct Rect {
        l: i32,
        t: i32,
        r: i32,
        b: i32,
    }
    #[repr(C)]
    struct Msg {
        hwnd: P,
        msg: u32,
        w: usize,
        l: isize,
        rest: [u32; 5],
    }
    #[repr(C)]
    struct Paint {
        dc: P,
        erase: i32,
        rect: Rect,
        rest: [u32; 10],
    }
    #[repr(C)]
    struct Monitor {
        size: u32,
        all: Rect,
        work: Rect,
        flags: u32,
    }
    /// `BITMAPINFOHEADER`.
    #[repr(C)]
    struct Bitmap {
        size: u32,
        w: i32,
        h: i32,
        planes: u16,
        bits: u16,
        rest: [u32; 6],
    }
    /// `UPDATELAYEREDWINDOWINFO`.
    #[repr(C)]
    struct LayeredInfo {
        size: u32,
        to: P,
        at: *const [i32; 2],
        wh: *const [i32; 2],
        from: P,
        from_at: *const [i32; 2],
        key: u32,
        blend: *const u32,
        flags: u32,
        dirty: *const Rect,
    }
    impl Bitmap {
        /// Top row first, 32 bits a pixel.
        fn new(w: i32, h: i32) -> Self {
            Self {
                size: 40,
                w,
                h: -h,
                planes: 1,
                bits: 32,
                rest: [0; 6],
            }
        }
    }
    #[repr(C)]
    struct Startup {
        version: u32,
        callback: P,
        no_thread: i32,
        no_codecs: i32,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct RectF {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// Loads `dll` if the game hasn't.
    unsafe fn need(dll: &str) -> Fallible<()> {
        let load: unsafe extern "system" fn(*const u16) -> P = core::mem::transmute(find("kernel32.dll", "LoadLibraryW")?);
        if load(wide(dll).as_ptr()).is_null() {
            Err(format!("{dll} didn't load"))
        } else {
            Ok(())
        }
    }

    unsafe fn find(dll: &str, name: &str) -> Fallible<usize> {
        host::resolve_proc(dll, name)
            .or_else(|| host::resolve_proc("kernelbase.dll", name))
            .map(|p| p as usize)
            .ok_or_else(|| format!("{name} not found"))
    }

    pub(super) static HWND: AtomicIsize = AtomicIsize::new(0);
    /// The window to go back to.
    static GAME: AtomicIsize = AtomicIsize::new(0);
    /// 0: no thread yet, 1: running, 2: no window possible.
    static STATE: AtomicU8 = AtomicU8::new(0);
    static WINDOW: AtomicPtr<Window> = AtomicPtr::new(null_mut());
    /// The window's code is running: messages Windows sends meanwhile get the default answer.
    static INSIDE: AtomicBool = AtomicBool::new(false);
    pub(super) static VISIBLE: AtomicBool = AtomicBool::new(false);
    /// When it closed (`GetTickCount64`).
    static CLOSED_AT: AtomicU64 = AtomicU64::new(0);
    /// The key that closed it was still down then.
    static CLOSED_DOWN: AtomicBool = AtomicBool::new(false);

    const WM_OPEN: u32 = 0x8001;

    // Windows' own messages, keys and menu commands (winuser.h).
    const WM_PAINT: u32 = 0x000F;
    const WM_CLOSE: u32 = 0x0010;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_SETCURSOR: u32 = 0x0020;
    const WM_DISPLAYCHANGE: u32 = 0x007E;
    const WM_NCHITTEST: u32 = 0x0084;
    const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
    const WM_NCRBUTTONDOWN: u32 = 0x00A4;
    const WM_NCRBUTTONUP: u32 = 0x00A5;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_KEYUP: u32 = 0x0101;
    const WM_CHAR: u32 = 0x0102;
    const WM_SYSKEYDOWN: u32 = 0x0104;
    const WM_SYSKEYUP: u32 = 0x0105;
    const WM_SYSCHAR: u32 = 0x0106;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const WM_TIMER: u32 = 0x0113;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONDOWN: u32 = 0x0204;
    const WM_RBUTTONDBLCLK: u32 = 0x0206;
    const WM_MBUTTONDOWN: u32 = 0x0207;
    const WM_MBUTTONDBLCLK: u32 = 0x0209;
    const WM_MOUSEWHEEL: u32 = 0x020A;
    const WM_XBUTTONDOWN: u32 = 0x020B;
    const WM_XBUTTONDBLCLK: u32 = 0x020D;
    const WM_CAPTURECHANGED: u32 = 0x0215;
    const WM_ENTERSIZEMOVE: u32 = 0x0231;
    const WM_EXITSIZEMOVE: u32 = 0x0232;
    const WM_DPICHANGED: u32 = 0x02E0;
    const VK_LBUTTON: u8 = 0x01;
    const VK_RBUTTON: u8 = 0x02;
    const VK_SHIFT: u8 = 0x10;
    const VK_CONTROL: u8 = 0x11;
    const VK_MENU: u8 = 0x12;
    const VK_F4: u8 = 0x73;
    const SC_SIZE: usize = 0xF000;
    const SC_MINIMIZE: usize = 0xF020;
    const SC_MAXIMIZE: usize = 0xF030;
    const SC_KEYMENU: usize = 0xF100;
    /// No frame of Windows' own: nothing to resize, minimise or maximise by accident.
    const STYLE: u32 = 0x8000_0000;
    /// Always on top, and in the taskbar.
    const STYLE_EX: u32 = 0x0004_0008;
    /// The corner of the 1920x1080 layout's panel.
    const AREA_X: f32 = 140.0;
    const AREA_Y: f32 = 70.0;
    /// The bottom of the header in the layout: above it, the window can be dragged.
    const HEADER: f32 = 160.0;

    /// A millisecond, in microseconds.
    const MS: u64 = 1000;
    /// How long Windows has to tell the menu about a press of the hotkey.
    const UNHEARD: u64 = 60 * MS;
    /// How long after that the same press can still be noticed another way.
    const HEARD: u64 = 300 * MS;

    unsafe fn ticks() -> u64 {
        find("kernel32.dll", "GetTickCount64").map_or(0, |f| core::mem::transmute::<usize, unsafe extern "system" fn() -> u64>(f)())
    }

    /// The game's window, if it is the one in front.
    unsafe fn front_game() -> P {
        let (Ok(front), Ok(owner), Ok(me)) = (
            find("user32.dll", "GetForegroundWindow"),
            find("user32.dll", "GetWindowThreadProcessId"),
            find("kernel32.dll", "GetCurrentProcessId"),
        ) else {
            return null_mut();
        };
        let front: unsafe extern "system" fn() -> P = core::mem::transmute(front);
        let owner: unsafe extern "system" fn(P, *mut u32) -> u32 = core::mem::transmute(owner);
        let me: unsafe extern "system" fn() -> u32 = core::mem::transmute(me);
        let hwnd = front();
        let mut process = 0;
        owner(hwnd, &mut process);
        if hwnd.is_null() || is_ours(hwnd) || process != me() {
            return null_mut();
        }
        hwnd
    }

    /// Starts a thread of our own.
    unsafe fn spawn(run: unsafe extern "system" fn(P) -> u32) -> bool {
        let Ok(f) = find("kernel32.dll", "CreateThread") else {
            return false;
        };
        let create: unsafe extern "system" fn(P, usize, unsafe extern "system" fn(P) -> u32, P, u32, P) -> P = core::mem::transmute(f);
        !create(null_mut(), 0, run, null_mut(), 0, null_mut()).is_null()
    }

    /// Real pixels for this thread: else Windows stretches its window on a scaled screen, which looks blurry.
    unsafe fn real_pixels() {
        if let Ok(f) = find("user32.dll", "SetThreadDpiAwarenessContext") {
            let set: unsafe extern "system" fn(isize) -> isize = core::mem::transmute(f);
            if set(-4) == 0 {
                set(-3);
            }
        }
    }

    /// It closed so shortly ago that the game may only now notice that press. It is a new one if the key is down again.
    unsafe fn just_closed() -> bool {
        if VISIBLE.load(Ordering::Acquire) || ticks() >= CLOSED_AT.load(Ordering::Acquire) + 250 {
            return false;
        }
        CLOSED_DOWN.load(Ordering::Acquire) || !hotkey_down()
    }

    /// Whether a key that opens the menu is down right now.
    fn hotkey_down() -> bool {
        let keys = SHARED.with(|s| s.as_ref().map(Model::openers)).unwrap_or_default();
        keys.iter().any(|c| host::async_key_down(i32::from(c.key.vk())))
    }

    pub fn open() -> bool {
        // SAFETY: plain Win32 calls with the signatures of their documentation.
        unsafe {
            if just_closed() {
                return true;
            }
            let game = front_game();
            if !game.is_null() {
                GAME.store(game as isize, Ordering::Release);
            }
            match STATE.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => {
                    let ok = spawn(thread);
                    if !ok {
                        STATE.store(2, Ordering::Release);
                    }
                    ok
                }
                Err(1) => {
                    let hwnd = HWND.load(Ordering::Acquire) as P;
                    if let (false, Ok(f)) = (hwnd.is_null(), find("user32.dll", "PostMessageW")) {
                        let post: unsafe extern "system" fn(P, u32, usize, isize) -> i32 = core::mem::transmute(f);
                        // Whether the player pressed it with the menu there: then it is to close.
                        post(hwnd, WM_OPEN, usize::from(VISIBLE.load(Ordering::Acquire) && hotkey_down()), 0);
                    }
                    true
                }
                Err(_) => false,
            }
        }
    }

    unsafe extern "system" fn thread(_: P) -> u32 {
        let done = run();
        // Windows closes a window with its thread.
        WINDOW.store(null_mut(), Ordering::Release);
        HWND.store(0, Ordering::Release);
        VISIBLE.store(false, Ordering::Release);
        STATE.store(2, Ordering::Release);
        if let Err(e) = done {
            log(&format!("can't open: {e}; showing the menu in the game"));
            queue(INGAME);
        }
        0
    }

    /// Has the game's thread run an action. `false`: it can't take one now.
    fn queue(action: &str) -> bool {
        if cfg!(test) {
            log(&format!("{action} queued"));
            return true;
        }
        viper::__private::queue_action(action.as_bytes()) == 0
    }

    unsafe fn dwm(hwnd: P, what: u32, value: i32) -> bool {
        let Ok(f) = need("dwmapi.dll").and_then(|()| find("dwmapi.dll", "DwmSetWindowAttribute")) else {
            return false;
        };
        let set: unsafe extern "system" fn(P, u32, *const i32, u32) -> i32 = core::mem::transmute(f);
        set(hwnd, what, &value, 4) == 0
    }

    unsafe fn run() -> Fallible<()> {
        real_pixels();
        let api = Api::load()?;
        // A bit ahead of the game's many threads, so the pointer and sliders don't stutter.
        (api.SetThreadPriority)(-2, 1);
        let draw = Draw::new(&api)?;
        let instance = (api.GetModuleHandleW)(null());
        let name = wide("VIKeysWindow");
        let arrow = (api.LoadCursorW)(null_mut(), 32512);
        let class = WndClass {
            size: core::mem::size_of::<WndClass>() as u32,
            style: 0x0002_0000, // a shadow
            proc: window_proc,
            extra: [0; 2],
            instance,
            icon: null_mut(),
            cursor: arrow,
            background: null_mut(),
            menu: null(),
            name: name.as_ptr(),
            icon_small: null_mut(),
        };
        if (api.RegisterClassExW)(&class) == 0 {
            return Err("RegisterClassExW failed".into());
        }
        let Some(model) = SHARED.with(|s| s.clone()) else {
            return Err("no settings yet".into());
        };
        let title = wide("VI Keys");
        let hwnd = (api.CreateWindowExW)(
            STYLE_EX,
            name.as_ptr(),
            title.as_ptr(),
            STYLE,
            0,
            0,
            100,
            100,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return Err("CreateWindowExW failed".into());
        }
        // From here on the game's input code must know this window isn't the game.
        HWND.store(hwnd as isize, Ordering::Release);
        let mut freq = 0;
        (api.QueryPerformanceFrequency)(&mut freq);
        let mut window = Window {
            api,
            hwnd,
            freq: freq.max(1) as u64,
            cursors: [arrow, (api.LoadCursorW)(null_mut(), 32649)],
            // Windows 11 rounds the corners and draws the edge; before it, the edge is ours.
            edge: !dwm(hwnd, 33, 2),
            ui: Ui::new(model),
            draw,
            back: Back {
                dc: null_mut(),
                bmp: null_mut(),
                g: null_mut(),
                bits: null_mut(),
                w: 0,
                h: 0,
            },
            drawn: Vec::new(),
            theme: usize::MAX,
            monitor: Rect::default(),
            closing: None,
            spent: Vec::new(),
            opened: 0,
            opener_up: false,
            seen_down: true,
            unheard: None,
            heard: None,
            last: 0,
            save_at: None,
            save_late: false,
            top_at: 0,
            away: None,
            taken: 0,
            front_since: 0,
            glide: None,
            held: None,
            moving: false,
            wheel: 0,
        };
        window.show()?;
        WINDOW.store(&mut window, Ordering::Release);
        window.come_to_front();
        log("open");
        let mut msg: Msg = core::mem::zeroed();
        while (api.GetMessageW)(&mut msg, null_mut(), 0, 0) > 0 {
            (api.DispatchMessageW)(&msg);
        }
        Ok(())
    }

    /// A box as it looks now, on its way to how it should look.
    #[derive(Clone, Copy, PartialEq)]
    struct Look {
        fill: [f32; 3],
        ink: [f32; 3],
        focus: f32,
        clash: f32,
        theirs: f32,
        gauge: f32,
    }

    impl Look {
        fn of(b: &Box, c: &[u32; 13]) -> Self {
            let (picked, used) = (b.state & PICKED != 0, b.state & USED != 0);
            let fill = match b.kind {
                "panel" => c[0],
                "row" => c[1],
                _ if picked => c[6],
                _ if used => c[3],
                _ => c[2],
            };
            let ink = match b.kind {
                "text" => c[5],
                "note" => c[12],
                "title" => c[4],
                _ if picked => c[7],
                _ if used => c[8],
                "key" => c[5],
                _ => c[4],
            };
            let on = |bit: u8| if b.state & bit != 0 { 1.0 } else { 0.0 };
            let gauge = if b.kind == "theme" {
                on(USED)
            } else {
                b.sub().parse().unwrap_or(0.0)
            };
            Self {
                fill: split(fill),
                ink: split(ink),
                focus: on(FOCUS),
                clash: on(CLASH),
                theirs: on(THEIRS),
                gauge: if matches!(b.kind, "gauge" | "theme") { gauge } else { 0.0 },
            }
        }

        /// Goes `part` of the way there.
        fn step(&mut self, to: &Self, part: f32) {
            let near = |a: &mut f32, b: f32, small: f32| *a = if (b - *a).abs() <= small { b } else { *a + (b - *a) * part };
            for i in 0..3 {
                near(&mut self.fill[i], to.fill[i], 2.0);
                near(&mut self.ink[i], to.ink[i], 2.0);
            }
            near(&mut self.focus, to.focus, 0.02);
            near(&mut self.clash, to.clash, 0.02);
            near(&mut self.theirs, to.theirs, 0.02);
            near(&mut self.gauge, to.gauge, 0.001);
        }
    }

    fn split(c: u32) -> [f32; 3] {
        [16, 8, 0].map(|s| ((c >> s) & 255) as f32)
    }

    fn argb(c: [f32; 3], alpha: f32) -> u32 {
        let [r, g, b] = c.map(|v| v as u32 & 255);
        ((alpha.clamp(0.0, 1.0) * 255.0) as u32) << 24 | r << 16 | g << 8 | b
    }

    /// The picture of the window, kept so that only what changed is drawn again.
    struct Back {
        dc: P,
        bmp: P,
        g: P,
        #[cfg_attr(not(test), allow(dead_code))]
        bits: *mut u8,
        w: i32,
        h: i32,
    }

    impl Back {
        unsafe fn free(self, a: &Api) {
            if self.dc.is_null() {
                return;
            }
            (a.GdipDeleteGraphics)(self.g);
            // Before the picture: that can't go while a device context has it.
            (a.DeleteDC)(self.dc);
            (a.DeleteObject)(self.bmp);
        }
    }

    struct Window {
        api: Api,
        hwnd: P,
        /// Of the performance counter.
        freq: u64,
        /// The arrow and the hand.
        cursors: [P; 2],
        /// Draw a thin edge around the window.
        edge: bool,
        ui: Ui,
        draw: Draw,
        back: Back,
        /// The boxes in the picture, as they look there.
        drawn: Vec<(Box, Look)>,
        theme: usize,
        /// The screen it was placed on.
        monitor: Rect,
        /// Closing since then, once these keys and buttons are up: the game must not get the press.
        closing: Option<(u64, Vec<u8>)>,
        /// Ctrl, Shift and Alt of the combination that closes it. They may stay down longer.
        spent: Vec<Bind>,
        opened: u64,
        /// The press that opened the window is over.
        opener_up: bool,
        /// The key of the hotkey was down at the last look.
        seen_down: bool,
        /// A press of the hotkey that Windows hasn't told this window about (yet): its key, what was held, and since when.
        unheard: Option<(u8, Combo, u64)>,
        /// The last press it was told about.
        heard: Option<(u8, Combo, u64)>,
        /// The last `tick`. All times are in microseconds.
        last: u64,
        /// When to save what changed.
        save_at: Option<u64>,
        save_late: bool,
        /// When to put it on top of the other always-on-top windows again.
        top_at: u64,
        /// The game is in front since then, and how often it was taken back.
        away: Option<u64>,
        taken: u32,
        front_since: u64,
        /// The pointer is on its way into the window since then.
        glide: Option<u64>,
        /// The pointer is kept in the window: the rectangle asked for and the one Windows made of it.
        held: Option<(Rect, Rect)>,
        /// The player drags the window.
        moving: bool,
        /// Wheel movement that isn't a whole notch yet.
        wheel: i32,
    }

    impl Window {
        unsafe fn now(&self) -> u64 {
            let mut t = 0;
            (self.api.QueryPerformanceCounter)(&mut t);
            let t = t as u64;
            t / self.freq * 1_000_000 + t % self.freq * 1_000_000 / self.freq
        }

        /// Fresh contents, a place and a first picture, before the window appears.
        unsafe fn show(&mut self) -> Fallible<()> {
            if let Some(m) = SHARED.with(|s| s.clone()) {
                self.ui.model = m;
            }
            self.ui.board.reopen();
            let now = self.now();
            (self.closing, self.away, self.held) = (None, None, None);
            (self.opened, self.last, self.top_at) = (now, now, now);
            (self.opener_up, self.moving, self.taken, self.wheel) = (false, false, 0, 0);
            (self.seen_down, self.unheard, self.heard) = (true, None, None);
            self.glide = Some(now);
            self.drawn.clear();
            self.place()?;
            self.frame(0.0, true);
            VISIBLE.store(true, Ordering::Release);
            (self.api.SetTimer)(self.hwnd, 1, 10, null_mut());
            Ok(())
        }

        unsafe fn come_to_front(&self) {
            (self.api.ShowWindow)(self.hwnd, if (self.api.IsIconic)(self.hwnd) != 0 { 9 } else { 5 });
            (self.api.SetForegroundWindow)(self.hwnd);
        }

        unsafe fn rect(&self) -> Rect {
            let mut r = Rect::default();
            (self.api.GetWindowRect)(self.hwnd, &mut r);
            r
        }

        unsafe fn screen_of(&self, hwnd: P, nearest: u32) -> Rect {
            let mut m = Monitor {
                size: core::mem::size_of::<Monitor>() as u32,
                all: Rect::default(),
                work: Rect::default(),
                flags: 0,
            };
            if (self.api.GetMonitorInfoW)((self.api.MonitorFromWindow)(hwnd, nearest), &mut m) == 0
                || m.all.r <= m.all.l
                || m.all.b <= m.all.t
            {
                return Rect {
                    l: 0,
                    t: 0,
                    r: 1280,
                    b: 720,
                };
            }
            m.all
        }

        /// The right size for the game's screen, in its middle or where the player dragged it.
        unsafe fn place(&mut self) -> Fallible<()> {
            let m = self.screen_of(GAME.load(Ordering::Acquire) as P, 1);
            let s = fit((m.r - m.l) as f32, (m.b - m.t) as f32);
            let (w, h) = ((AREA_W * s) as i32, (AREA_H * s) as i32);
            if m == self.monitor && (w, h) == (self.back.w, self.back.h) {
                self.keep_on(m);
                return Ok(());
            }
            self.monitor = m;
            (self.api.SetWindowPos)(self.hwnd, -1, (m.l + m.r - w) / 2, (m.t + m.b - h) / 2, w, h, 0x10);
            self.new_back(w, h)
        }

        /// Moves the window back if a part of it is off the screen.
        unsafe fn keep_on(&self, m: Rect) {
            let r = self.rect();
            let x = r.l.min(m.r - (r.r - r.l)).max(m.l);
            let y = r.t.min(m.b - (r.b - r.t)).max(m.t);
            if (x, y) != (r.l, r.t) {
                (self.api.SetWindowPos)(self.hwnd, -1, x, y, 0, 0, 0x11);
            }
        }

        /// Makes an empty picture of that size. If it can't, the one there is stays.
        unsafe fn new_back(&mut self, w: i32, h: i32) -> Fallible<()> {
            let a = &self.api;
            let mut new = Back {
                dc: (a.CreateCompatibleDC)(null_mut()),
                bmp: null_mut(),
                g: null_mut(),
                bits: null_mut(),
                w,
                h,
            };
            let info = Bitmap::new(w, h);
            new.bmp = (a.CreateDIBSection)(new.dc, &info, 0, &mut new.bits, null_mut(), 0);
            if new.bmp.is_null() {
                new.free(a);
                return Err("no memory for the picture".into());
            }
            (a.SelectObject)(new.dc, new.bmp);
            if (a.GdipCreateFromHDC)(new.dc, &mut new.g) != 0 {
                new.free(a);
                return Err("GDI+ can't draw".into());
            }
            (a.GdipSetSmoothingMode)(new.g, 4);
            (a.GdipSetPixelOffsetMode)(new.g, 4);
            (a.GdipSetTextRenderingHint)(new.g, 4);
            core::mem::replace(&mut self.back, new).free(a);
            Ok(())
        }

        /// Whether a key is down right now.
        unsafe fn down(&self, vk: i32) -> bool {
            (self.api.GetAsyncKeyState)(vk) < 0
        }

        /// Ctrl, Shift and Alt at the time of the message being handled, however late that is.
        unsafe fn mods(&self) -> Combo {
            held_mods(|vk| (self.api.GetKeyState)(vk) < 0)
        }

        /// `by`: the keys or button that asked for it.
        unsafe fn does(&mut self, d: Does, by: &[u8]) {
            match d {
                Does::Nothing => {}
                // Many changes in a row, like a slider being dragged, are one save.
                Does::Save => self.save_at = Some(self.now() + 200 * MS),
                Does::Close if self.closing.is_none() => {
                    self.closing = Some((self.now(), by.to_vec()));
                    self.spent.clear();
                }
                Does::Close => {}
            }
        }

        /// Gives the changes to the game's thread, which saves them.
        unsafe fn save(&mut self, now: u64) {
            SHARED.with(|s| {
                if let Some(m) = s {
                    m.take(&self.ui.model);
                }
            });
            set_strokes(self.ui.model.strokes.on);
            show_strokes();
            if queue(SAVE) {
                self.save_at = None;
                self.save_late = false;
            } else {
                // The game is busy: again soon.
                self.save_at = Some(now + 300 * MS);
                if !core::mem::replace(&mut self.save_late, true) {
                    log("the game is busy; saving in a moment");
                }
            }
        }

        unsafe fn tick(&mut self) {
            let now = self.now();
            let dt = now.saturating_sub(self.last).min(100 * MS);
            self.last = now;
            if self.save_at.is_some_and(|at| now >= at) && !self.ui.board.is_sliding() {
                self.save(now);
            }
            if !VISIBLE.load(Ordering::Acquire) {
                if self.save_at.is_none() {
                    (self.api.KillTimer)(self.hwnd, 1);
                }
                return;
            }
            if !self.opener_up {
                let held = self.ui.model.openers().iter().any(|c| self.down(i32::from(c.key.vk())));
                self.opener_up = !held || now > self.opened + 1000 * MS;
            }
            self.watch_hotkey(now);
            if self.stay_in_front(now, dt) && self.ui.board.mode == Mode::MenuKey {
                self.ui.board.mods = held_mods(|vk| self.down(vk));
            }
            let game = GAME.load(Ordering::Acquire) as P;
            if !game.is_null() && (self.api.IsWindow)(game) == 0 {
                // The game is gone: don't stay behind on top of everything.
                self.does(Does::Close, &[]);
            }
            if let Some((since, keys)) = &self.closing {
                if now > since + 2000 * MS || !keys.iter().any(|&vk| self.down(i32::from(vk))) {
                    self.hide(now);
                    return;
                }
            }
            if let Some(failed) = SHARED.with(|s| s.as_ref().map(|m| m.save_failed)) {
                self.ui.model.save_failed = failed;
            }
            self.frame(dt as f32 / MS as f32, false);
        }

        /// Windows can give a press to the game's window while this one is in front. So the hotkey is also looked at
        /// directly, and a press this window isn't told about counts all the same.
        unsafe fn watch_hotkey(&mut self, now: u64) {
            let key = self
                .ui
                .model
                .openers()
                .iter()
                .map(|c| c.key.vk())
                .find(|&vk| self.down(i32::from(vk)));
            let was = core::mem::replace(&mut self.seen_down, key.is_some());
            if let (false, Some(vk)) = (was, key) {
                self.maybe_unheard(vk, held_mods(|vk| self.down(vk)), now);
            }
            if let Some((vk, mods, since)) = self.unheard {
                // A message about it would come before the timer's.
                if now > since + UNHEARD {
                    self.unheard = None;
                    let front = (self.api.GetForegroundWindow)();
                    if front == self.hwnd || front as isize == GAME.load(Ordering::Acquire) {
                        log("the hotkey didn't reach the menu; taken from the keyboard");
                        self.pressed(vk, bind_of(vk), mods);
                    }
                }
            }
        }

        fn maybe_unheard(&mut self, vk: u8, mods: Combo, now: u64) {
            let told = self
                .heard
                .is_some_and(|(k, m, at)| k == vk && now < at + HEARD && self.ui.model.opens(vk, m));
            if !told && self.closing.is_none() && self.unheard.is_none() && self.ui.model.opens(vk, mods) {
                self.unheard = Some((vk, mods, now));
            }
        }

        /// Above every other window, with the keyboard and mouse, unless the player went to another
        /// program (Alt+Tab). Returns whether the menu has them.
        unsafe fn stay_in_front(&mut self, now: u64, dt: u64) -> bool {
            if now >= self.top_at {
                self.top_at = now + 225 * MS;
                (self.api.SetWindowPos)(self.hwnd, -1, 0, 0, 0, 0, 0x0413);
            }
            let front = (self.api.GetForegroundWindow)();
            if front == self.hwnd {
                if self.away.take().is_some() || self.front_since == 0 {
                    self.front_since = now;
                }
                if now > self.front_since + 3000 * MS {
                    self.taken = 0;
                }
                self.hold_mouse(now, dt);
                return true;
            }
            self.free_mouse();
            self.moving = false;
            self.ui.away();
            if self.closing.is_some() {
                return false;
            }
            let since = *self.away.get_or_insert(now);
            if front.is_null() || front as isize == GAME.load(Ordering::Acquire) {
                // Not for ever, should the game insist.
                if now > since + 200 * MS && self.taken < 20 {
                    self.taken += 1;
                    self.away = Some(now);
                    self.come_to_front();
                }
            } else {
                self.away = Some(now);
                self.taken = 0;
            }
            false
        }

        /// Brings the pointer into the window smoothly, then keeps it there.
        unsafe fn hold_mouse(&mut self, now: u64, dt: u64) {
            if self.moving {
                self.free_mouse();
                return;
            }
            let r = self.rect();
            let mut p = [0; 2];
            if (self.api.GetCursorPos)(&mut p) == 0 {
                return;
            }
            let inside = p[0] >= r.l && p[0] < r.r && p[1] >= r.t && p[1] < r.b;
            if !inside && self.glide.is_none() {
                self.glide = Some(now);
            }
            if let Some(since) = self.glide {
                // The game may still hold on to it.
                (self.api.ClipCursor)(null());
                self.held = None;
                let to = [(r.l + r.r) / 2, (r.t + r.b) / 2];
                let d = [to[0] - p[0], to[1] - p[1]];
                if now > since + 350 * MS || d.iter().all(|d| d.abs() <= 3) {
                    self.glide = None;
                    (self.api.SetCursorPos)(to[0], to[1]);
                } else {
                    let part = dt as f32 / (dt + 32 * MS) as f32;
                    let step = d.map(|d| (d as f32 * part) as i32 + d.signum());
                    (self.api.SetCursorPos)(p[0] + step[0], p[1] + step[1]);
                }
                return;
            }
            let mut clip = Rect::default();
            (self.api.GetClipCursor)(&mut clip);
            if self.held != Some((r, clip)) {
                (self.api.ClipCursor)(&r);
                (self.api.GetClipCursor)(&mut clip);
                self.held = Some((r, clip));
            }
        }

        unsafe fn free_mouse(&mut self) {
            if self.held.take().is_some() {
                (self.api.ClipCursor)(null());
            }
        }

        unsafe fn hide(&mut self, now: u64) {
            #[cfg(test)]
            self.check_picture();
            let still = self
                .closing
                .take()
                .is_some_and(|(_, keys)| keys.iter().any(|&vk| self.down(i32::from(vk))));
            CLOSED_DOWN.store(still, Ordering::Release);
            self.ui.board.let_go();
            if self.save_at.is_some() {
                self.save(now);
            }
            if self.save_at.is_none() {
                (self.api.KillTimer)(self.hwnd, 1);
            }
            self.free_mouse();
            crate::kbm::spend(&self.spent);
            // The game first: hiding the front window lets Windows pick any other one.
            let game = GAME.load(Ordering::Acquire) as P;
            if (self.api.IsWindow)(game) != 0 && (self.api.GetForegroundWindow)() == self.hwnd {
                if (self.api.IsIconic)(game) != 0 {
                    (self.api.ShowWindowAsync)(game, 9);
                }
                (self.api.SetForegroundWindow)(game);
            }
            CLOSED_AT.store(ticks(), Ordering::Release);
            VISIBLE.store(false, Ordering::Release);
            (self.api.ShowWindow)(self.hwnd, 0);
            log("closed");
        }

        fn scale(&self) -> f32 {
            self.back.w as f32 / AREA_W
        }

        /// A place in the window, in the layout.
        fn layout(&self, x: i32, y: i32) -> (f32, f32) {
            (x as f32 / self.scale() + AREA_X, y as f32 / self.scale() + AREA_Y)
        }

        unsafe fn point(&mut self, l: isize) -> Does {
            let (x, y) = self.layout(i32::from(l as u16 as i16), i32::from((l >> 16) as u16 as i16));
            self.ui.point(x, y)
        }

        /// Whether a click there does something.
        fn button_at(&mut self, x: f32, y: f32) -> bool {
            let k = self.ui.model.keys();
            self.ui.board.at(&k, x, y).is_some()
        }

        /// Moves everything on by `dt` milliseconds and draws what changed.
        unsafe fn frame(&mut self, dt: f32, mut all: bool) {
            let theme = self.ui.model.theme.min(THEMES.len() - 1);
            let c = &THEMES[theme].colours;
            if core::mem::replace(&mut self.theme, theme) != theme {
                all = true;
                // The edge Windows 11 draws, as 0x00BBGGRR.
                dwm(self.hwnd, 34, (c[9] >> 16 & 255 | c[9] & 0xFF00 | (c[9] & 255) << 16) as i32);
            }
            let part = dt / (dt + 30.0);
            let boxes = self.ui.board.boxes(&self.ui.model.keys());
            let old = core::mem::take(&mut self.drawn);
            let mut dirty: Vec<Rect> = Vec::new();
            for (i, b) in boxes.into_iter().enumerate() {
                let to = Look::of(&b, c);
                let was = old
                    .get(i)
                    .filter(|o| o.0.id() == b.id())
                    .or_else(|| old.iter().find(|o| o.0.id() == b.id()));
                let mut look = was.map_or(to, |o| o.1);
                look.step(&to, part);
                let new = (b, look);
                if was != Some(&new) {
                    dirty.push(self.area(&new.0));
                    dirty.extend(was.map(|o| self.area(&o.0)).filter(|a| dirty.last() != Some(a)));
                }
                self.drawn.push(new);
            }
            dirty.extend(
                old.iter()
                    .filter(|o| !self.drawn.iter().any(|n| n.0.id() == o.0.id()))
                    .map(|o| self.area(&o.0)),
            );
            if all || dirty.len() > 24 {
                dirty.clear();
                dirty.push(Rect {
                    l: 0,
                    t: 0,
                    r: self.back.w,
                    b: self.back.h,
                });
            }
            if dirty.is_empty() {
                return;
            }
            for r in &dirty {
                self.part(*r);
            }
            (self.api.GdipFlush)(self.back.g, 1);
            let dc = (self.api.GetDC)(self.hwnd);
            for r in &dirty {
                (self.api.BitBlt)(dc, r.l, r.t, r.r - r.l, r.b - r.t, self.back.dc, r.l, r.t, 0x00CC_0020);
            }
            (self.api.ReleaseDC)(self.hwnd, dc);
        }

        /// The pixels a box can touch, with its outline or knob.
        fn area(&self, b: &Box) -> Rect {
            let s = self.scale();
            let at = |v: f32, max: i32| ((v * s) as i32).clamp(0, max);
            Rect {
                l: at(b.x - AREA_X - 10.0, self.back.w),
                t: at(b.y - AREA_Y - 10.0, self.back.h),
                r: at(b.x + b.w - AREA_X + 12.0, self.back.w),
                b: at(b.y + b.h - AREA_Y + 12.0, self.back.h),
            }
        }

        /// Draws one part of the picture again.
        unsafe fn part(&mut self, r: Rect) {
            if r.r <= r.l || r.b <= r.t {
                return;
            }
            let (g, s, a) = (self.back.g, self.scale(), self.api);
            let c = &THEMES[self.theme].colours;
            (a.GdipResetWorldTransform)(g);
            (a.GdipSetClipRectI)(g, r.l, r.t, r.r - r.l, r.b - r.t, 0);
            (a.GdipGraphicsClear)(g, 0xFF00_0000 | c[0]);
            if self.edge {
                let (w, h) = (self.back.w as f32, self.back.h as f32);
                (a.GdipSetSolidFillColor)(self.draw.brush, 0xFF00_0000 | c[9]);
                for [x, y, w, h] in [
                    [0.0, 0.0, w, 1.0],
                    [0.0, h - 1.0, w, 1.0],
                    [0.0, 0.0, 1.0, h],
                    [w - 1.0, 0.0, 1.0, h],
                ] {
                    (a.GdipFillRectangle)(g, self.draw.brush, x, y, w, h);
                }
            }
            (a.GdipTranslateWorldTransform)(g, -AREA_X * s, -AREA_Y * s, 0);
            (a.GdipScaleWorldTransform)(g, s, s, 0);
            for (b, look) in &self.drawn {
                let at = self.area(b);
                if b.kind != "panel" && at.l < r.r && at.r > r.l && at.t < r.b && at.b > r.t {
                    self.draw.one(&a, g, b, look, self.theme);
                }
            }
        }

        /// The picture drawn piece by piece must be the same as one drawn at once.
        #[cfg(test)]
        unsafe fn check_picture(&mut self) {
            // One that can't be made must leave this one as it is.
            let huge = self.new_back(i32::MAX / 2, i32::MAX / 2);
            log(&format!("a picture too big: {huge:?}"));
            let n = (self.back.w * self.back.h) as usize;
            (self.api.GdipFlush)(self.back.g, 1);
            let pixels = |b: *mut u8| {
                core::slice::from_raw_parts(b.cast::<u32>(), n)
                    .iter()
                    .map(|p| p & 0xFF_FFFF)
                    .collect::<Vec<u32>>()
            };
            let was = pixels(self.back.bits);
            self.part(Rect {
                l: 0,
                t: 0,
                r: self.back.w,
                b: self.back.h,
            });
            (self.api.GdipFlush)(self.back.g, 1);
            let now = pixels(self.back.bits);
            let far = was.iter().zip(&now).filter(|(a, b)| a != b).count();
            log(&format!("picture check: {far} of {n} pixels differ"));
        }

        unsafe fn paint(&mut self) {
            let mut p: Paint = core::mem::zeroed();
            let dc = (self.api.BeginPaint)(self.hwnd, &mut p);
            (self.api.BitBlt)(dc, 0, 0, self.back.w, self.back.h, self.back.dc, 0, 0, 0x00CC_0020);
            (self.api.EndPaint)(self.hwnd, &p);
        }

        /// Handles a message; `None` leaves it to Windows.
        unsafe fn message(&mut self, msg: u32, w: usize, l: isize) -> Option<isize> {
            let busy = self.closing.is_some() || !VISIBLE.load(Ordering::Acquire);
            // The key that opened or closes it came up. `down` can say otherwise for a while, and the menu would wait for it.
            let up = match msg {
                WM_KEYUP | WM_SYSKEYUP => Some(w as u8),
                WM_LBUTTONUP => Some(VK_LBUTTON),
                _ => None,
            };
            if let Some(up) = up {
                if let Some((_, keys)) = &mut self.closing {
                    keys.retain(|&vk| vk != up);
                }
                self.opener_up |= self.ui.model.openers().iter().any(|c| c.key.vk() == up);
            }
            match msg {
                WM_OPEN => {
                    if w != 0 {
                        // The game noticed the hotkey while the menu was there.
                        let openers = self.ui.model.openers();
                        if let (true, false, Some(c)) = (VISIBLE.load(Ordering::Acquire), self.unheard.is_some(), openers.first()) {
                            let mods = Combo {
                                ctrl: c.ctrl,
                                shift: c.shift,
                                alt: c.alt,
                                key: Bind::None,
                            };
                            let now = self.now();
                            self.maybe_unheard(c.key.vk(), mods, now);
                        }
                    } else if just_closed() {
                        // Asked for before that.
                    } else if !VISIBLE.load(Ordering::Acquire) {
                        if let Err(e) = self.show() {
                            log(&format!("can't open: {e}; showing the menu in the game"));
                            queue(INGAME);
                            return Some(0);
                        }
                        self.come_to_front();
                        log("open");
                    } else if self.closing.is_none() && (self.api.GetForegroundWindow)() != self.hwnd {
                        self.come_to_front();
                    }
                }
                WM_PAINT => self.paint(),
                WM_ERASEBKGND => return Some(1), // no flicker: the picture covers everything
                WM_TIMER => self.tick(),
                // From the taskbar, or another way to press Alt+F4.
                WM_CLOSE => self.does(Does::Close, &[VK_F4, VK_MENU, VK_LBUTTON]),
                // The screen's size or scale changed.
                WM_DISPLAYCHANGE if !busy => {
                    self.monitor = Rect::default();
                    if self.place().is_ok() {
                        self.frame(0.0, true);
                    }
                }
                // Empty places in the header move the window.
                WM_NCHITTEST => {
                    let r = self.rect();
                    let (x, y) = self.layout(i32::from(l as u16 as i16) - r.l, i32::from((l >> 16) as u16 as i16) - r.t);
                    return Some(if y < HEADER && !busy && !self.ui.board.is_sliding() && !self.button_at(x, y) {
                        2
                    } else {
                        1
                    });
                }
                WM_ENTERSIZEMOVE => {
                    self.moving = true;
                    self.free_mouse();
                }
                WM_EXITSIZEMOVE => {
                    self.moving = false;
                    self.keep_on(self.screen_of(self.hwnd, 2));
                }
                // A double or right click on the header does nothing.
                WM_NCLBUTTONDBLCLK | WM_NCRBUTTONDOWN | WM_NCRBUTTONUP => {}
                WM_SETCURSOR if l as u16 == 1 => {
                    let hand = self.ui.board.is_sliding() || self.button_at(self.ui.board.x, self.ui.board.y);
                    (self.api.SetCursor)(self.cursors[usize::from(hand)]);
                    return Some(1);
                }
                WM_MOUSEMOVE if !busy => {
                    if w & 1 == 0 {
                        self.ui.board.let_go();
                    }
                    let d = self.point(l);
                    self.does(d, &[]);
                    // Follow a fast mouse instead of waiting for the timer.
                    if self.now() > self.last + 6 * MS {
                        self.tick();
                    }
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if !busy => {
                    (self.api.SetCapture)(self.hwnd);
                    self.point(l);
                    let d = self.ui.click();
                    self.does(d, &[VK_LBUTTON, VK_RBUTTON]);
                }
                WM_LBUTTONUP => {
                    self.ui.board.let_go();
                    (self.api.ReleaseCapture)();
                }
                // Something else took the mouse.
                WM_CAPTURECHANGED => self.ui.board.let_go(),
                WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_MBUTTONDOWN | WM_MBUTTONDBLCLK | WM_XBUTTONDOWN | WM_XBUTTONDBLCLK if !busy => {
                    let b = match msg {
                        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => Bind::Rmb,
                        WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => Bind::Mmb,
                        _ if (w >> 16) & 1 != 0 => Bind::XButton1,
                        _ => Bind::XButton2,
                    };
                    let d = self.ui.press(b, self.mods());
                    self.does(d, &[]);
                }
                WM_MOUSEWHEEL if !busy => {
                    self.wheel += i32::from((w >> 16) as u16 as i16);
                    while self.wheel.abs() >= 120 {
                        let up = self.wheel > 0;
                        self.wheel -= if up { 120 } else { -120 };
                        let d = self.ui.press(if up { Bind::WheelUp } else { Bind::WheelDown }, self.mods());
                        self.does(d, &[]);
                    }
                }
                // Alt+F4.
                WM_SYSKEYDOWN if w == usize::from(VK_F4) && self.mods().alt => self.does(Does::Close, &[VK_F4, VK_MENU]),
                // A key, also with Alt held.
                WM_KEYDOWN | WM_SYSKEYDOWN if !busy => self.key(w as u8, l),
                WM_KEYUP | WM_SYSKEYUP if !busy => {
                    if let Some(b) = key_of(w as u8, l) {
                        let d = self.ui.release(b);
                        self.does(d, &[]);
                    }
                }
                WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP | WM_CHAR | WM_SYSCHAR => {}
                // Not smaller, bigger or resized; and Alt or F10 alone would open a system menu.
                WM_SYSCOMMAND if matches!(w & 0xFFF0, SC_SIZE | SC_MINIMIZE | SC_MAXIMIZE | SC_KEYMENU) => {}
                _ => return None,
            }
            Some(0)
        }

        unsafe fn key(&mut self, vk: u8, l: isize) {
            let again = l & (1 << 30) != 0;
            let b = key_of(vk, l);
            let mods = self.mods();
            let opener = !self.ui.listening() && self.ui.model.opens(vk, mods);
            let arrow = matches!(b, Some(Bind::Up | Bind::Down | Bind::Left | Bind::Right)) && !self.ui.listening();
            // Not the press that opened the window, still going on.
            if (again && !arrow) || (opener && !self.opener_up) {
                return;
            }
            let now = self.now();
            self.heard = Some((vk, mods, now));
            if self.unheard.is_some_and(|(k, ..)| k == vk) && self.ui.model.opens(vk, mods) {
                self.unheard = None;
            }
            self.pressed(vk, b, mods);
        }

        unsafe fn pressed(&mut self, vk: u8, b: Option<Bind>, mods: Combo) {
            let opener = !self.ui.listening() && self.ui.model.opens(vk, mods);
            let d = match b {
                Some(b) => self.ui.press(b, mods),
                // A hotkey from the settings file that isn't on the drawn keyboard.
                None if opener => Does::Close,
                None => Does::Nothing,
            };
            let new = self.closing.is_none();
            self.does(d, &[vk]);
            if new && self.closing.is_some() {
                self.spent = self.ui.model.mods_of(vk, mods);
            }
        }
    }

    /// The key of a key message.
    fn key_of(vk: u8, l: isize) -> Option<Bind> {
        let right = l & (1 << 24) != 0;
        bind_of(vk).map(|b| if b == Bind::LAlt && right { Bind::RAlt } else { b })
    }

    /// Ctrl, Shift and Alt as `down` finds them.
    fn held_mods(down: impl Fn(i32) -> bool) -> Combo {
        let down = |vk: u8| down(i32::from(vk));
        Combo {
            ctrl: down(VK_CONTROL),
            shift: down(VK_SHIFT),
            alt: down(VK_MENU),
            key: Bind::None,
        }
    }

    unsafe extern "system" fn window_proc(hwnd: P, msg: u32, w: usize, l: isize) -> isize {
        // A screen with another scale: Windows would pick a size, but `place` has the right one.
        if msg == WM_DPICHANGED {
            return 0;
        }
        let window = WINDOW.load(Ordering::Acquire);
        if !window.is_null() && !INSIDE.swap(true, Ordering::Acquire) {
            // SAFETY: only this thread, and `INSIDE` keeps messages sent meanwhile out.
            let done = (*window).message(msg, w, l);
            INSIDE.store(false, Ordering::Release);
            if let Some(r) = done {
                return r;
            }
        }
        static DEFAULT: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
        let mut f = DEFAULT.load(Ordering::Relaxed);
        if f == 0 {
            f = find("user32.dll", "DefWindowProcW").unwrap_or(0);
            DEFAULT.store(f, Ordering::Relaxed);
        }
        if f == 0 {
            return 0;
        }
        let default: unsafe extern "system" fn(P, u32, usize, isize) -> isize = core::mem::transmute(f);
        default(hwnd, msg, w, l)
    }

    #[derive(Clone, Copy)]
    enum Align {
        Left,
        Centre,
        Right,
    }

    /// GDI+ things that are made once.
    struct Draw {
        brush: P,
        path: P,
        format: P,
        /// Medium and bold, each with its GDI+ style.
        families: [(P, i32); 2],
        fonts: BTreeMap<(bool, u32), P>,
        widths: BTreeMap<(bool, String), f32>,
    }

    impl Draw {
        unsafe fn new(api: &Api) -> Fallible<Self> {
            static MEDIUM: &[u8] = include_bytes!("fonts/BarlowSemiCondensed-Medium.ttf");
            static BOLD: &[u8] = include_bytes!("fonts/BarlowSemiCondensed-Bold.ttf");
            let mut token = 0;
            let start = Startup {
                version: 1,
                callback: null_mut(),
                no_thread: 0,
                no_codecs: 0,
            };
            if (api.GdiplusStartup)(&mut token, &start, null_mut()) != 0 {
                return Err("GDI+ didn't start".into());
            }
            let (mut brush, mut path, mut format) = (null_mut(), null_mut(), null_mut());
            (api.GdipCreateSolidFill)(0xFFFF_FFFF, &mut brush);
            (api.GdipCreatePath)(0, &mut path);
            (api.GdipStringFormatGetGenericTypographic)(&mut format);
            if brush.is_null() || path.is_null() {
                return Err("GDI+ has no brush".into());
            }
            let family = |file: &'static [u8], style: i32| {
                let (mut all, mut family, mut n) = (null_mut(), null_mut(), 0);
                (api.GdipNewPrivateFontCollection)(&mut all);
                if (api.GdipPrivateAddMemoryFont)(all, file.as_ptr(), file.len() as i32) == 0 {
                    (api.GdipGetFontCollectionFamilyList)(all, 1, &mut family, &mut n);
                }
                if n == 0 || family.is_null() {
                    log("own font not loaded");
                    (api.GdipGetGenericFontFamilySansSerif)(&mut family);
                }
                (family, style)
            };
            let families = [family(MEDIUM, 0), family(BOLD, 1)];
            Ok(Self {
                brush,
                path,
                format,
                families,
                fonts: BTreeMap::new(),
                widths: BTreeMap::new(),
            })
        }

        unsafe fn font(&mut self, api: &Api, bold: bool, size: u32) -> P {
            let (family, style) = self.families[usize::from(bold)];
            *self.fonts.entry((bold, size)).or_insert_with(|| {
                let mut f = null_mut();
                // In pixels.
                if (api.GdipCreateFont)(family, size as f32, style, 2, &mut f) != 0
                    && (api.GdipCreateFont)(family, size as f32, 0, 2, &mut f) != 0
                {
                    // Better plain letters than none.
                    let mut plain = null_mut();
                    (api.GdipGetGenericFontFamilySansSerif)(&mut plain);
                    (api.GdipCreateFont)(plain, size as f32, style, 2, &mut f);
                }
                f
            })
        }

        /// Width of a line at size 1.
        unsafe fn width(&mut self, api: &Api, g: P, s: &str, bold: bool) -> f32 {
            if let Some(&w) = self.widths.get(&(bold, s.to_string())) {
                return w;
            }
            let font = self.font(api, bold, 100);
            let (text, room, mut out) = (
                wide(s),
                RectF {
                    x: 0.0,
                    y: 0.0,
                    w: 9000.0,
                    h: 900.0,
                },
                RectF::default(),
            );
            (api.GdipMeasureString)(g, text.as_ptr(), -1, font, &room, self.format, &mut out, null_mut(), null_mut());
            if self.widths.len() > 2000 {
                self.widths.clear();
            }
            self.widths.insert((bold, s.to_string()), out.w / 100.0);
            out.w / 100.0
        }

        #[allow(clippy::too_many_arguments)]
        unsafe fn line(&mut self, api: &Api, g: P, s: &str, bold: bool, mut size: u32, align: Align, x: f32, y: f32, w: f32, ink: u32) {
            if s.is_empty() {
                return;
            }
            let one = self.width(api, g, s, bold);
            // Long words shrink to fit.
            while one * size as f32 + 5.0 > w && size > 11 {
                size -= 1;
            }
            let free = w - one * size as f32;
            let at = match align {
                Align::Left => 2.0,
                Align::Centre => free / 2.0,
                Align::Right => free - 2.0,
            };
            self.text(
                api,
                g,
                s,
                bold,
                size,
                RectF {
                    x: x + at,
                    y: y + 2.0,
                    w: 9000.0,
                    h: 900.0,
                },
                ink,
            );
        }

        #[allow(clippy::too_many_arguments)]
        unsafe fn text(&mut self, api: &Api, g: P, s: &str, bold: bool, size: u32, r: RectF, ink: u32) {
            let font = self.font(api, bold, size);
            (api.GdipSetSolidFillColor)(self.brush, ink);
            (api.GdipDrawString)(g, wide(s).as_ptr(), -1, font, &r, self.format, self.brush);
        }

        /// A filled box with round corners `d` wide.
        #[allow(clippy::too_many_arguments)]
        unsafe fn round(&self, api: &Api, g: P, x: f32, y: f32, w: f32, h: f32, d: f32, c: u32) {
            let d = d.min(w).min(h).max(0.1);
            (api.GdipResetPath)(self.path);
            (api.GdipAddPathArc)(self.path, x, y, d, d, 180.0, 90.0);
            (api.GdipAddPathArc)(self.path, x + w - d, y, d, d, 270.0, 90.0);
            (api.GdipAddPathArc)(self.path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            (api.GdipAddPathArc)(self.path, x, y + h - d, d, d, 90.0, 90.0);
            (api.GdipClosePathFigure)(self.path);
            (api.GdipSetSolidFillColor)(self.brush, c);
            (api.GdipFillPath)(g, self.brush, self.path);
        }

        unsafe fn one(&mut self, api: &Api, g: P, b: &Box, look: &Look, theme: usize) {
            let c = &THEMES[theme].colours;
            let (x, y, w, h) = (b.x, b.y, b.w, b.h);
            let ink = argb(look.ink, 1.0);
            let full = |c: u32| 0xFF00_0000 | c;
            match b.kind {
                "key" | "button" | "choice" => {
                    if look.clash > 0.02 {
                        let o = 3.0 + 3.0 * look.focus;
                        self.round(
                            api,
                            g,
                            x - o,
                            y - o,
                            w + 2.0 * o,
                            h + 2.0 * o,
                            14.0 + 2.0 * o,
                            argb(split(c[11]), look.clash),
                        );
                    }
                    if look.focus > 0.02 {
                        self.round(api, g, x - 3.0, y - 3.0, w + 6.0, h + 6.0, 20.0, argb(split(c[4]), look.focus));
                    }
                    // A darker edge under the face makes it a keycap.
                    self.round(api, g, x, y, w, h, 14.0, argb(look.fill.map(|v| v * 0.72), 1.0));
                    self.round(api, g, x, y, w, h - 4.0, 14.0, argb(look.fill, 1.0));
                    match b.kind {
                        "key" => {
                            if let Some(way) = ["\u{2191}", "\u{2192}", "\u{2193}", "\u{2190}"].iter().position(|a| *a == b.label) {
                                self.arrow(api, g, x + 15.0, y + 16.0, way, ink);
                            } else {
                                self.line(api, g, &b.label, true, 18, Align::Left, x + 5.0, y + 3.0, w - 8.0, ink);
                            }
                            self.line(api, g, b.sub(), false, 14, Align::Left, x + 5.0, y + h - 25.0, w - 8.0, ink);
                            if look.theirs > 0.02 {
                                // A dot on its corner, with an edge around it.
                                for (r, colour) in [(8.0, c[0]), (5.5, c[6])] {
                                    let r = r * look.theirs;
                                    self.round(api, g, x + w - 4.0 - r, y + 4.0 - r, 2.0 * r, 2.0 * r, 2.0 * r, full(colour));
                                }
                            }
                        }
                        "button" => self.line(api, g, &b.label, true, 21, Align::Centre, x + 4.0, y + h / 2.0 - 16.0, w - 8.0, ink),
                        _ => {
                            self.line(
                                api,
                                g,
                                b.sub(),
                                false,
                                17,
                                Align::Right,
                                x + w - 100.0,
                                y + h / 2.0 - 13.0,
                                90.0,
                                ink,
                            );
                            self.line(
                                api,
                                g,
                                &b.label,
                                true,
                                19,
                                Align::Left,
                                x + 12.0,
                                y + h / 2.0 - 15.0,
                                w - 112.0,
                                ink,
                            );
                        }
                    }
                }
                "row" | "mouse" => {
                    let d = if b.kind == "row" { 28.0 } else { 90.0 };
                    self.round(api, g, x, y, w, h, d, full(c[9]));
                    self.round(api, g, x + 1.0, y + 1.0, w - 2.0, h - 2.0, d - 2.0, full(c[1]));
                }
                "theme" => {
                    // A small keyboard in the theme's own colours: panel, key, used key, picked, text, edge.
                    let o: Vec<u32> = b.sub().split(',').filter_map(|p| u32::from_str_radix(p, 16).ok()).collect();
                    if o.len() < 6 {
                        return;
                    }
                    let out = (look.focus * 3.0).max(look.gauge * 5.0);
                    if out > 0.1 {
                        self.round(
                            api,
                            g,
                            x - out,
                            y - out,
                            w + 2.0 * out,
                            h + 2.0 * out,
                            24.0 + out,
                            full(if look.gauge > 0.5 { c[6] } else { c[4] }),
                        );
                    }
                    self.round(api, g, x, y, w, h, 24.0, full(o[5]));
                    self.round(api, g, x + 1.0, y + 1.0, w - 2.0, h - 2.0, 22.0, full(o[0]));
                    for i in 0..10 {
                        let c = if i == 6 {
                            o[3]
                        } else if i % 3 == 1 {
                            o[2]
                        } else {
                            o[1]
                        };
                        self.round(
                            api,
                            g,
                            x + 16.0 + (i % 5) as f32 * 42.0,
                            y + 18.0 + (i / 5) as f32 * 42.0,
                            36.0,
                            36.0,
                            10.0,
                            full(c),
                        );
                    }
                    self.line(
                        api,
                        g,
                        &b.label,
                        true,
                        19,
                        Align::Left,
                        x + 14.0,
                        y + h - 40.0,
                        w - 28.0,
                        full(o[4]),
                    );
                }
                "gauge" => {
                    // A bar with a knob, in the middle of a taller box that is easy to click.
                    let (r, mid) = (7.0, y + h / 2.0);
                    let at = r + (w - 2.0 * r) * look.gauge;
                    self.round(api, g, x, mid - r, w, 2.0 * r, 2.0 * r, full(c[10]));
                    self.round(api, g, x, mid - r, at + r, 2.0 * r, 2.0 * r, full(c[6]));
                    let k = 12.0 + 3.0 * look.focus;
                    (api.GdipSetSolidFillColor)(self.brush, full(c[6]));
                    (api.GdipFillEllipse)(g, self.brush, x + at - k, mid - k, 2.0 * k, 2.0 * k);
                }
                "logo" => self.logo(api, g, x, y, w / 372.0, full(c[4]), &LOGOS[theme]),
                "title" => self.line(api, g, &b.label, true, (h * 0.72) as u32, Align::Left, x, y, w, ink),
                "text" | "note" => self.text(
                    api,
                    g,
                    &b.label,
                    false,
                    21,
                    RectF {
                        x: x + 2.0,
                        y: y + 2.0,
                        w: w - 4.0,
                        h: h + 8.0,
                    },
                    ink,
                ),
                _ => {}
            }
        }

        /// Three colours from `from` to `to`.
        unsafe fn sunset(&self, api: &Api, from: [f32; 2], to: [f32; 2], colours: [u32; 3]) -> P {
            let mut brush = null_mut();
            (api.GdipCreateLineBrush)(&from, &to, colours[0], colours[2], 3, &mut brush);
            (api.GdipSetLinePresetBlend)(brush, colours.as_ptr(), [0.0, 0.5, 1.0].as_ptr(), 3);
            brush
        }

        /// The logo in the theme's colours: a key with VI on it and a light under it, and KEYS next to it.
        #[allow(clippy::too_many_arguments)]
        unsafe fn logo(&self, api: &Api, g: P, x: f32, y: f32, s: f32, ink: u32, look: &Logo) {
            let full = |c: u32| 0xFF00_0000 | c;
            let at = |[a, b]: [f32; 2]| [x + a * s, y + b * s];
            // The light: many faint layers make it soft.
            for i in 0..12 {
                let o = 12.0 - i as f32 * 1.5;
                self.round(
                    api,
                    g,
                    x + (14.0 - o) * s,
                    y + (99.0 - o) * s,
                    (102.0 + 2.0 * o) * s,
                    (14.0 + 2.0 * o) * s,
                    (14.0 + 2.0 * o) * s,
                    0x1200_0000 | look.glow,
                );
            }
            let path = |letters: &[&[[f32; 2]]]| {
                (api.GdipResetPath)(self.path);
                for l in letters {
                    let p: Vec<[f32; 2]> = l.iter().map(|&p| at(p)).collect();
                    (api.GdipAddPathLine2)(self.path, p.as_ptr(), p.len() as i32);
                    (api.GdipClosePathFigure)(self.path);
                }
            };
            let edge = self.sunset(api, at([3.0, 0.0]), at([127.0, 0.0]), look.edge.map(full));
            self.round(api, g, x + 4.0 * s, y + 8.0 * s, 122.0 * s, 100.0 * s, 36.0 * s, 0);
            (api.GdipFillPath)(g, edge, self.path);
            (api.GdipDeleteBrush)(edge);
            self.round(api, g, x + 4.0 * s, y + 8.0 * s, 122.0 * s, 93.0 * s, 36.0 * s, full(look.key));
            let [v, i, rest @ ..] = &LETTERS;
            let sky = self.sunset(api, at([0.0, 34.0]), at([0.0, 86.0]), look.letters.map(full));
            path(&[v, i]);
            (api.GdipFillPath)(g, sky, self.path);
            (api.GdipDeleteBrush)(sky);
            path(rest);
            (api.GdipSetSolidFillColor)(self.brush, ink);
            (api.GdipFillPath)(g, self.brush, self.path);
        }

        /// The font has no arrows: a triangle pointing up, right, down or left.
        unsafe fn arrow(&self, api: &Api, g: P, x: f32, y: f32, way: usize, c: u32) {
            let turn = |(a, b): (f32, f32)| match way {
                0 => (x + a, y + b),
                1 => (x - b, y + a),
                2 => (x - a, y - b),
                _ => (x + b, y - a),
            };
            let p = [(0.0, -8.0), (6.75, 4.3), (-6.75, 4.3)].map(turn);
            (api.GdipResetPath)(self.path);
            (api.GdipAddPathLine)(self.path, p[0].0, p[0].1, p[1].0, p[1].1);
            (api.GdipAddPathLine)(self.path, p[1].0, p[1].1, p[2].0, p[2].1);
            (api.GdipClosePathFigure)(self.path);
            (api.GdipSetSolidFillColor)(self.brush, c);
            (api.GdipFillPath)(g, self.brush, self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Act, MOUSE_TAB, SETTINGS_TAB};
    use crate::menu_ui::{gta_v, gta_v_mouse, Status, MENU_KEY, MENU_KEY_TEXT};

    pub fn model() -> Model {
        Model {
            binds: gta_v(),
            mouse: gta_v_mouse(),
            flight: crate::fly::Flight::default(),
            moves: crate::free_move::FreeMove::default(),
            status: Status::Working,
            theme: 0,
            strokes: crate::strokes::Strokes::OFF,
            menu_key: MENU_KEY,
            menu_text: MENU_KEY_TEXT.into(),
            picked_key: None,
            live_key: MENU_KEY,
            save_failed: false,
        }
    }

    const NONE: Combo = Combo::plain(Bind::None);

    /// With Insert as the menu's key.
    fn on_insert() -> Ui {
        let mut m = model();
        (m.menu_key, m.menu_text) = (Combo::plain(Bind::Insert), "Insert".into());
        Ui::new(m)
    }

    fn click_on(u: &mut Ui, a: Act) -> Does {
        let b = u.board.boxes(&u.model.keys()).into_iter().find(|b| b.is(a)).unwrap();
        u.point(b.x + b.w / 2.0, b.y + b.h / 2.0);
        u.click()
    }

    #[test]
    fn ctrl_k_out_of_the_box() {
        let mut u = Ui::new(model());
        let ctrl = Combo { ctrl: true, ..NONE };
        // K alone, or Ctrl alone, only shows what the key does.
        assert_eq!((u.press(Bind::K, NONE), u.press(Bind::Ctrl, ctrl)), (Does::Nothing, Does::Nothing));
        assert_eq!(u.press(Bind::Insert, NONE), Does::Nothing);
        assert_eq!(u.press(Bind::K, ctrl), Does::Close);
        assert_eq!(u.press(Bind::K, Combo { shift: true, ..ctrl }), Does::Close, "while sprinting");
        // Another key, and the button that brings it back.
        click_on(&mut u, Act::Tab(SETTINGS_TAB));
        click_on(&mut u, Act::MenuKey);
        assert_eq!((u.press(Bind::F7, NONE), u.model.menu_key), (Does::Save, Combo::plain(Bind::F7)));
        assert_eq!(click_on(&mut u, Act::MenuKeyReset), Does::Save);
        assert_eq!((u.model.menu_key, u.model.picked_key), (MENU_KEY, Some(MENU_KEY)));
        assert_eq!((u.press(Bind::F7, NONE), u.press(Bind::K, ctrl)), (Does::Nothing, Does::Close));
    }

    #[test]
    fn window_keys() {
        let mut u = on_insert();
        assert_eq!(u.press(Bind::R, NONE), Does::Nothing);
        assert_eq!(u.board.picked, Some(Bind::R));
        // Changing a key: Esc only cancels, the next press is the key, even the menu's own.
        let jump = ACTIONS.iter().position(|a| a.key == "bind_jump").unwrap();
        u.board.act(&mut u.model.keys(), Act::Change(jump));
        assert_eq!((u.press(Bind::Esc, NONE), u.board.mode), (Does::Nothing, Mode::Normal));
        u.board.act(&mut u.model.keys(), Act::Change(jump));
        assert_eq!(u.press(Bind::WheelUp, NONE), Does::Save);
        assert_eq!(u.model.binds.jump, Bind::WheelUp);
        // The menu's keys.
        click_on(&mut u, Act::Tab(SETTINGS_TAB));
        click_on(&mut u, Act::MenuKey);
        let ctrl = Combo { ctrl: true, ..NONE };
        assert_eq!(
            (u.press(Bind::Ctrl, ctrl), u.press(Bind::Rmb, ctrl)),
            (Does::Nothing, Does::Nothing)
        );
        assert_eq!(u.press(Bind::K, ctrl), Does::Save);
        assert_eq!(u.model.menu_key, Combo { key: Bind::K, ..ctrl });
        assert_eq!(
            (u.press(Bind::K, NONE), u.press(Bind::Insert, NONE)),
            (Does::Nothing, Does::Nothing)
        );
        assert_eq!(u.press(Bind::K, ctrl), Does::Close);
        assert_eq!(click_on(&mut u, Act::Close), Does::Close);
    }

    #[test]
    fn combinations_while_a_new_key_is_waited_for() {
        let ctrl = Combo { ctrl: true, ..NONE };
        let jump = ACTIONS.iter().position(|a| a.key == "bind_jump").unwrap();
        let waits = || {
            let mut u = Ui::new(model());
            u.board.act(&mut u.model.keys(), Act::Change(jump));
            u
        };
        // Ctrl + K closes the menu and changes nothing.
        let mut u = waits();
        assert_eq!((u.press(Bind::Ctrl, ctrl), u.press(Bind::K, ctrl)), (Does::Nothing, Does::Close));
        assert_eq!((u.release(Bind::K), u.release(Bind::Ctrl)), (Does::Nothing, Does::Nothing));
        assert!(u.model.binds == gta_v() && u.board.mode == Mode::Normal);
        // Ctrl alone is the new key once it is let go.
        let mut u = waits();
        assert_eq!((u.press(Bind::Ctrl, ctrl), u.model.binds.jump), (Does::Nothing, Bind::Space));
        assert_eq!((u.release(Bind::Ctrl), u.model.binds.jump), (Does::Save, Bind::Ctrl));
        // Right Alt on keyboards where it is AltGr: Windows sends Ctrl first.
        let mut u = waits();
        u.press(Bind::Ctrl, ctrl);
        u.press(Bind::RAlt, Combo { alt: true, ..ctrl });
        assert_eq!(u.release(Bind::Ctrl), Does::Nothing);
        assert_eq!((u.release(Bind::RAlt), u.model.binds.jump), (Does::Save, Bind::RAlt));
        // Alt + Tab: the Alt was not for the menu.
        let mut u = waits();
        u.press(Bind::LAlt, Combo { alt: true, ..NONE });
        u.away();
        assert_eq!((u.release(Bind::LAlt), u.model.binds.jump), (Does::Nothing, Bind::Space));
        // K alone, or another key while Ctrl is still down.
        for (b, mods) in [(Bind::K, NONE), (Bind::J, ctrl)] {
            let mut u = waits();
            assert_eq!((u.press(b, mods), u.model.binds.jump), (Does::Save, b));
        }
    }

    #[test]
    fn only_the_hotkey_and_close_close_it() {
        let mut u = on_insert();
        for tab in 0..=SETTINGS_TAB {
            click_on(&mut u, Act::Tab(tab));
            for &b in PRESSABLE {
                // Not on Close, where Enter is a click.
                u.board.focus = Act::Tab(tab);
                assert_eq!(u.press(b, NONE) == Does::Close, b == Bind::Insert, "{b:?} on tab {tab}");
            }
        }
        // Sprinting or sneaking doesn't get in the way; Alt is another combination.
        let (shift, both) = (
            Combo { shift: true, ..NONE },
            Combo {
                ctrl: true,
                shift: true,
                ..NONE
            },
        );
        assert_eq!(
            (u.press(Bind::Insert, shift), u.press(Bind::Insert, both)),
            (Does::Close, Does::Close)
        );
        assert_eq!(u.press(Bind::Insert, Combo { alt: true, ..NONE }), Does::Nothing);
        // Several choices in the settings file: each of them.
        (u.model.menu_text, u.model.menu_key) = ("F4, Ctrl+M".into(), NONE);
        assert_eq!((u.press(Bind::F4, NONE), u.press(Bind::M, NONE)), (Does::Close, Does::Nothing));
        assert_eq!((u.press(Bind::M, both), u.press(Bind::Insert, NONE)), (Does::Close, Does::Nothing));
    }

    #[test]
    fn hotkey_changed_and_back() {
        let mut u = on_insert();
        click_on(&mut u, Act::Tab(SETTINGS_TAB));
        for (b, picked) in [(Bind::F7, Bind::F7), (Bind::Insert, Bind::Insert)] {
            click_on(&mut u, Act::MenuKey);
            assert_eq!(u.press(b, NONE), Does::Save);
            assert_eq!(u.model.picked_key, Some(Combo::plain(picked)));
        }
        // The window's copy is older than what the game's thread noted: that part stays.
        let mut shared = Model {
            live_key: Combo::plain(Bind::F7),
            save_failed: true,
            ..model()
        };
        shared.take(&u.model);
        assert_eq!(
            (shared.picked_key, shared.live_key, shared.save_failed),
            (Some(Combo::plain(Bind::Insert)), Combo::plain(Bind::F7), true)
        );
    }

    #[test]
    fn sliders_are_smooth() {
        let mut u = Ui::new(model());
        click_on(&mut u, Act::Tab(MOUSE_TAB));
        let b = u.board.boxes(&u.model.keys()).into_iter().find(|b| b.is(Act::Slide(0))).unwrap();
        let y = b.y + 20.0;
        u.point(b.x + 1.0, y);
        assert_eq!((u.click(), u.model.mouse.sensitivity), (Does::Save, 0.25));
        let mut seen = std::vec![0.25];
        for x in 0..=b.w as i32 {
            u.point(b.x + x as f32, y);
            let v = u.model.mouse.sensitivity;
            assert!(v >= *seen.last().unwrap(), "never jumps back");
            if v != *seen.last().unwrap() {
                seen.push(v);
            }
        }
        assert_eq!((seen.len(), *seen.last().unwrap()), (76, 4.0), "every 0.05");
        u.board.let_go();
        // The wheel over it, and + and -, from there.
        assert_eq!(
            (
                u.press(Bind::WheelUp, NONE),
                u.press(Bind::WheelDown, NONE),
                u.model.mouse.sensitivity
            ),
            (Does::Nothing, Does::Save, 3.95)
        );
        click_on(&mut u, Act::Dial(0, true));
        assert_eq!(u.model.mouse.sensitivity, 4.0);
        // Anywhere else the wheel changes nothing.
        let before = u.model.mouse;
        u.board.focus = Act::Invert;
        assert_eq!((u.press(Bind::WheelUp, NONE), u.model.mouse), (Does::Nothing, before));
    }

    #[test]
    fn size() {
        for (w, h) in [
            (1280.0, 720.0),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (2560.0, 1080.0),
            (2560.0, 1440.0),
            (3440.0, 1440.0),
            (3840.0, 2160.0),
            (1080.0, 1920.0),
        ] {
            let s = fit(w, h);
            let share = (AREA_W * s / w).max(AREA_H * s / h);
            assert!((0.74..0.935).contains(&share) && s > 0.59, "{w}x{h}: {s} {share}");
        }
        assert_eq!((AREA_W * fit(1920.0, 1080.0)) as i32, 1440);
    }

    #[test]
    fn every_key_has_a_code() {
        for &b in PRESSABLE {
            if !matches!(b, Bind::RAlt) {
                assert!(b.vks().iter().any(|&vk| bind_of(vk) == Some(b)), "{b:?}");
            }
        }
    }

    /// The real window, for a look (needs a screen): `VIEW_SECONDS=10 ... live --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn live() {
        extern "system" {
            fn LoadLibraryA(name: *const u8) -> usize;
        }
        SHARED.with(|s| *s = Some(model()));
        // A stand-in game window in this process, if there is one.
        // SAFETY: the test's own library.
        unsafe { LoadLibraryA(c"game.dll".as_ptr().cast()) };
        std::thread::sleep(std::time::Duration::from_millis(1500));
        assert!(open());
        let sleep = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
        let secs: u64 = std::env::var("VIEW_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
        for _ in 0..secs * 10 {
            sleep(100);
            if win::VISIBLE.load(Ordering::Acquire) {
                continue;
            }
            println!("closed; opening again");
            sleep(300);
            assert!(open());
        }
        let m = SHARED.with(|s| s.clone()).unwrap();
        println!(
            "menu key {:?} picked {:?} theme {} jump {:?} sensitivity {}",
            m.menu_key, m.picked_key, m.theme, m.binds.jump, m.mouse.sensitivity
        );
    }
}
