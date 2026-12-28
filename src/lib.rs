//! Modified December 2026 from viper-mods/mod-controls 0.1.3: GTA V keys built in, and an
//! in-game menu (`menu_ui.rs`) that changes keys and mouse settings while playing.
//!
//! Native semantic Keyboard & Mouse input + dynamic K&M button prompt rewriting for GTA VI.
//!
//! Works inside any native `victory.exe` / `kelvaroq-engine.exe` runtime (not only
//! `default_emulator.dll`). If `default_emulator.dll` or an earlier keyboard mod has already patched
//! the input/prompt sites, this mod takes them over; `others.rs` is about living with other mods.
//!
//! Settings (`[mod]` in `mods/vi_keys.toml` or `viper.toml`):
//! * `enabled`: `"true"` (default) or `"false"` / `"0"` to disable the mod.
//! * `keyboard_screen`: `"true"` (default) or `"false"`: the menu is a plain list.
//! * `menu_window`: `false` draws the menu in the game instead of in its own window.
//! * `theme`: `"Black"` (default), `"Midnight"`, `"Vice"`, `"Ocean"`, `"Money"` or `"Light"`.
//! * `layout`: `"default"` (default), `"classic"`, or `"left-handed"`.
//! * `prompts`: `"true"` (default) or `"false"` / `"0"` to disable prompt token rewriting.
//! * `trace`: `"false"` (default) or `"true"` / `"1"` to log semantic action transitions.
//! * `test_input`: `"false"` (default). Test farms only: `"true"` lets a test driver in the
//!   process (debugctl's `kbm` command) hold keys as if typed, also while the window has no focus
//!   (`test_input.rs`). Never set it for play.
//! * `bind_<action>`: override any individual binding (e.g. `bind_jump = "Space"`, `bind_weapon_wheel = "Tab"`).
//! * `mouse_look`: `"true"` (default) or `"false"` / `"0"`: move the camera with the mouse (raw mouse
//!   movement drives the right stick, and the cursor is held inside the window while playing).
//! * `mouse_sensitivity`: look speed multiplier, default `1.0`.
//! * `mouse_invert_y`: `"true"` to invert vertical look (default `"false"`).
//! * `mouse_deadzone`: `0.0` (default) to `0.9`; raise it if slow mouse movement doesn't turn the camera.
//! * `mouse_accel`: extra gain at high speed on foot, default `3.0` (`0` = linear).
//! * `mouse_aim_accel`: the same while aiming, default `8.0`.
//! * `mouse_aim_overdrive`: highest stick value while aiming, default `2.0` (`1.0` = normal full stick).
//! * `mouse_y_gain`: multiplier on vertical movement, default `1.8`.
//! * `weapon_wheel_scroll`: `"true"` (default) or `"false"`: scrolling opens the weapon wheel and steps through it.
//! * `weapon_wheel_hold`: seconds the wheel stays open after the last scroll, default `1.2`.
//! * `mouse_smoothing`: easing time in seconds, default `0.03` (`0` = off).
//! * `fly_smooth`: `"true"` (default) or `"false"`: in aircraft, keys push the stick over in a moment instead of at once.
//! * `fly_steady`: `"true"`: aircraft that are let go level out and keep their height (default `"false"`).
//! * `fly_mouse`: `"true"`: the mouse flies aircraft, and `bind_fly_mouse` held looks around (default `"false"`: the other way round).
//! * `fly_mouse_speed`: `"Slow"`, `"Normal"` (default) or `"Fast"`; `fly_mouse_invert`: `"true"` to climb by pushing the mouse forward.
//! * `fly_swap_nose`: `"true"` to swap the keys for nose up and nose down (default `"false"`).
//! * `hold_ms`: how long a button is held for what the game wants held, default `500`.
//! * `free_move`: `"true"` (default) or `"false"`: sprint and jump also where the game makes the player walk
//!   (`free_move.rs`); `free_move_missions`: `"true"` to do so when a mission limits the speed, too.
//! * `control_scheme`: `"default"` or `"classic"`, as the game's own setting was the last time: the mod finds out itself.
//!
//! Environment variable overrides:
//! * `VIPER_KBM=0` disables both K&M input and prompt rewriting.
//! * `VIPER_KBM_LAYOUT=default|classic|left-handed` overrides `layout`.
//! * `VIPER_KBM_PROMPTS=0` disables prompt rewriting.
//! * `VIPER_KBM_TRACE=1` enables trace logging.
//! * `VIPER_KBM_MOUSE=0` disables mouse look.
//! * `VIPER_KBM_TEST_INPUT=1` turns on `test_input` (test farms only).

#![cfg_attr(not(test), no_std)]
// The game is Windows only; elsewhere only the unit tests run, and those don't reach everything.
#![cfg_attr(not(windows), allow(dead_code))]

extern crate alloc;

mod board;
mod fly;
mod free_move;
mod icon_movie;
mod input;
mod kbm;
mod kbm_prompts;
mod key_check;
mod keycap_art;
#[cfg(any(windows, test))]
mod logo;
mod menu_ui;
mod others;
mod strokes;
mod switch;
mod test_input;
mod their_keys;
mod window;

use viper::Mod;

// Not in tests run on Windows: it uses the game's memory functions.
#[cfg(not(all(test, windows)))]
viper::register!(register);

fn is_disabled_str(s: &str) -> bool {
    let t = s.trim();
    t == "0" || t.eq_ignore_ascii_case("false") || t.eq_ignore_ascii_case("off")
}

fn is_enabled_str(s: &str) -> bool {
    let t = s.trim();
    t == "1" || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("on")
}

fn register(m: &mut Mod) {
    m.description("Native semantic Keyboard & Mouse controls and dynamic K&M button prompts.")
        .author("VIper, viper-mods (@Draythianna); GTA V keys and in-game menu added");

    let env_kbm = viper::host::env_var("VIPER_KBM");
    let env_layout = viper::host::env_var("VIPER_KBM_LAYOUT");
    let env_prompts = viper::host::env_var("VIPER_KBM_PROMPTS");
    let env_trace = viper::host::env_var("VIPER_KBM_TRACE");
    let env_mouse = viper::host::env_var("VIPER_KBM_MOUSE");

    let kbm_disabled = env_kbm.as_deref().is_some_and(is_disabled_str) || m.setting("enabled").is_some_and(is_disabled_str);
    if kbm_disabled {
        viper::log!("kbm            disabled");
        return;
    }

    let layout = env_layout
        .as_deref()
        .or_else(|| m.setting("layout"))
        .map(kbm::Layout::parse)
        .unwrap_or_default();

    // GTA V's keys unless the settings ask for one of the original mod's layouts.
    let gta_v = layout == kbm::Layout::Default;
    let mut bindings = if gta_v {
        menu_ui::gta_v()
    } else {
        kbm::KeyBindings::for_layout(layout)
    };
    bindings.apply_settings(|key| m.setting(key));

    let trace = env_trace.as_deref().is_some_and(is_enabled_str) || m.setting("trace").is_some_and(is_enabled_str);

    let prompts_enabled = !env_prompts.as_deref().is_some_and(is_disabled_str) && !m.setting("prompts").is_some_and(is_disabled_str);

    let mut mouse = menu_ui::gta_v_mouse();
    if env_mouse.as_deref().is_some_and(is_disabled_str) || m.setting("mouse_look").is_some_and(is_disabled_str) {
        mouse.enabled = false;
    }
    let number = |key: &str| -> Option<f32> { m.setting(key)?.trim().parse().ok().filter(|v: &f32| v.is_finite()) };
    if let Some(v) = number("mouse_sensitivity").filter(|v| *v > 0.0) {
        mouse.sensitivity = v;
    }
    for (key, least, most, slot) in [
        ("mouse_deadzone", 0.0, 0.9, &mut mouse.deadzone),
        ("mouse_accel", 0.0, 20.0, &mut mouse.accel),
        ("mouse_aim_accel", 0.0, 30.0, &mut mouse.aim_accel),
        ("mouse_aim_overdrive", 1.0, 4.0, &mut mouse.aim_overdrive),
        ("mouse_y_gain", 0.1, 5.0, &mut mouse.y_gain),
        ("mouse_smoothing", 0.0, 0.3, &mut mouse.smoothing),
        ("weapon_wheel_hold", 0.3, 5.0, &mut mouse.wheel_hold),
    ] {
        if let Some(v) = number(key) {
            *slot = v.clamp(least, most);
        }
    }
    if let Some(v) = m.setting("weapon_wheel_scroll") {
        mouse.wheel_popup = !is_disabled_str(v);
    }
    mouse.invert_y = m.setting("mouse_invert_y").is_some_and(is_enabled_str);

    if let Some(ms) = m.setting("hold_ms").and_then(|s| s.trim().parse().ok()) {
        kbm::set_hold_ms(ms);
    }

    let mut flight = fly::Flight::default();
    for s in &fly::SWITCHES {
        if let Some(v) = m.setting(s.key) {
            *(s.of)(&mut flight) = is_enabled_str(v);
        }
    }
    if let Some(i) = m.setting("fly_mouse_speed").and_then(fly::Flight::speed_named) {
        flight.speed = i;
    }
    kbm::apply_flight(&flight);
    let mut moves = free_move::FreeMove::default();
    for s in &free_move::SWITCHES {
        if let Some(v) = m.setting(s.key) {
            *(s.of)(&mut moves) = is_enabled_str(v);
        }
    }
    kbm::set_classic(
        m.setting("control_scheme")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("classic")),
    );

    let screen = !m.setting("keyboard_screen").is_some_and(is_disabled_str);
    let theme = board::theme_named(m.setting("theme").unwrap_or_default());
    let strokes = strokes::Strokes::parse(
        m.setting("keystrokes").is_some_and(is_enabled_str),
        m.setting("keystrokes_size").unwrap_or_default(),
        m.setting("keystrokes_corner").unwrap_or_default(),
    );
    let menu_text: alloc::string::String = m.key_setting("menu").unwrap_or(menu_ui::MENU_KEY_TEXT).into();
    let in_game = m.setting("menu_window").is_some_and(is_disabled_str);
    let status = install(m, bindings, trace, mouse, prompts_enabled, &moves);
    if let menu_ui::Status::Working = status {
        m.on_start(|g| {
            let mut listener = key_check::Listener::default();
            #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
            let mut keeper = free_move::Keeper::default();
            g.every(25, move |g| {
                kbm::check_keys(g, &mut listener);
                #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
                if free_move::is_ready() {
                    keeper.look(g);
                }
                if let Some(classic) = kbm::new_scheme() {
                    let s = g.settings();
                    if s.set("control_scheme", if classic { "classic" } else { "default" }).is_err() || s.save().is_err() {
                        viper::log!("kbm            couldn't save the Control Scheme");
                    }
                }
                Ok(viper::Flow::Continue)
            });
            #[cfg(windows)]
            {
                let mut seen = their_keys::Seen::default();
                g.every(2000, move |g| {
                    their_keys::look_around(g, &mut seen);
                    Ok(viper::Flow::Continue)
                });
            }
            Ok(())
        });
    }
    let menu_key = menu_ui::Combo::parse(&menu_text);
    let moving = menu_ui::while_moving(&menu_text);
    let model = menu_ui::Model {
        binds: bindings,
        mouse,
        flight,
        moves,
        status,
        theme,
        strokes,
        menu_key,
        menu_text,
        picked_key: None,
        live_key: menu_key,
        save_failed: false,
    };
    window::SHARED.with(|s| *s = Some(model.clone()));
    window::set_strokes(strokes.on);
    let menu = menu_ui::KeysMenu::new(model, screen);
    // Unless the player (or the launcher) picked another key under `[keys] menu`.
    let menu_keys = menu_ui::chords(menu_ui::MENU_KEY_TEXT);
    if in_game {
        m.menu(menu_keys, menu);
        return;
    }
    let open = |_: &viper::Game<'_>| {
        if !window::open() {
            viper::__private::queue_action(window::INGAME.as_bytes());
        }
        Ok(())
    };
    m.action("menu", menu_keys, open);
    m.action(menu_ui::MENU_MOVING, moving, open);
    m.action(window::SAVE, viper::Binding::unbound(), |g| {
        menu_ui::save_window(g);
        Ok(())
    });
    // Without a window, and for a controller (both sticks in): the menu drawn by the game.
    m.named_menu(window::INGAME, viper::Binding::unbound(), menu);
}

fn install(
    m: &Mod,
    bindings: kbm::KeyBindings,
    trace: bool,
    mouse: kbm::MouseConfig,
    prompts_enabled: bool,
    moves: &free_move::FreeMove,
) -> menu_ui::Status {
    let base = viper::hooks::game_base();
    let size = viper::hooks::game_size();
    if base == 0 || size == 0 {
        return menu_ui::Status::Failed;
    }

    // SAFETY: `base..base + size` is the mapped Scarlett 1.0.2.1 game image.
    let took_over = match unsafe { kbm::install(base, size, bindings, trace, mouse) } {
        Ok(took_over) => took_over,
        Err(e) => {
            viper::log!("kbm            not installed: {e}; skipping kbm_prompts install");
            return menu_ui::Status::Failed;
        }
    };

    if crate::test_input::switch_on() || m.setting("test_input").is_some_and(is_enabled_str) {
        let published = kbm::enable_test_input();
        viper::log!("kbm            TEST INPUT ON (injected keys accepted; not for play), block published={published}");
    }

    if prompts_enabled {
        // SAFETY: `base..base + size` is the mapped Scarlett 1.0.2.1 game image.
        if let Err(e) = unsafe { kbm_prompts::install(base, size, took_over) } {
            viper::log!("kbm prompts    not installed: {e}");
        }
    } else {
        viper::log!("kbm prompts    disabled");
    }
    // SAFETY: as above. This runs before there is anybody in the game.
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    unsafe {
        free_move::install(base, size, moves);
    }
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
    let _ = moves;
    menu_ui::Status::Working
}
