# egui-pad architecture

How the library is built, for people and for AI agents working on it. Read
the [README](../README.md) first for what it does from the outside; this
file explains how, and where to change what. Working rules, design
decisions to keep and next steps are in [CLAUDE.md](../CLAUDE.md).

## The idea in one paragraph

egui already has a focus, keyboard navigation and accessibility hooks.
egui-pad does not replace them: it sits **between the platform and egui**,
as an egui `Plugin`. Before each pass it rewrites the pass' `RawInput`
(gamepad buttons become key events, keys are filtered or translated, a
pointer is synthesised where needed). At the start of the pass it fixes the
focus (restore it, move it into a modal, skip dead ends). At the end of the
pass, once every widget has been laid out, it decides where an arrow moves
the focus with its own spatial rules. Everything relies on egui's public
API; the few egui internals it depends on are listed at the end.

## Layers

```
 gilrs (gamepad)          keyboard, mouse, touch (egui integration)
       │                                  │
       ▼                                  │
 GamepadInput ──► Action ◄── push_action  │
 (gamepad.rs)    (action.rs)              │
       │  uses repeat.rs, stick.rs        │
       ▼                                  ▼
 ┌─────────────────────────────────────────────────────┐
 │ EguiPad (pad.rs): the egui Plugin, owns everything   │
 │   ActionInjector (egui_adapter/): Actions → egui     │
 │     navigator.rs + spatial.rs: where arrows go       │
 │   FeedbackTracker (feedback/): what input achieved   │
 └─────────────────────────────────────────────────────┘
                          │ rewritten RawInput, focus requests
                          ▼
                         egui
```

- **Core** (`action.rs`, `repeat.rs`, `stick.rs`): no dependencies, no
  features. The vocabulary (`Action`, `Direction`) and the pieces that turn
  held directions and analog sticks into discrete steps. Meant to drive
  other UI libraries one day.
- **Gamepad** (`gamepad.rs`, feature `gilrs`): `GamepadInput` polls gilrs
  and produces `Action`s through a remappable `ButtonMap`; also vibration
  (`Rumble`) and button capture for remapping screens.
- **egui adapter** (`egui_adapter/`, feature `egui`): `ActionInjector`, the
  heart of the library. It can be used without the plugin (three calls per
  pass, see below).
- **Navigation** (`navigator.rs`, `spatial.rs`): pure functions over the
  widgets of a pass. `spatial` ranks rectangles for a direction;
  `navigator` knows about egui (layers, popups, focus groups) and calls
  `spatial`.
- **Feedback** (`feedback/`): turns input into `FeedbackEvent`s (for app
  sounds) and gamepad rumbles, from what the input *did*, not which key was
  pressed.
- **Plugin** (`pad.rs`): `EguiPad` wires everything into egui's plugin
  hooks and exposes the app-facing API (`install`, `handle`, `group`,
  `screen`, `feedback`, `rumble`…).

## File map

| File | Feature | Contents |
|---|---|---|
| `src/lib.rs` | — | Crate docs and re-exports |
| `src/action.rs` | — | `Action`, `Direction` |
| `src/repeat.rs` | — | `DirectionalRepeat`: auto-repeat of a held direction |
| `src/stick.rs` | — | Analog stick → direction, with dead zone and hysteresis |
| `src/gamepad.rs` | `gilrs` | `GamepadInput`, `ButtonMap`, `GamepadConfig`, `Rumble` |
| `src/spatial.rs` | `egui` | `best_candidate`: the TV-style ranking rules |
| `src/navigator.rs` | `egui` | `find_target`: popups, layers, focus groups; `is_chrome`, `first_widget` |
| `src/egui_adapter/mod.rs` | `egui` | `ActionInjector`: state, `inject`, `begin_pass`, `end_pass`, popups, hover |
| `src/egui_adapter/config.rs` | `egui` | `InjectorConfig`, `KeyMap`, `KeyBinding`, `FocusPolicy`, `SliderMode`, `InputModality` |
| `src/egui_adapter/keys.rs` | `egui` | Keyboard: shortcuts, Escape held, keys of a focused or edited field |
| `src/egui_adapter/widgets.rs` | `egui` | Questions about widgets (reachable, slider axis, chrome…) and synthetic events |
| `src/egui_adapter/tests.rs` | `egui` | Headless tests of the injector |
| `src/feedback/mod.rs` | — | `Feedback`, `FeedbackEvent`, `FeedbackConfig` |
| `src/feedback/tracker.rs` | `egui` | `Intent` (what input asked for) and `FeedbackTracker` (what it achieved) |
| `src/feedback/haptics.rs` | `gilrs` | `Haptics`: which rumble for which event |
| `src/pad.rs` | `egui` (+`gilrs`) | `EguiPad`, `PadConfig`, plugin hooks, app API, plugin-level tests |
| `examples/demo/` | — | eframe demo (desktop and web) and its tests |

## One frame, step by step

egui calls the plugin's hooks; `EguiPad` forwards them to the injector.
Without the plugin, an integration makes the same three calls itself.

1. **`input_hook` → `ActionInjector::inject(ctx, raw, actions)`**, before
   the pass, on the `RawInput`:
   - `GamepadInput::poll` turns gamepad state into `Action`s; actions
     pushed with `EguiPad::push_action` join them.
   - The feedback `Intent`s are read from keys and actions *before* the
     input is rewritten.
   - Input modality is updated: pointer events → `Pointer`; arrows, Tab or
     any action → `Directional`.
   - Keys are filtered (`keys.rs`): shortcuts become actions, Escape held
     is timed, a focused text field that is not being edited swallows
     arrows and Enter.
   - Each action is applied: `Navigate` sends an arrow key to egui (sliders
     use it) and records a `Step`; `Activate` sends Enter; `Back` /
     `CloseAll` stop editing, close popups or go back to a group; app
     actions (`Back` reaching the app, `Menu`, `View`, tabs) are recorded in
     `pressed` for `EguiPad::handle`; `Scroll` and scroll-into-view become
     AccessKit requests; `ContextMenu` becomes a right click.
   - The hover pointer for tooltips is placed or removed.
2. **`on_begin_pass` → `begin_pass(ctx)`**, before any UI code:
   - A focus on a title bar or panel edge moves on; a focus behind a modal
     or on a widget that is gone is dropped.
   - A lost focus is restored when the user navigates (or at once with
     `FocusPolicy::Always`): screen memory, then history, then egui's
     first widget.
   - While a `Step` is pending, egui's own focus move is cancelled
     (`move_focus(None)`): egui-pad decides at the end of the pass.
3. **The app's UI runs.** `EguiPad::group` / `screen` record which widgets
   they hold; `set_focus_lock_filter` records widgets that use arrows;
   `handle` claims app actions.
4. **`output_hook` → `end_pass(ctx, output)`**, on the pass output:
   - For a pending `Step`, unless the focused widget used the arrow (a
     slider being adjusted, a custom widget with a lock filter), the target
     is found with `way_back` (the opposite of the last move goes back) or
     `navigator::find_target`, and focused.
   - Group and screen memories are updated.
   - IME is suppressed for a focused field that is not being edited (no
     on-screen keyboard); the cursor shape is kept while the hover pointer
     is synthetic.

A focus change requested in pass N is visible in pass N+1. Many checks
therefore read `prev_pass` widgets (`ctx.read_response`) at the start of a
pass and `this_pass` widgets at the end.

## State machines

**Input modality** (`InputModality`): `Pointer` until keyboard or gamepad
navigation, `Directional` after; mouse or touch switch back. Most
behaviour (restoring focus, tooltips on focus, IME suppression) applies
only in `Directional`, so mouse users see plain egui.

**Text fields**: *focused* (highlighted, arrows move the focus, no IME) →
Activate, Enter or typing → *editing* (arrows move the cursor) → Back,
Escape or Activate → *focused*. A click edits at once. State:
`ActionInjector::editing`.

**Sliders** under `SliderMode::Activate` (default): *focused* (arrows pass
over) → Activate → *adjusting* (arrows change the value) → Activate, Back,
Escape → *focused*. Under `SliderMode::Direct` the arrows along the slider
always adjust it. State: `adjusting`. egui does not expose which arrows a
widget uses, so sliders are recognised by shape (`slider_axis`: senses
drag, not click) and custom widgets declare themselves with
`set_focus_lock_filter`.

**Back**, one step at a time (`inject`, `Action::Back`):
1. stop editing or adjusting;
2. close the innermost popup (`close_innermost_popup`: a submenu first,
   via `MenuState::open_item`);
3. from a group made with `group_with_back`, focus the group it answers to
   (`group_back`);
4. otherwise record it for the app (`pressed`), claimed with
   `EguiPad::handle(ctx, Action::Back)`.

`CloseAll` (X, Shift+Escape) does all of these at once and always reaches
the app. Escape is bound to `Back` in the `KeyMap` and never reaches egui
(where it would drop the focus).

## Navigation

`navigator::find_target(ctx, from, direction, groups, remembered)`:

1. Candidates are the focusable, enabled, visible widgets of the pass that
   accept interaction (not behind a modal) and are not chrome
   (`is_chrome`: window title bars, panel resize edges).
2. **Popups** (`Order::Foreground` layers) capture the search: inside an
   open popup only its widgets count; from outside, an open popup is
   entered.
3. **Focus groups** are searched from the innermost group of `from`
   outwards. At each level the other groups count as one unit (their
   area), so arrows leave a group as a block. Entering a group gives the
   remembered widget, else the best in the direction, else the first.
4. Same layer first, then any layer.

`spatial::best_candidate` holds the ranking rules (documented at the top
of `spatial.rs`): a candidate must be wholly further along the direction;
the "next row/column" is chosen first; inside it, overlap with the origin,
then distance, then reading order.

**Screens** (`EguiPad::screen`) do not affect arrows. They give their
widgets unique ids (`push_id`) and remember the last focused widget per
screen; when the screen holding the focus disappears, `screen_restore`
picks the new screen's remembered widget or its first.

## Synthetic pointer

Two features need egui to believe the mouse is somewhere:

- **Context menu** (`Action::ContextMenu`): pointer moved to the focused
  widget's centre and secondary button pressed in one pass, released the
  next, pointer gone the one after (egui opens context menus at the
  pointer, `at_pointer_fixed`, so it must still be there on release). An
  off-screen widget is scrolled into view first.
- **Tooltips on focus** (`place_hover`): the pointer is moved onto the
  focused widget; egui shows its tooltip after its own delay. Not in
  popups (hovering a submenu button opens it). Real pointer events take
  over until the focus moves again.

Modality ignores `PointerMoved`, so these do not switch to `Pointer`.

## Feedback pipeline

1. `Intent::of_keys` / `Intent::of_actions` describe what input asked for
   (move, activate, back, app actions), before `inject` rewrites it.
2. `FeedbackTracker::on_input` emits immediate events (Activate) and
   remembers pending moves; `on_begin_pass` confirms a move once the focus
   actually changed (a direction at the edge reports nothing).
3. In `EguiPad::input_hook`, events for app actions are held as
   *unclaimed*; `EguiPad::handle` claims one, and it is delivered at the
   next pass. Unhandled app actions give no feedback. A Back that already
   did something inside egui-pad (closed a popup) is delivered at once.
4. `deliver` filters by `FeedbackConfig` and triggers `Haptics` rumbles.

## egui internals relied on

Checked against egui 0.38. Re-check them when upgrading egui:

- Sliders lock arrows with a focus `EventFilter` that cannot be read back;
  recognised by sense (drag without click).
- Window title bars have id `area_id.with("__title_click")`; panel resize
  edges are thin click+drag strips (`resize_grab_radius_side`).
- `MenuState::from_id(ctx, layer_id, …).open_item` holds the open submenu;
  `SubMenu::id_from_widget_id(button)` is the submenu's layer id.
- Context menus open with `at_pointer_fixed`.
- `WidgetRects::get_layer(layer)` keeps insertion order (used to collect
  the members of groups and screens).
- `Tooltip::should_show_tooltip` only looks at pointer hover and time.
- `Modal::should_close` reacts to Escape, which egui-pad turns into Back.

## Testing

- **Injector tests** (`src/egui_adapter/tests.rs`): a headless `Harness`
  runs `inject` / `run_ui` / `end_pass` with a fixed screen and time, and
  inspects focus, `pressed`, painted shapes and IME.
- **Plugin tests** (`src/pad.rs`): install `EguiPad` on a `Context` and
  run passes, for feedback, groups, screens, chrome.
- **Demo tests** (`examples/demo/`, `harness.rs`): drive the real demo
  screens and name widgets by their label (debug builds store
  `WidgetInfo`). They also walk whole screens checking nothing traps the
  focus. `cargo test` runs them.
- Before committing: `cargo test --all-features`, `cargo clippy
  --all-targets` with no features, default and all features, the demo for
  `wasm32-unknown-unknown`, `RUSTDOCFLAGS="-D warnings" cargo doc`, and
  `cargo fmt --check`. Line endings are LF (`.gitattributes`,
  `.editorconfig`, `rustfmt.toml`).

## How to…

- **Add an action**: a variant in `Action` (document it); a field in
  `ButtonMap` and `ButtonMap::BINDABLE` if a gamepad button can give it;
  a default key in `KeyMap::default`; its effect in `inject`; its intent in
  `Intent::add` and, if it should report, a `Feedback` variant; README and
  crate-docs control tables.
- **Change where arrows go**: `spatial.rs` for ranking rules,
  `navigator.rs` for what counts as a candidate and for groups. Add a case
  to the demo screens (`custom.rs` collects layouts) with a test.
- **Support a new kind of widget**: if it uses arrows, it should call
  `EguiPad::set_focus_lock_filter`; if egui-pad must recognise an egui
  widget by itself, see `widgets.rs` (`slider_axis`, `is_chrome_id`).
