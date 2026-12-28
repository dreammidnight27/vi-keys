# Changelog

## v1.1 (VI Keys)

- Planes and helicopters have GTA V's flying keys and a page of their own, with help: smooth keys, steady flight (level and at
  its height when you let go), and flying with the mouse.
- Sprint, jump and climb in safehouses, hotels and other places where the game makes you walk. There is a switch for it,
  and one for slow missions.
- Works with the game's Default and Classic control schemes.

## v1.0.0 (VI Keys)

First public release.

- GTA V style keys on foot, in vehicles, on the phone and in menus, checked against GTA VI's own control list.
- A menu in its own window (Ctrl + K) that shows the whole keyboard and changes every key, with mouse settings, six themes
  and a hotkey you pick yourself.
- Optional keystrokes: your keys in a corner of the game, for videos.
- Runs next to other mods: it takes over from other keyboard mods, hands your keys to a trainer's menu while that is open,
  and leaves other VIper mods their hotkeys. A dot on a key shows that another mod uses it.
- The log (`viper\viper.log`, or `viper\mods\vi-keys.log` with other mods) says what the game made of each key (`key check`).

The versions below are those of Keyboard and Mouse Settings by viper-mods, which VI Keys is made from.

## v0.1.3

Pause-menu and controller-prompt fixes from upstream, contributed by Anna (@Draythianna). Thank you!
This is the first store release since v0.1.1, so it also ships everything in v0.1.2 below.

- Synced with the VIper `kbm` mod, keeping mouse look and the weapon wheel on scroll as they are:
  - Enter and Backspace act as the phone's accept and back keys only while the phone is up, so Enter no longer makes you jump on foot.
  - Keys held by another mod's fired hotkey chord are ignored.
  - Controller input in menus (any button, a trigger or a stick on a physical pad) switches prompts back to Xbox glyphs, including in the pause menu and Photo Studio.
  - A test-only injected input mode for headless checks (`VIPER_KBM_TEST_INPUT=1`, off for play).
- Builds against the VIper framework from GitHub (pinned commit) so the mod CI can build it again.

## v0.1.2

Native keyboard-and-mouse controls for GTA VI with added Mouse Look tuning! Maps keys and mouse buttons to the game's own actions with three layout presets, dynamic on-screen K&M prompts, and full mouse look sensitivity, acceleration, aim overdrive, vertical gain, smoothing, deadzone, weapon wheel timer, and invert-Y sliders in the settings panel.

- New "Weapon wheel hold" slider (`weapon_wheel_hold`, 0.3 to 5 seconds, default 1.2): how long the wheel stays open after the last scroll or mouse movement.
- The settings panel is now titled "Keyboard and Mouse Settings" (the old title showed `&amp;` as plain text).

## v0.1.1.5

- Weapon wheel fix: scrolling now opens the wheel and then the mouse picks the slot, the same as holding the weapon wheel button and moving the stick. Mouse movement keeps the wheel open, and scrolling again refreshes the timer. The first build only stepped through weapons and paused mouse look, which was wrong.

## v0.1.1.4

- Scroll opens the weapon wheel (`weapon_wheel_scroll`, on by default). Scrolling the mouse wheel on foot pops up the wheel instead of cycling weapons. While scoped, the scroll still zooms the sniper scope. Turn the setting off to go back to scroll-to-cycle.

## v0.1.1.3

- Vertical gain (`mouse_y_gain`, default 1.8): a separate multiplier for up and down mouse movement, since looking vertically felt slower than looking sideways.
- Invert Y and deadzone controls in the settings panel (`mouse_invert_y`, `mouse_deadzone`).

## v0.1.1.2

- Aim overdrive (`mouse_aim_overdrive`, default 2.0): while aiming, the right stick is allowed above 1.0, which the game honours, so fast flicks while aiming are no longer capped at the normal turn speed.

## v0.1.1.1

- Aim acceleration (`mouse_aim_accel`, default 8.0): a separate acceleration curve while aiming. Slow movement stays precise and fast movement turns quickly, like normal look. Previously aiming felt slow and sluggish.
- Acceleration, aim acceleration, aim overdrive, vertical gain and smoothing are now settings rather than fixed values, so they can be changed from the panel without a rebuild.

## v0.1.1

This mod adds native keyboard-and-mouse controls to GTA VI. It maps keys and mouse buttons to the game's own actions, with WASD plus mouse buttons by default and three layout presets. On-screen button prompts switch to match your bindings, and the mouse steers the camera, with tunable sensitivity, acceleration and smoothing from the settings panel.

- Mouse look: raw mouse input is read through its own hidden window, because the game's window never received it. It also works through Moonlight, in both relative and absolute mouse modes.
- Easing filter (`mouse_smoothing`, default 0.03) to remove steppy motion, and sensitivity and acceleration sliders in the panel.
- `VIPER_KBM_MOUSE=0` turns mouse look off.