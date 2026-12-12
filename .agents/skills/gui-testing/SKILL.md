---
name: gui-testing
description: Test the dng-code desktop app (GPUI) end to end WITHOUT touching the user's mouse, keyboard or focus, using dng_gui_start / dng_gui_input / dng_gui_shot / dng_gui_assert / dng_gui_dialogs / dng_gui_stop. Use whenever a UI change must be verified by running the app.
---

# GUI testing without hijacking the user's input

The app runs **off-screen and unfocused**; input is posted straight to its window; screenshots
come from the window itself. The user can keep working the whole time.

1. **Start**: `dng_gui_start` builds (`cargo build -p dng-app`) and launches. Use a scratch
   `workspace` (e.g. `.dng/gui-ws`, created for you) for anything that creates/renames/deletes
   files — never the project itself. `script` presets UI state through `DNG_SCRIPT`
   (`;`-separated): `terminal`, `term:<cmd>`, `problems`, `output`, `settings`, `files`,
   `commands`, `extensions`, `git`, `search:<q>`, `open:<path>`, `split`, `light`, `type:<text>`.
2. **Look**: `dng_gui_shot` (default `scale: 0.5`) → read the returned PNG. Crop with `region`
   to look at a small area for fewer tokens.
3. **Act**: `dng_gui_input` with coordinates **from the last shot** (scale is remembered):
   `click`, `double_click`, `rclick`, `drag`, `scroll`, `type` (Unicode, Vietnamese OK), `key`,
   `wait`. Ctrl/Alt shortcuts cannot be posted: reach commands via the menus (File/Edit/View/Help)
   or the command palette (title-bar search box, or View → Command Palette).
4. **Verify cheaply**: `dng_gui_assert {name}` compares with `.dng/gui/baselines/<name>.png` and
   answers pass/fail + `diff_percent` as text — no image tokens. First run (or `update: true`)
   records the baseline; on failure inspect the written `.diff.png` / `.actual.png`.
5. **Native dialogs** (file pickers, OS message boxes) pop up on the user's real screen: avoid
   Open File/Folder and Save As in tests; if one appears, `dng_gui_dialogs {close: true}` moves
   it off-screen and cancels it. App prompts (save/delete confirmations) render inside the window.
6. **Stop**: `dng_gui_stop` (kills only the instance it started).

Never use SendKeys, SetCursorPos, mouse_event or SetForegroundWindow on the user's session.
