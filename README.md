<p align="center">
  <a href="pictures/banner.png"><img src="pictures/small/banner.jpg" alt="VI Keys: GTA V keyboard and mouse controls for GTA VI" width="100%"></a>
</p>

<p align="center">
  Your GTA V keys in GTA VI, with a menu in the game to change every key.
</p>

<p align="center">
  <b><a href="https://github.com/dreammidnight27/vi-keys/raw/main/download/vi-keys-1.0.0.zip">Download 1.0.0</a></b>
  &nbsp;&middot;&nbsp; <a href="#install">How to install</a>
  &nbsp;&middot;&nbsp; <a href="#the-keys">All the keys</a>
  &nbsp;&middot;&nbsp; <a href="#flying">Flying</a>
  &nbsp;&middot;&nbsp; <a href="#cant-sprint-or-jump">Can't sprint or jump?</a>
  &nbsp;&middot;&nbsp; <a href="CHANGELOG.md">Changelog</a>
</p>

## Pictures

<p align="center">
  <a href="pictures/1-on-foot.png"><img src="pictures/small/1-on-foot.jpg" alt="On foot: click a key to see what it does, then change it" width="100%"></a>
</p>
<p align="center">
  <a href="pictures/2-driving.png"><img src="pictures/small/2-driving.jpg" alt="Driving: drive, shoot, duck from the cops or pull a wheelie" width="49%"></a>
  <a href="pictures/3-flying.png"><img src="pictures/small/3-flying.jpg" alt="Flying: planes and helicopters get their own keys, and help to keep them steady" width="49%"></a>
</p>
<p align="center">
  <a href="pictures/4-phone-and-menus.png"><img src="pictures/small/4-phone-and-menus.jpg" alt="Phone and menus: move the map, scroll to zoom, click to pick" width="49%"></a>
  <a href="pictures/5-mouse.png"><img src="pictures/small/5-mouse.jpg" alt="Mouse: sensitivity, smoothing and more, with sliders" width="49%"></a>
</p>
<p align="center">
  <a href="pictures/6-settings.png"><img src="pictures/small/6-settings.jpg" alt="Settings: six themes, any key or combo to open the menu, and a switch to sprint and jump anywhere" width="49%"></a>
  <a href="pictures/7-other-mods.png"><img src="pictures/small/7-other-mods.jpg" alt="Other mods: a dot means another mod uses that key too" width="49%"></a>
</p>
<p align="center"><sub>Click a picture to see it in 4K.</sub></p>

## Install

**Before you start:** close the game and your launcher.

1. **[Download vi-keys-1.0.0.zip](https://github.com/dreammidnight27/vi-keys/raw/main/download/vi-keys-1.0.0.zip).** Use this link and not the green
   **Code** button: that one downloads the source code.
2. **Extract the zip.** Right-click it and choose **Extract All...**, then **Extract**. Don't copy files out of the zip
   while it is still zipped, and don't put the zip itself in the `mods` folder: the game can't read it there.
3. **Open the extracted folder**, then `vi-keys`, then `mods`. You should see two things: a file called `viper_asi.dll` and
   a folder called `viper`. (Windows may hide the `.dll` part of the name.)
4. **Find your launcher's `mods` folder.** If there isn't one, make a new folder and call it `mods`.
   - VODKA: next to `vodka.exe`. Also turn on "Native mods" in VODKA.
   - LARP launchers: in the LARP folder.
5. **Copy both into it:** `viper_asi.dll` and the whole `viper` folder. Don't take the files out of the `viper` folder. If
   Windows asks, choose to replace the files.
6. **Check it.** Your launcher's `mods` folder should now have this in it. After the first start VIper adds more, like logs; that is
   normal.

   ```
   mods
   |-- viper_asi.dll
   `-- viper
       |-- core
       |   `-- viper_core.dll
       `-- mods
           |-- vi_keys.dll
           `-- vi_keys.toml
   ```

7. **Start the game and load story mode.** In the game's settings, use borderless or windowed. **Control Scheme** can be
   **Default** or **Classic**. Left-Handed isn't supported: some keys would do the wrong thing.
8. **Press Ctrl + K.** The menu opens, and you're done.

There is nothing else to download: the VIper loader that the mod needs is in the zip. The other files in it (this README,
the licenses, `source.zip`) don't go in the game.

### Ctrl + K does nothing?

- Did you copy the zip, or the whole `vi-keys` folder? Only `viper_asi.dll` and the `viper` folder go in.
- Is there a `mods` folder in your `mods` folder? Move `viper_asi.dll` and `viper` up, so it looks like the list in step 6.
- Is it the `mods` folder of the launcher you start the game with? On VODKA, is "Native mods" on?
- Are you in story mode, not still on the loading screen or in the main menu?
- Is a file missing? Your antivirus may have taken it: see "If Windows warns about the files" below.
- Still nothing? Look in `viper\viper.log` and `viper\logs`, in the folder where you put the mod.

### Already have VIper?

Copy only `vi_keys.dll` and `vi_keys.toml` (in the zip's `mods\viper\mods`) into VIper's own `mods` folder.

### Update or remove

- **Update:** close the game, then do the steps again and replace the files. Your keys and settings stay.
- **Remove:** close the game, then delete `vi_keys.dll`, `vi_keys.toml` and the `vi-keys` folder from `viper\mods`. If you
  don't use other VIper mods, you can delete `viper_asi.dll` and the whole `viper` folder instead.

## Good to know

Your launcher's own keyboard controls can stay on: VI Keys ignores what they press, so no key does two things. You don't
need a controller, and any that are plugged in keep working.

To change the theme or the key that opens the menu, open the menu and click **Settings**. Both change at once and are
saved. The menu can open with one key or a combination. If you forget it, delete the `[keys]` part of
`viper\mods\vi-keys\settings.toml` to go back to Ctrl + K.

Ctrl is also crouch, so on foot your character ducks when you press Ctrl + K. If that bothers you, pick a key like Insert.

## Can't sprint or jump?

In safehouses, hotels, shops and some other spots the game itself makes you walk and won't let you jump, with a keyboard
and with a controller. VI Keys lifts that, so you can run, jump and climb there too. It is on from the start. The
switches are in the menu under **Settings > Sprint and jump**:

- **Sprint and jump anywhere** (on): turn it off to leave those places as the game wants them. If it was off when the game
  started, restart the game after you turn it on.
- **In slow missions too** (off): a mission can slow you down on purpose. Turn this on to run there as well, and off again
  if a mission gets stuck.

Nothing else about those places changes: where the game doesn't want weapons, there still are none.

Still can't?

- It only works on game build 1.0.2.1. On another build it leaves the game alone, and the log says so.
- If the wrong keys sprint or jump, set **Control Scheme** to **Default** in the game's settings. Classic works too: VI Keys
  finds out which one you have when you press Space or Ctrl on foot, and remembers it.
- Look for `free move` in `viper\viper.log` (with other VIper mods: `viper\mods\vi-keys.log`). Those lines say what the
  game does where you are. Send that file if they don't help you.

## With other mods

VI Keys is made to run next to other mods:

- **Other keyboard mods** (`viper_kbm` and mods made from it, VISE's `vise-mnk`) don't have to be turned off. VI Keys takes
  over from them, so no key works twice. You get the keys of VI Keys; to use the other mod's keys, remove VI Keys.
- **Trainers and other menus:** while the menu of a VIper mod or VISE's trainer is open, or VIper's own overlay, your keys go
  there and your character stands still. When it closes, you have your keys back.
- **ViceHook mods** (ViceMenu, and Kerosene or Lua mods that run on ViceHook): their menu gets the mouse and its own keys.
  You keep the rest, so you can walk or drive while it is open.
- **Mods for sprinting indoors** (SprintJumpMantle, or Sprint Indoors in Safehouses) can stay. VI Keys leaves alone what
  they already changed in the game.
- **Hotkeys:** a dot on a key means that another mod uses it. Click the key to see which mod, and with Ctrl, Shift or Alt or
  without. If VI Keys uses it too: a VIper mod gets the key and the game doesn't; with a VISE or ViceHook mod both work at
  once. You can move ours to another key.

The dots show the hotkeys of:

- VIper mods
- ViceHook and what its mods list there (ViceMenu, plugins, your launcher's own keys), and Lua mods in its `scripts` folder
- VISE's menu, with its quick hotkeys and your own, and VISE's scripts and packages that aren't turned off

They keep up while you play: a change shows after about ten seconds.

What it can't know about: menus of mods made with something else than VIper, VISE or ViceHook, and hotkeys that a mod
neither lists nor writes out in its script. If one of those uses the same key, both work at once; change one of the two.

## The menu

The hotkey (Ctrl + K) opens the menu in its own window, about three quarters of the screen, above every other window. The
mouse moves into it and stays there. Only the hotkey or **Close** closes it (Alt+F4 works too), and you are back in the
game. The hotkey also works while you sprint or crouch. Drag the empty top part to move the window. Alt+Tab still takes
you to another program. The game keeps running meanwhile, so pause it first if you are in trouble.

If the window doesn't show over the game, set the game to borderless or windowed: nothing can draw over a game in
exclusive full screen.

Click a key, or press it, to see everything it does. Then:

- **Change** moves that action to another key: press the new key, or click it.
- **Remove** takes the action off the key.
- **Put something here** gives the key another action.
- **Undo** and **Reset all keys** are at the bottom left. Esc goes back, but doesn't close the menu.
- On **Mouse**, drag a slider, use + and -, or scroll over it.

Arrow keys and Enter work too. On a controller, View + D-pad down opens the menu drawn in the game. Changes work right
away and are saved to `viper\mods\vi-keys\settings.toml`. Delete that file to go back to the built-in keys.

To have the menu drawn in the game instead of in a window, add this to the end of `vi_keys.toml`
(`keyboard_screen = false` as well makes it a plain list):

    [mod]
    menu_window = false

## Keystrokes

**Settings > Show keystrokes** puts your keys in a corner of the game, for videos: W A S D, Shift, Ctrl, Space and both
clicks. They light up when you press them and say what they do right now: left click is Punch with empty hands, Shoot with
a gun and Pick on the phone, and W is Gas in a car and Faster in a plane. Any other game key you press shows up next to them for a moment. Pick the size and corner there too. It uses the menu's
theme, clicks go through it, and it hides when you switch to another program.

It is a window of its own over the game. In OBS, use **Display Capture**: Game Capture may not record it. The game needs
to be borderless or windowed. Turn it off when you aren't recording if the game feels slower with it.

## Flying

Planes and helicopters have their own keys, the same as in GTA V. They are on the menu's **Flying** page, with options that
make flying easier:

- **Smooth keys** (on): a tap moves the stick a little, and holding the key moves it all the way. Without it, every tap is a
  full pull.
- **Steady flight** (off): let go of the keys and the aircraft levels out and keeps its height. A and D then lean a plane into
  the turn, so you can fly with one hand. Your own keys always win.
- **Fly with the mouse** (off): when it's on, the mouse is the stick, and you hold Shift to look around. When it's off, the mouse
  looks around, and you hold Shift to fly with it. You can pick its speed and invert it.
- **Swap nose up and down** (off): for when Numpad 8 and 5 go the wrong way in your game.

Take off in a plane: hold W, and once it is fast, hold Numpad 5. In a helicopter, W goes up, S goes down and Numpad 8 tips the
nose down to fly forward.

No numpad? Hold Shift and fly with the mouse, or put Nose and Roll on other keys.

Steady flight watches how the aircraft moves and steers against it. So far it has flown lots of different planes and
helicopters in a simulation, not in the real game, so try it up high first.

## The keys

Checked one by one against GTA VI's own control list. Where GTA VI has something GTA V doesn't, it got a free key.

| On foot | | In vehicles | |
|---|---|---|---|
| W A S D | Move | W S A D | Gas, brake, steer |
| Shift | Run | Space | Handbrake |
| Space | Jump, block, dodge | F | Get out |
| Ctrl | Crouch (hold: sit) | Left click | Shoot |
| Q | Take cover, dive in water | Right click | Draw the gun or put it away |
| E | Interact, pick up | Tab (hold) | Vehicle weapons |
| F | Get in, grab, swap gun while aiming | E | Horn, nitrous |
| Left click | Shoot, punch | H | Headlights (bicycle: hop) |
| Right click | Aim, lock on to someone | W and S together | Burnout |
| R | Reload, punch | X (hold) | Duck (hide from the cops) |
| Tab (hold) | Weapon wheel | G | Hit with the door, kick from a bike |
| Scroll | Next or last gun, scope zoom | Q (hold) | Radio and car menu |
| G | Set off explosives; other shoulder while aiming | , and . | Turn signals |
| C | Look behind | C | Look behind |
| | | R | Cinematic camera |
| | | Ctrl / Shift on the gas | Wheelie / stoppie |

| In planes and helicopters | |
|---|---|
| W / S | More or less power; a helicopter goes up or down |
| A / D | Turn left or right |
| Numpad 8 / 5 | Nose down or up |
| Numpad 4 / 6 | Roll left or right |
| Shift (hold) | Fly with the mouse |
| G | Landing gear |
| Left click, right click, Tab | Shoot, draw the gun, weapons |
| Q | Next radio station (hold: vehicle menu) |
| C, R, F | Look behind, cinematic camera, get out |

Everywhere: V camera, M map, Alt switch between Jason and Lucia, Caps Lock Focus (not in aircraft), B (hold) partner menu, Z mission objective
(hold: directions), middle click or Up phone, Esc pause. The arrow keys are the D-pad. On a bicycle, Space sprints. As a
passenger, right click aims and left click shoots.

- **Phone:** arrow keys or scroll to move, Enter or left click to pick. Backspace, right click or Esc goes back and puts it away.
- **Menus:** arrow keys to move, Enter or Space to pick, Backspace to go back, Q and E for the tabs, Esc to close.
- **Map:** W A S D moves it, scroll zooms, Enter sets where to go, R puts a marker.

V, R (in vehicles) and Alt take about half a second: the game has no single button for them, so the mod holds one button
and then presses another. What you press meanwhile comes right after. If one of them doesn't work for you, the game wants
the first button held longer: add this to the end of `vi_keys.toml` (500 is the normal value, in milliseconds):

    [mod]
    hold_ms = 700

## Check it in the game

1. In story mode, press **Ctrl + K**: the menu opens in the middle, on top, and the pointer moves into it.
2. Move the mouse: the pointer stays in the menu and the camera doesn't move.
3. Click R: it says Reload. Press Q: it says Take cover.
4. Put Jump on J, close the menu and press J. Then use Undo.
5. Close with the Close button: your character doesn't shoot or punch.
6. In a safehouse or a hotel, hold Shift and W: you run. Press Space: you jump.
7. Restart the game: changed keys are still there.

If something fails, the lines with `keys menu`, `keys window`, `kbm` and `free move` in `viper\viper.log` say why. No menu at all:
look in `viper\logs`. With more than one VIper mod, that log is `viper\mods\vi-keys.log` instead.

Then play: take cover (Q), talk or open a door (E), change the camera (V), get in a car (F), headlights (H), radio (hold
Q), duck (hold X), switch character (Alt).

In a helicopter, up high: W climbs, Numpad 8 goes forward and A and D turn it. If Numpad 8 and 5 go the wrong way, turn on
**Swap nose up and down**. Then try **Steady flight**: let go of everything, and it should level out and stay at its height.

### A key does the wrong thing?

The mod writes down what the game makes of every key, the first time you use it on foot, with a gun, driving, flying, as a
passenger, on the phone and in menus. There is nothing to turn on. Press each key once, close the game, and look in
`viper\viper.log` (with other VIper mods: `viper\mods\vi-keys.log`) for the `key check` lines, or send that file:

    key check      on foot, Space: A -> JUMP
    key check      driving, H: B -> nothing in the game reacted

The first is right: Space pressed A and the game jumped. The second is worth reporting. `not used here` means the key has
no job there, like W as a passenger.

Good to know: pressing Shift five times quickly makes Windows ask about Sticky Keys. Turn that shortcut off in Windows
Settings, Accessibility, Keyboard. The numpad works with Num Lock on or off.

## If Windows warns about the files

The mod is not signed (that needs a paid certificate), so Windows can't tell who made it, and nobody can promise it never
warns. The files have no installer and no `.exe`, aren't packed or hidden, and the source is included. `SHA256SUMS.txt`
lists what each file must be: in PowerShell, `Get-FileHash <file>` shows the same number if it is the original. If
Defender calls it a threat, don't turn Defender off; send the file to
https://www.microsoft.com/wdsi/filesubmission as a wrong detection. Smart App Control on Windows 11 can block unsigned
files without asking.

## Credits and license

`viper_asi.dll` and `viper_core.dll` are the unchanged VIper Framework 0.3.12 by viper-community (GPL-3.0-or-later).
Source: https://github.com/viper-community/viper/tree/4e6f1473ef2384a24f3f5149c839bb2c933d2428, and in
[download/viper-0.3.12-source.zip](download/viper-0.3.12-source.zip)

Changed in December 2026 from [Keyboard and Mouse Settings](https://github.com/viper-mods/mod-controls) 0.1.3 by
viper-mods (@Draythianna), itself a fork of VIper's `kbm` mod. What changed: GTA V keys built in, the in-game menu
(`src/menu_ui.rs`, `src/board.rs`, `screen/`), live key and mouse changes, and a new name so store updates don't replace it.

Sprinting and jumping indoors (`src/free_move.rs`) is written anew, but others found out where the game blocks it:
[SprintJumpMantle](https://github.com/timmyty/pegassi-towers-free-movement) 1.1.3 by timmyty (MIT) and
[Safehouses](https://github.com/viper-mods/mod-safehouses) 0.3.1 by viper-mods (GPL-3.0-or-later). Where the game keeps
whether a mission is running is from [VISE](https://github.com/letilav0/VISE) by letilav0 (MIT). The MIT notices are in
`THIRD-PARTY.txt`.

The menu uses the Barlow Semi Condensed font (SIL Open Font License, `OFL.txt`).

GPL-3.0-or-later, see `LICENSE`. The source is in this repository. Build it with
`rustup target add x86_64-pc-windows-msvc` and `cargo build --release --locked`.
