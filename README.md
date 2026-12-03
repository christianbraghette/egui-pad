# egui-pad

Make any [egui](https://github.com/emilk/egui) UI usable with mouse, touch,
keyboard **and gamepad**, without device-specific code in your UI.

You write the UI once, as usual. egui-pad turns keyboard and gamepad input
into device-independent actions (navigate, activate, back…) and hands them to
egui, which already knows how to move the focus between widgets and click the
focused one. On top of that, egui-pad adds what egui is missing for a
couch-friendly, TV-style UI.

## What it adds to egui

- **Gamepad support** through [gilrs](https://gitlab.com/gilrs-project/gilrs):
  D-pad and left stick to move (with auto-repeat while held), A to activate,
  B to go back, X to go back all the way, Y for the context menu, LB / RB
  for previous / next, right stick to scroll. Every button also has a
  keyboard key (Escape is B). Buttons can be remapped at runtime, and optional haptic feedback makes the
  gamepad vibrate when the focus moves or a widget is activated.
- **Arrow navigation like on a TV**: egui-pad moves the focus itself.
  Left and right stay on the row, skip disabled widgets and stop at its end;
  up and down go to the next row, to the widget in line when there is one.
  (egui's own search picks the closest widget in a 90° cone, and often
  jumps between rows.) Focus groups make areas such as a sidebar move as
  one block, and Back from the content can return to the sidebar.
- **Focus that is never lost**
  - Optionally focused from the very first frame, for keyboard- and
    gamepad-first UIs.
  - The first arrow press focuses a widget instead of being ignored.
  - After a dialog closes, the focus returns to where it was; switching
    screens, to where it was on that screen.
  - Modal dialogs pull the focus in and keep it there.
- **Text fields that work like on a TV**: focusing a field does not start
  editing it, so the arrows keep moving the focus. Activate starts editing,
  Back stops it.
- **Sliders that work like on a TV** too: the arrows pass over them until
  Activate starts adjusting.
- **Popups**: the arrows go into an open combo box, menu or colour picker.
  Back closes the innermost one (a submenu before its menu), giving the
  focus back to the widget that opened it, and a further Back reaches the
  app (the previous screen). X does it all at once: closes every popup and
  goes straight back. Y opens the focused widget's context menu.
- **Window title bars and panel edges are skipped**: the arrows and Tab only
  stop on controls.
- **Tooltips for the focused widget**, as if the mouse rested on it
  (`config.injector.tooltip_on_focus`, on by default).
- **Scrolling that follows the focus** inside scroll areas.
- **Feedback events** for sounds: the focus moved, a widget was activated,
  Back… reported from what actually happened, for keyboard and gamepad.
- **Mouse and touch keep working exactly as in egui.** egui-pad tracks which
  kind of device is in use and only steps in for keyboard and gamepad.

## Quick start

```toml
[dependencies]
egui-pad = "0.1"
```

| egui-pad | egui |
|----------|------|
| 0.1      | 0.38 |

Install the plugin once, for example in your eframe app creator:

```rust
use egui_pad::{EguiPad, PadConfig};

eframe::run_native(
    "My app",
    eframe::NativeOptions::default(),
    Box::new(|cc| {
        EguiPad::install(&cc.egui_ctx, PadConfig::default());
        Ok(Box::new(MyApp::default()))
    }),
)
```

That's it: your existing UI now works with a gamepad. The plugin hooks into
egui itself, so it works with any integration (eframe, egui-winit, egui-sdl2,
macroquad…), not only eframe.

The only gamepad-related questions your UI code may want to ask are about
the buttons whose meaning depends on the app: Back, Menu (Start), View
(Select) and the tab buttons (LT / RT). egui-pad gives them no behaviour of
its own: the app handles them with `EguiPad::handle`, which returns `true`
once when the action was pressed:

```rust
if self.screen != Screen::Main && EguiPad::handle(ui.ctx(), Action::Back) {
    self.screen = Screen::Main;
}
if EguiPad::handle(ui.ctx(), Action::Menu) {
    self.menu_open = !self.menu_open;
}
if EguiPad::handle(ui.ctx(), Action::NextTab) {
    self.tab = (self.tab + 1) % TABS;
}
```

Handling an action also gives its feedback (sound event, vibration), as
egui-pad does for its own actions when they have an effect. So call
`handle` only where the action does something: above, Back on the main
screen gives no feedback.

For a UI meant mainly for keyboard or gamepad, start with a widget already
focused:

```rust
EguiPad::install(&cc.egui_ctx, PadConfig::directional_first());
```

## Controls

| Action   | Gamepad (default)      | Keyboard          |
|----------|------------------------|-------------------|
| Move     | D-pad, left stick      | Arrow keys        |
| Next     | RB                     | Tab               |
| Previous | LB                     | Shift+Tab         |
| Activate | A                      | Enter, Space      |
| Back     | B                      | Escape            |
| Back all the way | X              | Shift+Escape*     |
| Context menu | Y                  | Shift+F10         |
| Scroll   | Right stick            | Alt+Up / Alt+Down; Alt+Shift+Left / Right sideways |
| Menu     | Start                  | Alt+M             |
| View     | Select (View)          | Alt+V             |
| Previous / next tab | LT / RT     | Alt+Left / Alt+Right |

1. it stops editing a text field (or adjusting a slider, see `SliderMode`);
2. it closes the innermost open popup: a submenu before its menu, giving
   the focus back to the item that opened it;
3. in a content area that answers to a sidebar, it goes to the sidebar
   (see Focus groups);
4. only then does it reach the app.

X does all of that in one press: it stops editing, closes every popup and
reaches the app, straight to the previous screen.

Back, Menu, View and the tab actions are left to the app: handle them with
`EguiPad::handle`. Escape becomes Back and no longer reaches egui (where it
would drop the focus), so close a dialog on Back rather than with
`egui::Modal`'s `should_close`.

Keyboard shortcuts live in `config.injector.keys` (`KeyMap`), where any
action can be bound to a key and modifiers, e.g. Menu to F2. While a text
field is being edited only Escape and Shift + Escape work: the other keys
belong to the text, where Alt or Ctrl + arrows move the cursor by word.
Holding a shortcut repeats only scrolling.

*On the web, browsers based on Chromium (Chrome, Edge…) keep
Shift + Escape for their task manager on Windows and Linux. There, holding
Escape for half a second does X too, and a short press is Back, sent when
Escape is released: `config.injector.escape_hold`, on by default on the
web only. It can be turned on elsewhere, or off.

Alt rather than
Ctrl: Ctrl + arrows are taken by macOS (Spaces, Mission Control), and
Ctrl + Alt + arrows by many Linux desktops (workspaces) and by AltGr on
Windows.

Gamepad buttons are named by position, so "A" is the bottom face button
(Cross on a PlayStation pad). gilrs calls the bumpers (LB / RB)
`LeftTrigger` / `RightTrigger`, and the analog triggers (LT / RT)
`LeftTrigger2` / `RightTrigger2`.

## Arrow navigation and custom widgets

egui-pad moves the focus with the arrows itself:

- Up and down go to the next row; left and right to the next column of
  the same row, stopping at its end.
- In the next row or column, the widget most in line wins (the top one of
  a column beside a tall card, on a tie); with none in line, the closest.
- Pressing the opposite direction right after a move goes back where the
  focus came from, even across rows of different lengths.
- Disabled widgets are skipped; an open popup keeps the focus inside.

Custom widgets work like any other as long as they take the focus (sense
clicks or drags). A custom widget that uses arrow keys itself, say a knob
turned with Left / Right, says so every pass while it has the focus, in
place of egui's `Memory::set_focus_lock_filter`:

```rust
if response.has_focus() {
    let filter = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
    EguiPad::set_focus_lock_filter(ui.ctx(), response.id, filter);
    // read Left / Right with ui.input(...)
}
```

egui's own sliders and text fields need nothing. A slider (or a custom
widget like the knob above) works like a text field: the arrows pass over
it like any widget, until Activate starts adjusting it; Activate, Back or
Escape stop. With `config.injector.slider_mode = SliderMode::Direct` the
arrows along it move it at once instead, and the others move the focus
away. A widget that consumes the keys it uses (`count_and_consume_key`)
needs nothing either.

### Focus groups

Some layouts need a hint: in a sidebar beside a list, the last message
can sit lower than every folder, so nothing is on its left. Wrap each
area in a focus group:

```rust
ui.horizontal_top(|ui| {
    EguiPad::group(ui, "folders", |ui| folders(ui));
    EguiPad::group(ui, "messages", |ui| messages(ui));
});
```

The arrows move inside a group first. With nothing further inside, they
leave it as one block: Left from any message reaches the folders, and Down
from the last folder goes below the sidebar, not to the messages beside
it. Entering a group gives the focus back to the widget in it that had it
last. Groups do not change the layout, and can be nested.

A content area can answer to another group, as the messages answer to the
folders:

```rust
ui.horizontal_top(|ui| {
    EguiPad::group(ui, "folders", |ui| folders(ui));
    EguiPad::group_with_back(ui, "messages", "folders", |ui| messages(ui));
});
```

Back from a message, with nothing to close (editing, popups), moves the
focus to the folders, on the one that had it last (the selected folder),
and the app does not see it. Back from the folders reaches the app as
usual; X still goes straight to the app.

### Screens

An app with several screens (pages, tabs) shows each one with
`EguiPad::screen`:

```rust
EguiPad::screen(ui, self.page, |ui| match self.page {
    Page::Settings => settings(ui),
    Page::Library => library(ui),
});
```

When the app switches screen, the focus goes to the widget that had it on
the new screen, or to its first widget on a screen not seen yet, instead
of staying behind or landing outside the screen (on a tab bar above it).
Each screen also gets ids of its own, as with `ui.push_id`: without that,
egui's automatic ids depend only on a widget's position, and a widget of
one screen can be taken for the one in the same place on another.

## Text fields

With keyboard or gamepad, a text field (or the number box of a slider or
`DragValue`) goes through two states:

1. **Focused**: highlighted, with no cursor or selection. It does not ask the
   system for text input, so no on-screen keyboard pops up, and the arrows
   move the focus on.
2. **Editing**: entered with A, Enter, or by typing a character. The cursor
   appears and the arrows move it. B, Escape or A again leave editing and keep
   the focus on the field.

The field keeps egui's own look in both states: while focused it shows
egui's focus highlight. A click or a tap edits at once, as in plain egui.

`EguiPad::is_editing_text(ctx)` tells you when to show an on-screen keyboard
of your own. Whether the operating system shows one is up to the system; on
desktop it usually does not.

## Configuration

Everything lives in `PadConfig`:

```rust
let mut config = PadConfig::directional_first();
config.gamepad.left_stick_navigates = false;
config.gamepad.repeat.interval = 0.1; // seconds between repeated steps
config.injector.scroll_to_focus = true;
EguiPad::install(&ctx, config);
```

Change it at runtime with `EguiPad::set_config(ctx, config)`. With the
`serde` feature, every configuration type can be saved and loaded; missing
fields take their default value.

### Remapping buttons

```rust
// When the user picks "rebind Activate":
EguiPad::start_button_capture(ctx);

// Later, every frame until a button is pressed:
if let Some(button) = EguiPad::take_captured_button(ctx) {
    let mut config = EguiPad::config(ctx).unwrap();
    config.gamepad.buttons.bind(egui_pad::Action::Activate, button);
    EguiPad::set_config(ctx, config);
}
```

While capturing, gamepad input does nothing else.

### Haptic feedback

Turn it on and the gamepad vibrates when its input has an effect:

```rust
config.feedback.haptics.enabled = true;
```

It follows what happens, not which button was pressed:

| Event | Default vibration |
|---|---|
| The focus moved (D-pad, left stick, LB / RB) | 1 step |
| The focus moved again while a direction is held | 1 step |
| A focused widget was activated | 3 steps |
| Back | 2 steps |
| Menu (Start), View (Select) | 2 steps each |
| Previous / next tab (LT / RT) | 2 steps |

A step is 50 ms (`Rumble::STEP`), on the weak motor at 70%. Pressing a
direction at the edge of the UI, where the focus cannot move, does not
vibrate, and neither does Activate with nothing focused. Held directions
have their own, short vibration, so that fast steps do not merge into a
buzz. Each
entry of `Haptics` is a `Rumble` (strength of the strong and weak motors,
duration), or `None` to turn it off. Keyboard input never vibrates.

The app can also vibrate the gamepad itself, e.g. on an error:

```rust
EguiPad::rumble(ctx, egui_pad::Rumble {
    strong: 0.5,
    weak: 0.0,
    duration: egui_pad::Rumble::STEP * 2,
});
```

The gamepad used most recently vibrates. Durations are rounded up to whole
steps. The weak motor gives the crispest feedback; the strong motor and
long durations feel like a buzz. Where vibration is not supported (some
gamepads, the web), nothing happens and `rumble` returns `false`.

### Feedback events (sounds)

egui has no sounds. egui-pad tells the app what keyboard and gamepad input
did, so that it can play sounds (or give any other feedback) with the audio
library of its choice:

```rust
for event in EguiPad::feedback(ui.ctx()) {
    match event.feedback {
        Feedback::Moved | Feedback::Repeated => sounds.play("tick"),
        Feedback::Activated => sounds.play("select"),
        Feedback::Back => sounds.play("back"),
        Feedback::Menu | Feedback::View => sounds.play("open"),
        Feedback::PreviousTab | Feedback::NextTab => sounds.play("swipe"),
    }
}
```

| Event | When |
|---|---|
| `Moved` | The focus moved: arrows, Tab, D-pad, left stick, LB / RB |
| `Repeated` | The focus moved again while a direction is held down |
| `Activated` | A focused widget was activated (Enter, Space, A), or its context menu opened (Y, Shift+F10) |
| `Back` | B, Escape or X (once per press) |
| `Menu`, `View` | Start, Select |
| `PreviousTab`, `NextTab` | LT / RT, or Alt+Left / Alt+Right |

Like haptic feedback, events follow what happened: a direction pressed at
the edge of the UI reports nothing, and so does Enter or Space while typing
in a text field. Menu, View, the tabs and a Back that reaches the app,
whose effect is up to it, are reported once the app handles them with
`EguiPad::handle`, at the next pass; unhandled, they report nothing. A move is reported one pass after the key press, once egui
has applied it. Each event says whether it came from the gamepad or the
keyboard; mouse and touch report nothing.

`PadConfig::feedback` holds all feedback settings: which events are
reported (everything is on by default, and each source, `gamepad` or
`keyboard`, and each event can be turned off) and the gamepad vibration,
`feedback.haptics`, which follows the same events.

## Cargo features

| Feature | Default | What it enables |
|---|---|---|
| `egui`  | yes | The `EguiPad` plugin and `ActionInjector`. |
| `gilrs` | yes | Gamepad input. Without it, `EguiPad` improves keyboard navigation only. |
| `serde` | no  | Serialisation of every configuration type. |

With no features, only the device-independent core is built (`Action`,
auto-repeat, stick handling), ready to drive other UI libraries.

## Using the parts on their own

`EguiPad` is a thin plugin over two independent pieces:

- `GamepadInput` reads gamepads and produces `Action`s.
- `ActionInjector` applies `Action`s to egui, in three calls per frame:
  - `inject` on the `RawInput`, before the frame;
  - `begin_pass` at the start of the frame;
  - `end_pass` on the frame's output.

You can feed `ActionInjector` actions from any source, for example your own
key bindings or a network remote.

## Limitations

- Focus groups work within one layer: a window or popup opened inside a
  group's closure is not part of the group.
- Tooltips on focus work by putting egui's pointer on the focused widget,
  which therefore also looks hovered. The real cursor keeps its place and
  shape, and moving the mouse hands the hover back to it.
- Focus restoration recognises widgets by their `egui::Id`. Show the
  screens of an app with `EguiPad::screen`, which gives each one ids of
  its own.
- Android and iOS are out of scope. Android already handles focus natively,
  and egui is still weak on both.
- Tested automatically with egui running headless. Real-controller testing on
  each platform is still to be done.

## Demo

```sh
cargo run --example demo                    # focus from the start
cargo run --example demo -- --pointer-first # focus on first arrow press
```

The demo has five screens, switched with LT / RT, Alt + Left / Right or the
tab bar:

- **Settings**: a small settings page with a modal dialog.
- **Widgets**: every kind of egui widget, each section testing a case for
  keyboard and gamepad: buttons and toggles, radios and a combo box,
  sliders (horizontal, vertical, stepped) and number boxes, text fields
  (single line, password, multi-line), menus and a colour picker, a grid,
  a horizontally scrolling strip, collapsing sections, a disabled section
  and a floating window.
- **Custom**: widgets drawn by hand (a knob and a star rating that use
  Left / Right), wrapped tiles, a sidebar with content, masonry columns,
  and right-to-left and centred layouts.
- **Library**: a long scrolling list.
- **Controls**: button remapping, haptic feedback, sounds and the slider mode.

Start opens a menu and Select a guide to the controls. Haptic feedback is
on in the demo, and every feedback event plays a short synthesized tone
(`examples/demo/sounds.rs`: rodio on the desktop, Web Audio in the browser),
to show how an app can use them. Its tests, run by `cargo test`, check
where the arrows move the focus on the Settings and Widgets screens and
walk the Widgets screen with Next and with the arrows, checking that
nothing traps the focus. None of
its UI code is gamepad-specific.

It also runs in the browser: see [web/README.md](web/README.md).

## Development

```sh
cargo test --all-features
cargo clippy --all-targets --all-features
```

How the library is built, and where to change what, is in
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md); design decisions and next
steps are in [CLAUDE.md](CLAUDE.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or
  <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
