# egui-pad

A Rust crate that makes any egui UI work with mouse, touch, keyboard and
gamepad (gilrs). Targets: desktop, web (wasm32) and Linux embedded; Android
and iOS are out of scope.

- What it does, for users: [README.md](README.md).
- How it is built and where to change what: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
  Read it before changing navigation, focus or input handling.

## Working rules

- Talk to the user in Italian. Code, comments, docs and README are in
  English.
- Commit only when the user asks.
- Line endings are LF everywhere (`.gitattributes`, `.editorconfig`,
  `rustfmt.toml`). When writing files from scripts on Windows, write with
  `\n` explicitly.
- Every public item is documented (`#![warn(missing_docs)]`). Keep README,
  the crate docs in `src/lib.rs` and the control tables in sync when an
  action, key or default changes.
- Before reporting work as done, run:
  - `cargo test --all-features`
  - `cargo clippy --all-targets -- -D warnings` with no features
    (`--no-default-features`), default features and `--all-features`
  - `cargo clippy --target wasm32-unknown-unknown --example demo --all-features -- -D warnings`
  - `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features`
  - `cargo fmt --check`
- New behaviour gets a test: headless injector tests in
  `src/egui_adapter/tests.rs`, plugin tests in `src/pad.rs`, or demo tests
  that name widgets by label (`examples/demo/harness.rs`).

## Decisions to keep

- Extend egui, don't replace it: only egui's public behaviour and API, so
  it works with every integration (eframe, egui-winit, SDL, macroquad…).
- No custom focus graphics and no change to egui's look: a focus ring drawn
  by egui-pad and a "not editing" field style were both tried and removed.
- No audio library in the crate: it reports `FeedbackEvent`s, the app plays
  sounds (the demo does, in `examples/demo/sounds.rs`).
- Feedback and rumble follow what input achieved, not which key was
  pressed. App actions give feedback only once handled with
  `EguiPad::handle`.
- Controls (rationale for future changes):
  - Escape is Back and never reaches egui (in egui it drops the focus).
  - X (`CloseAll`) means "back all the way": stops editing, closes every
    popup and reaches the app. B goes one step at a time.
  - Shift+Escape is X. Rejected: Alt+Esc (Windows sends the window back,
    GNOME switches windows), Ctrl+Esc (Start menu), Ctrl+Alt+Esc (xkill on
    KDE and Xfce), Space+Esc (Space activates and types). Chromium keeps
    Shift+Esc on the web, hence `escape_hold` (Escape held = X), on by
    default on wasm only.
  - Alt+M = Menu (Start), Alt+V = View (Select), Alt+arrows for tabs and
    scrolling. Not F10 (Windows system menu) or F1 (browser help); not Ctrl
    (macOS Spaces, Linux workspaces, AltGr on Windows).
  - Sliders default to `SliderMode::Activate` (adjust only after Activate):
    the user finds it clearly more comfortable. Adjusting sliders with the
    right stick was rejected (D-pad-only devices).
- Stay cross-platform: the rumble triggers of Xbox pads are not reachable
  through gilrs, and that is accepted.

## Non-obvious facts

- An egui `Plugin` must be `Send + Sync`; gilrs on Windows is not `Sync`, so
  `GamepadInput` sits in a `Mutex` accessed only with `get_mut`.
- Gamepad input does not wake eframe: the plugin requests repaints (16 ms
  with a gamepad connected, a 1 s check for new ones).
- gilrs plays rumble effects in 50 ms steps and ran each effect two steps
  long; egui-pad compensates with a silent pause (covered by a test that
  simulates gilrs' scheduler).
- In the browser a gamepad shows up only after its first button press
  (Gamepad API), and Web Audio starts only after a click or key.
- egui applies only the last focus move of a frame; with repeat every
  80 ms and ~16 ms frames this does not matter.
- A focused field that is not being edited hides its cursor by zeroing the
  cursor stroke in the style; telling egui the window is unfocused is not
  an option, `Response::has_focus` would drop the focus highlight.
- A `DragValue` never edited before is recognised as a text field only from
  its second focused frame; for one frame the cursor may show (text input
  is still blocked).
- While capturing a button for remapping, the gamepad does nothing else:
  cancelling needs mouse, keyboard or an app timeout.
- Whether the OS shows an on-screen keyboard is up to the OS (on Windows
  usually only in tablet mode); a gamepad app needs its own.

## Status and next steps

- Next: publication on crates.io (Cargo.toml metadata, name check, first
  version).
- Still to test by hand with real controllers: the new navigation, sounds,
  vibration, and the web demo with a gamepad.
- Later: a gamepad-navigable virtual keyboard shown while
  `EguiPad::is_editing_text`; adapters for other UI frameworks on top of
  the core (deferred until one is needed).
