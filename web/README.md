# egui-pad demo in the browser

The demo in `examples/demo/` also runs on the web. gilrs reads gamepads
there through the browser's Gamepad API.

## Build

You need the `wasm32-unknown-unknown` target and the wasm-bindgen CLI at
**the same version** as the `wasm-bindgen` crate in `Cargo.lock`:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version <version in Cargo.lock> --locked
```

Then, from the repository root:

```sh
cargo build --example demo --release --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir web/pkg \
    target/wasm32-unknown-unknown/release/examples/demo.wasm
```

## Run

Serve the `web` folder over HTTP (browsers do not load wasm from `file://`),
for example:

```sh
python -m http.server 8080 --directory web
```

and open <http://localhost:8080>. Add `?pointer-first` to the URL for the
variant without focus until the first arrow press.

## Things to know on the web

- Browsers hide gamepads from a page until a button is pressed while the page
  is open: press any button once to make the gamepad appear.
- Click the page once so that it receives keyboard input.
- Sounds start only after the page received a click or a key press:
  browsers do not count gamepad buttons as interaction.
- Vibration is not available through gilrs on the web:
  `EguiPad::rumble` returns `false`.
