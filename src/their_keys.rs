//! Finding the hotkeys of the other mods: in the logs of VIper mods, in ViceHook's list, in the settings
//! of VISE's menu and in the scripts of both. [`crate::others`] knows them from then on.

use alloc::string::String;
use alloc::vec::Vec;

use crate::others::{bits, Theirs};

/// `viper-spotify_radio` as people would write it: `Spotify Radio`.
fn nice_name(package: &str) -> String {
    const LONGEST: usize = 24;
    let mut out = String::new();
    let words = package
        .split(['-', '_', ' '])
        .filter(|w| !w.is_empty() && !w.eq_ignore_ascii_case("viper"));
    for word in words {
        if !out.is_empty() {
            out.push(' ');
        }
        let mut letters = word.chars().filter(|c| c.is_ascii_graphic());
        out.extend(letters.next().map(|c| c.to_ascii_uppercase()));
        out.extend(letters);
    }
    if out.is_empty() {
        out = "Another mod".into();
    }
    out.truncate(LONGEST);
    out.trim_end().into()
}

/// A name that a mod gives itself, as the menu can show it.
fn own_name(name: &str) -> Option<String> {
    // Only letters that the menu's font has: a name without any is none.
    let mut out: String = name.chars().filter(|c| c.is_ascii() && !c.is_ascii_control()).collect();
    for file in [".asi", ".dll"] {
        if out.to_ascii_lowercase().ends_with(file) {
            out.truncate(out.len() - file.len());
        }
    }
    out.truncate(24);
    let out = out.trim();
    out.contains(|c: char| c.is_ascii_alphanumeric()).then(|| out.into())
}

/// The hotkeys in the log of a mod: the framework writes a line ``action `menu` on F4, M`` for each.
fn in_log(package: &str, log: &str) -> Vec<Theirs> {
    let who = nice_name(package);
    log.lines()
        .filter_map(|line| line.split_once("] action `")?.1.split_once("` on "))
        .flat_map(|(_, keys)| crate::menu_ui::chords(keys.trim()))
        .map(|c| Theirs {
            who: who.clone(),
            vk: c.key.vk(),
            mods: bits(c.ctrl, c.shift, c.alt),
            first: true,
        })
        .collect()
}

/// The key that ViceHook, VISE or a script of theirs calls this: `Num 8`, `NUMPAD8`, `Page Up`, `[`, `0x2D`.
fn vk_named(name: &str) -> Option<u8> {
    const MORE: &[(&str, u8)] = &[
        ("num*", 0x6A),
        ("num+", 0x6B),
        ("num-", 0x6D),
        ("num.", 0x6E),
        ("num/", 0x6F),
        ("multiply", 0x6A),
        ("add", 0x6B),
        ("subtract", 0x6D),
        ("decimal", 0x6E),
        ("divide", 0x6F),
        ("nummultiply", 0x6A),
        ("numadd", 0x6B),
        ("numsubtract", 0x6D),
        ("numdecimal", 0x6E),
        ("numdivide", 0x6F),
        ("plus", 0xBB),
        ("backtick", 0xC0),
        ("leftbracket", 0xDB),
        ("rightbracket", 0xDD),
        ("prior", 0x21),
        ("next", 0x22),
        ("back", 0x08),
        ("spacebar", 0x20),
        ("caps", 0x14),
        ("menu", 0x12),
        ("lshift", 0xA0),
        ("rshift", 0xA1),
        ("lctrl", 0xA2),
        ("lcontrol", 0xA2),
        ("rctrl", 0xA3),
        ("rcontrol", 0xA3),
        ("lalt", 0xA4),
        ("lmenu", 0xA4),
        ("ralt", 0xA5),
        ("rmenu", 0xA5),
        ("lbutton", 0x01),
        ("rbutton", 0x02),
        ("mbutton", 0x04),
        ("mouse1", 0x01),
        ("lmb", 0x01),
        ("rmb", 0x02),
        ("mmb", 0x04),
        ("mouse2", 0x02),
        ("mouse3", 0x04),
        ("mousemiddle", 0x04),
        ("xbutton1", 0x05),
        ("xbutton2", 0x06),
        ("mouse4", 0x05),
        ("mouse5", 0x06),
        (";", 0xBA),
        ("=", 0xBB),
        (",", 0xBC),
        ("-", 0xBD),
        (".", 0xBE),
        ("/", 0xBF),
        ("`", 0xC0),
        ("[", 0xDB),
        ("\\", 0xDC),
        ("]", 0xDD),
        ("'", 0xDE),
        ("scrolllock", 0x91),
        ("printscreen", 0x2C),
    ];
    let name: String = name.chars().filter(|c| *c != ' ').map(|c| c.to_ascii_lowercase()).collect();
    if let Some(hex) = name.strip_prefix("0x") {
        return u8::from_str_radix(hex, 16).ok().filter(|vk| (1..255).contains(vk));
    }
    let more = MORE.iter().find(|(n, _)| *n == name).map(|&(_, vk)| vk);
    more.or_else(|| viper_rt::keys::Key::from_name(&name).map(|k| k.vk()))
}

/// `Ctrl+Shift+F7`. `None` for a controller's buttons and for two keys at once.
fn combo(text: &str) -> Option<(u8, u8)> {
    let (mut mods, mut key) = (0, text.trim());
    while let Some((bit, more)) = [
        ("ctrl+", bits(true, false, false)),
        ("shift+", bits(false, true, false)),
        ("alt+", bits(false, false, true)),
    ]
    .iter()
    .find_map(|(name, bit)| {
        Some((
            *bit,
            key.get(..name.len())
                .filter(|k| k.eq_ignore_ascii_case(name))
                .map(|_| &key[name.len()..])?,
        ))
    }) {
        (mods, key) = (mods | bit, more);
    }
    Some((vk_named(key)?, mods))
}

/// The keys in use as ViceHook lists them (`inputClaimsText`): `Alt+P: duty (Leonida Patrol)`, with
/// `, also ...` after it when another has the same, which has a line of its own too. First what mods
/// claimed, then ViceHook's own and those of the launcher that runs; after that come keys of launchers
/// that don't.
fn in_claims(text: &str) -> Vec<Theirs> {
    let end = text.match_indices("--\n").nth(1).map_or(text.len(), |(i, _)| i);
    text[..end]
        .lines()
        .filter_map(|line| {
            let line = line.split(", also ").next()?.trim_end();
            let (keys, rest) = line.split_once(": ")?;
            let (_, who) = rest.strip_suffix(')')?.rsplit_once(" (")?;
            let (vk, mods) = combo(keys)?;
            Some(Theirs {
                who: own_name(who.trim_end_matches(", this runner")).unwrap_or_else(|| nice_name("")),
                vk,
                mods,
                first: false,
            })
        })
        .collect()
}

/// A script without its comments, line for line.
fn code(script: &str) -> String {
    let mut out = String::with_capacity(script.len());
    let mut left = script;
    while let Some(c) = left.chars().next() {
        if let Some(comment) = left.strip_prefix("--") {
            // `--[[ ... ]]` or `--[==[ ... ]==]`, else up to the end of the line.
            let level = comment.strip_prefix('[').map(|s| s.len() - s.trim_start_matches('=').len());
            let long = level.filter(|n| comment[n + 1..].starts_with('['));
            left = match long {
                Some(n) => {
                    let end = alloc::format!("]{}]", "=".repeat(n));
                    comment.find(&end).map_or("", |i| &comment[i + end.len()..])
                }
                None => comment.find('\n').map_or("", |i| &comment[i..]),
            };
        } else if matches!(c, '"' | '\'') {
            let mut was = ' ';
            let end = left[1..].find(|now| {
                let ends = (now == c && was != '\\') || now == '\n';
                was = if was == '\\' { ' ' } else { now };
                ends
            });
            let (text, rest) = left.split_at(end.map_or(left.len(), |i| i + 2));
            out.push_str(text);
            left = rest;
        } else {
            out.push(c);
            left = &left[c.len_utf8()..];
        }
    }
    out
}

/// Each `call("HOME"` in a script without comments, also with a name that the script gives a key
/// (`local KEY = "F7"`): the key, and what follows on that line.
fn calls<'a>(code: &'a str, call: &'a str) -> impl Iterator<Item = (u8, &'a str)> {
    fn quoted(s: &str) -> Option<(&str, &str)> {
        let s = s.trim_start();
        let quote = s.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        s[1..].split_once(quote)
    }
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let given = move |word: &str| {
        code.lines().find_map(|l| {
            let (before, after) = l.split_once(word)?;
            let whole = !before.ends_with(|c: char| is_word(c) || c == '.');
            let after = after.trim_start();
            let after = after.strip_prefix(": string").unwrap_or(after).trim_start();
            quoted(after.strip_prefix('=').filter(|_| whole)?).map(|(key, _)| key)
        })
    };
    code.lines().flat_map(move |l| l.split(call).skip(1)).filter_map(move |args| {
        let (key, rest) = quoted(args).or_else(|| {
            let args = args.trim_start();
            let (word, rest) = args.split_at(args.find(|c| !is_word(c))?);
            Some((given(word).filter(|_| !word.is_empty())?, rest))
        })?;
        Some((vk_named(key)?, rest.trim_start()))
    })
}

/// The hotkeys in a Lua script for ViceHook, which doesn't list those: `vh.hotkey("HOME", open)`.
fn in_script(who: &str, script: &str) -> Vec<Theirs> {
    calls(&code(script), "vh.hotkey(")
        .filter_map(|(vk, rest)| {
            // With `nil` the key is taken away again.
            let does = rest.strip_prefix(',')?.trim_start();
            (!does.starts_with("nil")).then(|| Theirs {
                who: who.into(),
                vk,
                mods: 0,
                first: false,
            })
        })
        .collect()
}

/// The hotkeys in a Luau script for VISE: `if vise.input.just_pressed("J") and vise.input.is_down("SHIFT")`.
fn in_vise_script(who: &str, script: &str) -> Vec<Theirs> {
    calls(&code(script), "input.just_pressed(")
        .map(|(vk, rest)| {
            let rest = rest.split(" or ").next().unwrap_or(rest);
            let held = |names: [&str; 2]| {
                rest.split(" and ").any(|part| {
                    let part = part.trim().trim_start_matches("vise.");
                    names.iter().any(|n| part.starts_with(&alloc::format!("input.is_down(\"{n}\")")))
                })
            };
            Theirs {
                who: who.into(),
                vk,
                mods: bits(held(["CTRL", "CONTROL"]), held(["SHIFT", "SHIFT"]), held(["ALT", "MENU"])),
                first: false,
            }
        })
        .collect()
}

/// The keys of VISE's menu, from its settings file (empty: it has none yet). `alone`: Kerosene isn't
/// there too, then F4 opens the menu as Insert does.
fn in_vise_settings(json: &str, alone: bool) -> Vec<Theirs> {
    const INSERT: u8 = 0x2D;
    const F4: u8 = 0x73;
    let number = |name: &str| -> Option<u8> {
        let (_, after) = json.split_once(&alloc::format!("\"{name}\":"))?;
        let after = after.trim_start();
        after[..after.find(|c: char| !c.is_ascii_digit())?].parse().ok()
    };
    let opens = number("toggle_vk").filter(|&vk| vk != 0).unwrap_or(INSERT);
    let also = match opens {
        INSERT => alone.then_some(F4),
        F4 => Some(INSERT),
        _ => None,
    };
    let quick = ["noclip", "freecam", "waypoint_tp", "heal", "firstperson"];
    let quick = quick
        .iter()
        .filter_map(|n| number(&alloc::format!("{n}_hotkey_vk")).filter(|&vk| vk != 0));
    let mut keys: Vec<(u8, u8)> = Some(opens).into_iter().chain(also).chain(quick).map(|vk| (vk, 0)).collect();
    // `"row_key_bindings": { "enabled": true, "items": [ {"row": "self/godmode", "key": "Ctrl+F9", ...} ] }`
    let rows = json.split_once("\"row_key_bindings\"").map_or("", |(_, rows)| rows);
    let (on, rows) = rows.split_once("\"items\"").unwrap_or_default();
    if on.contains("true") {
        let rows = rows.split(']').next().unwrap_or(rows);
        let texts = rows.split("\"key\": \"").skip(1).filter_map(|r| r.split('"').next());
        keys.extend(texts.filter_map(combo));
    }
    keys.into_iter()
        .map(|(vk, mods)| Theirs {
            who: "VISE Menu".into(),
            vk,
            mods,
            first: false,
        })
        .collect()
}

/// `name = Chaos Trainer` in the `manifest.ini` of a Lua mod.
fn name_in(manifest: &str) -> Option<String> {
    manifest
        .lines()
        .filter_map(|l| l.split_once('='))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case("name"))
        .and_then(|(_, name)| own_name(name))
}

/// All of these, each once.
fn each_once<'a>(all: impl Iterator<Item = &'a Theirs>) -> Vec<Theirs> {
    let mut out: Vec<Theirs> = Vec::new();
    for t in all {
        if !out.contains(t) {
            out.push(t.clone());
        }
    }
    out
}

/// For the log: `Chaos Trainer (Home, Num 5), Spotify Radio (Ctrl + V)`.
fn told(all: &[Theirs]) -> String {
    let mut out = String::new();
    for (i, t) in all.iter().enumerate() {
        let same = i > 0 && all[i - 1].who == t.who;
        if i > 0 {
            out.push_str(if same { ", " } else { "), " });
        }
        if !same {
            out.push_str(&t.who);
            out.push_str(" (");
        }
        out.push_str(&crate::board::keys_name(t.vk, t.mods));
    }
    if !all.is_empty() {
        out.push(')');
    }
    out
}

#[cfg(windows)]
pub use look::{look_around, Seen};

#[cfg(windows)]
mod look {
    use super::*;
    use crate::others::{self, vicehook};
    use alloc::format;
    use viper::__private::rt::sys;
    use viper::host;

    /// The most that is read of a script or a settings file.
    const MOST: usize = 256 * 1024;

    /// What [`look_around`] found so far.
    #[derive(Default)]
    pub struct Seen {
        mods: Vec<String>,
        /// Of the VIper mods, of ViceHook's list, and in files.
        theirs: [Vec<Theirs>; 3],
        /// The hotkeys of VIper mods that ran at any time.
        known: Vec<Theirs>,
        /// ViceHook's list as it was.
        claims: String,
        /// Each with its hotkeys.
        files: Vec<(File, Vec<Theirs>)>,
        looks: u32,
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        /// The `main.lua` of a ViceHook mod.
        Lua,
        /// A script for VISE.
        Luau,
        /// The settings of VISE's menu, and whether Kerosene isn't there.
        Menu(bool),
    }

    /// A file that has hotkeys, and when it was written last.
    #[derive(PartialEq)]
    struct File {
        kind: Kind,
        /// Its mod, as a folder or a file is called.
        name: String,
        path: String,
        stamp: (u64, u64),
    }

    fn wide(path: &str) -> sys::WidePath {
        sys::WidePath::join(&[], path)
    }

    fn read(path: &str) -> Option<String> {
        let bytes = sys::read_file(&wide(path), MOST)?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn list(folder: &str) -> Vec<sys::DirEntry> {
        sys::list_dir(&wide(folder)).unwrap_or_default()
    }

    /// The folder that a loaded plugin is in.
    fn folder_of(module: &str) -> Option<String> {
        // SAFETY: only reads the export tables of loaded modules.
        let find = |name: &str| unsafe { host::resolve_proc("kernel32.dll", name).or_else(|| host::resolve_proc("kernelbase.dll", name)) };
        let name: Vec<u16> = module.encode_utf16().chain([0]).collect();
        let mut path = [0u16; 1024];
        // SAFETY: both as Windows documents them; the name ends with a 0, the path has the size given.
        let len = unsafe {
            let handle: unsafe extern "system" fn(*const u16) -> usize = core::mem::transmute(find("GetModuleHandleW")?);
            let file: unsafe extern "system" fn(usize, *mut u16, u32) -> u32 = core::mem::transmute(find("GetModuleFileNameW")?);
            match handle(name.as_ptr()) {
                0 => return None,
                module => file(module, path.as_mut_ptr(), path.len() as u32) as usize,
            }
        };
        let path = String::from_utf16_lossy(path.get(..len)?);
        path.rsplit_once('\\').map(|(folder, _)| folder.into())
    }

    /// The files that have hotkeys now.
    fn files() -> Vec<File> {
        let mut out = Vec::new();
        let mut add = |kind, name: &str, folder: String, file: &sys::DirEntry| {
            out.push(File {
                kind,
                name: name.into(),
                path: format!("{folder}\\{}", file.name),
                stamp: (file.modified, file.size),
            });
        };
        let mods = |folder: &str| list(folder).into_iter().filter(|m| m.is_dir && !m.name.starts_with('.'));
        if let Some(home) = vicehook::folder() {
            for m in mods(&format!("{home}\\scripts")) {
                let folder = format!("{home}\\scripts\\{}", m.name);
                if let Some(f) = list(&folder).iter().find(|f| f.name.eq_ignore_ascii_case("main.lua")) {
                    add(Kind::Lua, &m.name, folder, f);
                }
            }
        }
        if let Some(folder) = folder_of("vise-menu.asi") {
            let there = list(&folder);
            let find = |name: &str| there.iter().find(|f| f.name.eq_ignore_ascii_case(name));
            let none = sys::DirEntry {
                name: "vise-menu-settings.json".into(),
                is_dir: false,
                size: 0,
                modified: 0,
            };
            let settings = find(&none.name).unwrap_or(&none);
            add(Kind::Menu(find("Kerosene.asi").is_none()), "", folder.clone(), settings);
        }
        let home = folder_of("vise-luau.asi").and_then(|f| f.rsplit_once('\\').map(|(home, _)| String::from(home)));
        if let Some(home) = home {
            let is_script = |f: &sys::DirEntry| !f.is_dir && f.name.to_ascii_lowercase().ends_with(".luau");
            let scripts = format!("{home}\\scripts");
            for f in list(&scripts).iter().filter(|f| is_script(f)) {
                add(Kind::Luau, &f.name[..f.name.len() - 5], scripts.clone(), f);
            }
            for m in mods(&format!("{home}\\packages")) {
                let folder = format!("{home}\\packages\\{}\\scripts", m.name);
                for f in list(&folder).iter().filter(|f| is_script(f)) {
                    add(Kind::Luau, &m.name, folder.clone(), f);
                }
            }
        }
        out
    }

    impl File {
        fn hotkeys(&self) -> Vec<Theirs> {
            let text = read(&self.path).unwrap_or_default();
            match self.kind {
                Kind::Lua => {
                    let manifest = self
                        .path
                        .rsplit_once('\\')
                        .and_then(|(folder, _)| read(&format!("{folder}\\manifest.ini")));
                    let who = manifest.and_then(|m| name_in(&m)).unwrap_or_else(|| nice_name(&self.name));
                    in_script(&who, &text)
                }
                Kind::Luau => in_vise_script(&nice_name(&self.name), &text),
                Kind::Menu(alone) => in_vise_settings(&text, alone),
            }
        }
    }

    /// Looks up the hotkeys of the mods that run, when those changed. On the game's thread, now and then.
    pub fn look_around(g: &viper::Game<'_>, seen: &mut Seen) {
        /// The lines with the hotkeys are near the top of a log.
        const TOP: usize = 32 * 1024;
        /// Every how many times the files are looked at.
        const FILES: u32 = 5;
        let (mut new, mut changed) = (false, false);
        let mods: Vec<String> = g
            .mods()
            .into_iter()
            .filter(|(name, _, runs)| *runs && name != env!("CARGO_PKG_NAME"))
            .map(|(name, ..)| name)
            .collect();
        if mods != seen.mods {
            seen.theirs[0].clear();
            for name in &mods {
                let file = sys::WidePath::join(&[&sys::viper_dir()], &format!("mods\\{name}.log"));
                if let Some(log) = sys::read_file(&file, TOP) {
                    seen.theirs[0].extend(in_log(name, &String::from_utf8_lossy(&log)));
                }
            }
            for t in &seen.theirs[0] {
                if !seen.known.contains(t) {
                    seen.known.push(t.clone());
                    new = true;
                }
            }
            seen.mods = mods;
            changed = true;
        }
        if let Some(claims) = vicehook::claims().filter(|c| *c != seen.claims) {
            seen.theirs[1] = in_claims(&claims);
            seen.claims = claims;
            changed = true;
        }
        if seen.looks.is_multiple_of(FILES) {
            let files = files();
            if !files.iter().eq(seen.files.iter().map(|(f, _)| f)) {
                let mut old = core::mem::take(&mut seen.files);
                for f in files {
                    // Only what was written since is read again.
                    let was = old.iter().position(|(o, _)| *o == f).map(|i| old.swap_remove(i).1);
                    let keys = was.unwrap_or_else(|| f.hotkeys());
                    seen.files.push((f, keys));
                }
                seen.theirs[2] = seen.files.iter().flat_map(|(_, keys)| keys).cloned().collect();
                changed = true;
            }
        }
        seen.looks = seen.looks.wrapping_add(1);
        if !changed {
            return;
        }
        let all = each_once(seen.theirs.iter().flatten());
        viper::log!("other mods     {} running: {}", seen.mods.len(), seen.mods.join(", "));
        viper::log!("their keys     {}", if all.is_empty() { "none found".into() } else { told(&all) });
        others::found(all, new);
    }
}

/// Some hotkeys, for a look at the menu.
#[cfg(test)]
pub fn sample() -> Vec<Theirs> {
    // Or these, as ViceHook would list them.
    if let Some(list) = std::env::var("OTHER_MODS").ok().filter(|l| l.contains(": ")) {
        return in_claims(&list);
    }
    let lua = in_script(
        "Chaos Trainer",
        "vh.hotkey(\"HOME\", f) vh.hotkey(\"END\", f) vh.hotkey(\"NUMPAD5\", f) vh.hotkey(\"NUMPAD8\", f)",
    );
    let claims = in_claims(
        "F4: open / close ViceMenu (ViceMenu)\n--\nInsert: reload plugins (ViceHook)\nF5: force on-foot mode (VODKA, this runner)\n--\n",
    );
    let log = in_log("spotify-radio", "[1] action `open` on M\n[1] action `next` on Ctrl+V\n");
    let vise = in_vise_script("Speed Trap", "if vise.input.just_pressed(\"F10\") then");
    [log, claims, lua, vise].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: u8 = 1;
    const SHIFT: u8 = 2;
    const ALT: u8 = 4;
    const M: u8 = b'M';

    fn list(all: Vec<Theirs>) -> Vec<(String, u8, u8)> {
        all.into_iter().map(|t| (t.who, t.vk, t.mods)).collect()
    }

    #[test]
    fn keys_that_vicehook_lists() {
        let text = "Alt+P: duty (Leonida Patrol), also VODKA: x\nCtrl+Shift+F7: a (b) c (My Mod.asi)\nPad A+Pad RB: x (Pad Mod)\n\
            Num +: more (Plus)\nQ+E: two (Two)\n: x\nnothing\n--\nInsert: reload plugins (ViceHook)\n`: the console (ViceHook)\n\
            F5: force on-foot mode (VODKA, this runner)\n--\nF10: its menu (larp)\n";
        let t = |who: &str, vk, mods| (String::from(who), vk, mods);
        assert_eq!(
            list(in_claims(text)),
            [
                t("Leonida Patrol", b'P', ALT),
                t("My Mod", 0x76, CTRL | SHIFT),
                t("Plus", 0x6B, 0),
                t("ViceHook", 0x2D, 0),
                t("ViceHook", 0xC0, 0),
                t("VODKA", 0x74, 0),
            ]
        );
        assert!(in_claims(text).iter().all(|t| !t.first));
    }

    #[test]
    fn hotkeys_in_lua_scripts() {
        let script = "local n = vh.native\nlocal KEY = 'F7' -- change me\nlocal cfg = {}\n-- vh.hotkey(\"F1\", x)\n\
            vh.hotkey(\"HOME\", toggle)\n  vh.hotkey( 'numpad8' , function() boost() end)\nvh.hotkey(KEY, go) vh.hotkey(\"K\", nil)\n\
            vh.hotkey(cfg.key, go)\nvh.hotkey(UNKNOWN, go)\nvh.hotkey(\"F20\", go)\nvh.hotkey(\"PAGEUP\", function(\nvh.hotkey(";
        let vks: Vec<u8> = in_script("M", script).iter().map(|t| t.vk).collect();
        assert_eq!(vks, [0x24, 0x68, 0x76, 0x21]);
        assert_eq!(
            name_in("id = chaos-trainer\r\nname = Chaos Trainer\r\n").as_deref(),
            Some("Chaos Trainer")
        );
        assert_eq!(name_in("id = x"), None);
    }

    #[test]
    fn names_without_letters_the_font_has() {
        let who = |text: &str| in_claims(text)[0].who.clone();
        assert_eq!(
            who("F1: x (\u{422}\u{440}\u{435}\u{439}\u{43d}\u{435}\u{440})\n"),
            "Another mod",
            "its key still gets a dot"
        );
        assert_eq!(who("F1: x (\u{422}\u{440}\u{435} 2.asi)\n"), "2");
    }

    #[test]
    fn comments_are_not_code() {
        let s = "a -- b\n--[[ c\nd ]] e\n\"--f\" --[==[ ]] g ]==] h '\\'--i' -- j\n--[x k\nl --[[ m";
        assert_eq!(code(s), "a \n e\n\"--f\"  h '\\'--i' \n\nl ");
        assert_eq!(code("\"open\n-- x\n'"), "\"open\n\n'");
        assert!(in_script("M", "--[[\nvh.hotkey(\"F1\", x)\n]]").is_empty());
    }

    #[test]
    fn hotkeys_in_vise_scripts() {
        let script = "local SAVE: string = \"F11\"\nif vise.input.just_pressed(\"NUMPAD7\") then\n\
            elseif input.just_pressed(SAVE) then\nif vise.input.just_pressed(\"J\") and vise.input.is_down(\"SHIFT\") \
            and not vise.input.is_down(\"CTRL\") then\nif vise.input.just_pressed(\"EQUALS\") or vise.input.just_pressed(\"PLUS\") \
            and vise.input.is_down(\"CTRL\") then\nvise.input.pad_just_pressed(\"B\") vise.input.is_down(\"W\") \
            vise.input.just_pressed(KEYS[i])\n--vise.input.just_pressed(\"F1\")";
        let all: Vec<(u8, u8)> = in_vise_script("M", script).iter().map(|t| (t.vk, t.mods)).collect();
        assert_eq!(all, [(0x67, 0), (0x7A, 0), (b'J', SHIFT), (0xBB, 0), (0xBB, CTRL)]);
    }

    #[test]
    fn keys_of_vises_menu() {
        let keys = |json: &str, alone| in_vise_settings(json, alone).iter().map(|t| (t.vk, t.mods)).collect::<Vec<_>>();
        assert_eq!(keys("", true), [(0x2D, 0), (0x73, 0)], "without settings");
        assert_eq!(keys("", false), [(0x2D, 0)], "beside Kerosene");
        let json = |on: &str| {
            "{\n  \"ui\": {\n    \"toggle_vk\": 119,\n    \"language\": \"en\"\n  },\n  \"tuning\": {\n    \"noclip_hotkey_vk\": 0,\n    \
                \"heal_hotkey_vk\": 118,\n    \"criminal_profile_lock\": true\n  },\n  \"row_key_bindings\": {\n    \"enabled\": ON,\n    \"items\": [\n      \
                {\"row\": \"self/godmode\", \"key\": \"Ctrl+Alt+NumAdd\", \"when\": \"always\", \"label\": \"Godmode\"}\n    ]\n  },\n  \"bookmarks\": [\n    \
                {\"name\": \"x\", \"key\": \"F1\"}  ]\n}\n"
                .replace("ON", on)
        };
        assert_eq!(keys(&json("true"), true), [(0x77, 0), (0x76, 0), (0x6B, CTRL | ALT)]);
        assert_eq!(keys(&json("false"), true), [(0x77, 0), (0x76, 0)]);
        assert_eq!(keys("{\"ui\": {\"toggle_vk\": 115,", true), [(0x73, 0), (0x2D, 0)], "cut short");
    }

    #[test]
    fn every_name_vise_has_for_a_key() {
        let names = "MOUSEMIDDLE Mouse4 Backspace Tab Enter Pause CapsLock Esc Space SPACEBAR PageUp PGDN INS DEL Num0 NumMultiply NumAdd \
            NumSubtract NumDecimal NumDivide MULTIPLY DECIMAL F1 F12 ScrollLock Semicolon Equals PLUS Comma Minus Period Slash Backtick GRAVE \
            TILDE LeftBracket LBRACKET Backslash RightBracket RBRACKET Quote APOSTROPHE CONTROL MENU CAPS LSHIFT RCTRL LALT RMENU XBUTTON1 MOUSE3";
        let not: Vec<&str> = names.split_whitespace().filter(|n| vk_named(n).is_none()).collect();
        assert_eq!(not, [] as [&str; 0]);
    }

    #[test]
    fn what_the_log_says() {
        let all = [
            in_log("spotify-radio", "] action `a` on M, Ctrl+V"),
            in_script("Chaos Trainer", "vh.hotkey(\"NUMPAD5\", f)"),
        ]
        .concat();
        assert_eq!(told(&all), "Spotify Radio (M, Ctrl + V), Chaos Trainer (Numpad 5)");
        assert_eq!(told(&[]), "");
        assert_eq!(each_once(all.iter().chain(&all)).len(), 3);
    }

    #[test]
    fn hotkeys_are_read_from_logs() {
        let log = "[     0.012] mod: Trainer 1.0\r\n\
            [     0.028] action `menu` on F4, M\r\n\
            [     0.028] action `spawn` (unbound)\r\n\
            [     0.029] action `song` on Ctrl+Shift+Space\r\n\
            [     1.029] someone wrote action `x` on purpose\r\n";
        let all = in_log("viper-trainer", log);
        let got: Vec<_> = all.iter().map(|t| (t.vk, t.mods)).collect();
        assert_eq!(got, [(0x73, 0), (M, 0), (0x20, CTRL | SHIFT)]);
        assert!(all.iter().all(|t| t.who == "Trainer"));
        assert!(in_log("x", "").is_empty());
    }

    #[test]
    fn names_are_short_and_drawable() {
        assert_eq!(nice_name("viper-spotify_radio"), "Spotify Radio");
        assert_eq!(nice_name("viper"), "Another mod");
        assert_eq!(nice_name(""), "Another mod");
        assert!(nice_name(&"long-".repeat(30)).len() <= 24);
        assert_eq!(nice_name("caf\u{e9}\u{1F600}"), "Caf");
    }
}
