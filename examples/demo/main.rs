//! A small settings app that works with mouse, touch, keyboard and gamepad.
//! None of the UI code below knows which device is in use.
//!
//! Run with: `cargo run --example demo`
//! Pointer-first variant (no focus until the first arrow press):
//! `cargo run --example demo -- --pointer-first`
//!
//! Gamepad: D-pad or left stick to move, A to press, B to go back,
//! LB / RB for previous / next, right stick to scroll, LT / RT to switch
//! tab, Start for the menu, Select for a controls guide.
//! Keyboard: arrows, Tab, Enter.
//!
//! Text fields work like on a TV: focusing one does not edit it. A / Enter
//! (or typing) starts editing, B / Escape stops it.
//!
//! In the browser: see `web/README.md`. Add `?pointer-first` to the URL for
//! the pointer-first variant.

mod custom;
#[cfg(test)]
mod harness;
mod sounds;
mod widgets;

use eframe::egui;
use egui_pad::{
    Action, ButtonMap, EguiPad, FeedbackEvent, InputModality, PadConfig, Rumble, SliderMode,
};

fn config(pointer_first: bool) -> PadConfig {
    let mut config = if pointer_first {
        PadConfig::default()
    } else {
        PadConfig::directional_first()
    };
    // The gamepad vibrates when the focus moves and on Activate / Back.
    config.feedback.haptics.enabled = true;
    config
}

fn app_creator(config: PadConfig) -> eframe::AppCreator<'static> {
    Box::new(move |cc| {
        EguiPad::install(&cc.egui_ctx, config);
        Ok(Box::new(Demo::default()))
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let pointer_first = std::env::args().any(|a| a == "--pointer-first");
    eframe::run_native(
        "egui-pad demo",
        eframe::NativeOptions::default(),
        app_creator(config(pointer_first)),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;

    let window = web_sys::window().expect("no window");
    let pointer_first = window
        .location()
        .search()
        .is_ok_and(|query| query.contains("pointer-first"));
    let canvas = window
        .document()
        .and_then(|document| document.get_element_by_id("demo"))
        .and_then(|element| element.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .expect("no <canvas id=\"demo\"> in the page");

    wasm_bindgen_futures::spawn_local(async move {
        eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                app_creator(config(pointer_first)),
            )
            .await
            .expect("failed to start the demo");
    });
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Hash)]
enum Screen {
    #[default]
    Main,
    Widgets,
    Custom,
    Library,
    Controls,
}

impl Screen {
    /// The screens as tabs, in the order LT / RT go through them.
    const TABS: [Screen; 5] = [
        Screen::Main,
        Screen::Widgets,
        Screen::Custom,
        Screen::Library,
        Screen::Controls,
    ];

    fn title(self) -> &'static str {
        match self {
            Screen::Main => "Settings",
            Screen::Widgets => "Widgets",
            Screen::Custom => "Custom",
            Screen::Library => "Library",
            Screen::Controls => "Controls",
        }
    }

    /// The tab `step` places after this one, wrapping around.
    fn tab(self, step: isize) -> Screen {
        let here = Self::TABS.iter().position(|s| *s == self).unwrap_or(0) as isize;
        let count = Self::TABS.len() as isize;
        Self::TABS[(here + step).rem_euclid(count) as usize]
    }
}

struct Demo {
    screen: Screen,
    volume: f32,
    subtitles: bool,
    quality: usize,
    last_pressed: Option<String>,
    player_name: String,
    confirm_reset: bool,
    /// The menu opened with Start.
    menu_open: bool,
    /// The controls guide toggled with Select.
    show_help: bool,
    /// The screen with every kind of widget.
    widgets: widgets::Widgets,
    /// The action waiting for a gamepad button on the Controls screen.
    binding: Option<Action>,
    /// The result of the last vibration test.
    vibration: Option<&'static str>,
    /// The last feedback event: where an app would play a sound.
    last_feedback: Option<FeedbackEvent>,
    /// A tone for each feedback event.
    sounds: sounds::Sounds,
    /// The screen with custom widgets and layouts.
    custom: custom::Custom,
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            screen: Screen::default(),
            volume: 70.0,
            subtitles: true,
            quality: 1,
            last_pressed: None,
            player_name: "Player 1".to_owned(),
            confirm_reset: false,
            menu_open: false,
            show_help: false,
            widgets: widgets::Widgets::default(),
            binding: None,
            vibration: None,
            last_feedback: None,
            sounds: sounds::Sounds::new(),
            custom: custom::Custom::default(),
        }
    }
}

impl eframe::App for Demo {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // The actions egui-pad leaves to the app. What they do is up to it.
        // `handle` gives their feedback (sound event, vibration), so it is
        // called only where the action does something: Back on the main
        // screen, or the tabs behind a dialog, give none.
        let dialog_open = self.confirm_reset || self.menu_open;
        let back_does_something = dialog_open || self.screen != Screen::Main;
        if back_does_something && EguiPad::handle(&ctx, Action::Back) {
            if self.confirm_reset {
                self.confirm_reset = false;
            } else if self.menu_open {
                self.menu_open = false;
            } else {
                self.screen = Screen::Main;
            }
        }
        if !self.confirm_reset && EguiPad::handle(&ctx, Action::Menu) {
            self.menu_open = !self.menu_open;
        }
        if EguiPad::handle(&ctx, Action::View) {
            self.show_help = !self.show_help;
        }
        if !dialog_open {
            if EguiPad::handle(&ctx, Action::PreviousTab) {
                self.screen = self.screen.tab(-1);
            }
            if EguiPad::handle(&ctx, Action::NextTab) {
                self.screen = self.screen.tab(1);
            }
        }

        // A sound for each feedback event.
        for event in EguiPad::feedback(&ctx) {
            self.sounds.play(event.feedback);
            self.last_feedback = Some(event);
        }

        egui::Panel::bottom("status").show(ui, |ui| {
            let device = match EguiPad::modality(&ctx) {
                InputModality::Pointer => "mouse / touch",
                InputModality::Directional => "keyboard / gamepad",
            };
            let pad = if EguiPad::gamepad_connected(&ctx) {
                "gamepad connected"
            } else {
                "no gamepad"
            };
            let editing = if EguiPad::is_editing_text(&ctx) {
                " · editing text"
            } else {
                ""
            };
            let feedback = match self.last_feedback {
                Some(e) => format!(" · last feedback: {:?} ({:?})", e.feedback, e.source),
                None => String::new(),
            };
            ui.label(format!("Input: {device} · {pad}{editing}{feedback}"));
        });

        // The tabs: clickable, and followed by LT / RT and Alt + Left / Right.
        egui::Panel::top("tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                for screen in Screen::TABS {
                    ui.selectable_value(&mut self.screen, screen, screen.title());
                }
                ui.weak("LT / RT or Alt + Left / Right");
            });
        });

        if self.show_help {
            egui::Panel::top("help").show(ui, |ui| {
                ui.label(
                    "D-pad / stick: move · A: press · B: back · LB / RB: previous / next ·                      LT / RT: switch tab · Start: menu · Select: this guide.                      Keyboard: Esc back, Shift + Esc back all the way, Alt + M menu, Alt + V this guide, Alt + Left / Right switch tab, Alt + Up / Down scroll",
                );
            });
        }

        // Switching screens, the focus goes to the widget it had on the new
        // one, or to its first widget.
        egui::CentralPanel::default().show(ui, |ui| {
            EguiPad::screen(ui, self.screen, |ui| match self.screen {
                Screen::Main => self.main_screen(ui),
                Screen::Widgets => self.widgets.ui(ui),
                Screen::Custom => self.custom.ui(ui),
                Screen::Library => self.library_screen(ui),
                Screen::Controls => self.controls_screen(ui),
            });
        });

        self.widgets.window(&ctx);

        if self.confirm_reset {
            self.reset_dialog(&ctx);
        } else if self.menu_open {
            self.menu(&ctx);
        }
    }
}

impl Demo {
    fn main_screen(&mut self, ui: &mut egui::Ui) {
        ui.heading("Settings");
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            for name in ["Audio", "Video", "Network"] {
                if ui.button(name).clicked() {
                    self.last_pressed = Some(name.to_owned());
                }
            }
        });

        ui.horizontal(|ui| {
            ui.label("Player name");
            ui.text_edit_singleline(&mut self.player_name);
        });
        ui.add(egui::Slider::new(&mut self.volume, 0.0..=100.0).text("Volume"));
        ui.checkbox(&mut self.subtitles, "Subtitles")
            .on_hover_text("Show subtitles in videos");

        ui.horizontal(|ui| {
            for (i, label) in ["Low", "Medium", "High"].into_iter().enumerate() {
                ui.radio_value(&mut self.quality, i, label);
            }
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Widgets →").clicked() {
                self.screen = Screen::Widgets;
            }
            if ui.button("Open library →").clicked() {
                self.screen = Screen::Library;
            }
            if ui.button("Controls →").clicked() {
                self.screen = Screen::Controls;
            }
            if ui.button("Reset…").clicked() {
                self.confirm_reset = true;
            }
        });

        if let Some(name) = &self.last_pressed {
            ui.label(format!("Last pressed: {name}"));
        }
    }

    fn menu(&mut self, ctx: &egui::Context) {
        egui::Modal::new(egui::Id::unique("menu")).show(ctx, |ui| {
            ui.heading("Menu");
            for (name, screen) in [
                ("Settings", Screen::Main),
                ("Widgets", Screen::Widgets),
                ("Library", Screen::Library),
                ("Controls", Screen::Controls),
            ] {
                if ui.button(name).clicked() {
                    self.screen = screen;
                    self.menu_open = false;
                }
            }
            if ui.button("Close").clicked() {
                self.menu_open = false;
            }
        });
    }

    fn reset_dialog(&mut self, ctx: &egui::Context) {
        egui::Modal::new(egui::Id::unique("reset")).show(ctx, |ui| {
            ui.heading("Reset all settings?");
            ui.label("The focus stays inside this dialog until it closes.");
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    self.confirm_reset = false;
                }
                if ui.button("Reset").clicked() {
                    let screen = self.screen;
                    *self = Self::default();
                    self.screen = screen;
                }
            });
        });
    }

    fn library_screen(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("← Back").clicked() {
                self.screen = Screen::Main;
            }
            ui.heading("Library");
        });
        ui.label("The list follows the focus; the right stick scrolls it. B returns.");

        egui::ScrollArea::vertical().show(ui, |ui| {
            for i in 1..=50 {
                if ui.button(format!("Item {i}")).clicked() {
                    self.last_pressed = Some(format!("Item {i}"));
                    self.screen = Screen::Main;
                }
            }
        });
    }

    fn controls_screen(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            if ui.button("← Back").clicked() {
                self.screen = Screen::Main;
            }
            ui.heading("Controls");
        });

        if let Some(action) = self.binding
            && let Some(button) = EguiPad::take_captured_button(&ctx)
        {
            if let Some(mut config) = EguiPad::config(&ctx) {
                config.gamepad.buttons.bind(action, button);
                EguiPad::set_config(&ctx, config);
            }
            self.binding = None;
        }

        let Some(config) = EguiPad::config(&ctx) else {
            return;
        };
        let buttons = &config.gamepad.buttons;

        egui::Grid::new("bindings").striped(true).show(ui, |ui| {
            for action in ButtonMap::BINDABLE {
                let bound = buttons.buttons(action).cloned().unwrap_or_default();
                ui.label(format!("{action:?}"));
                let text = if self.binding == Some(action) {
                    "Press a gamepad button…".to_owned()
                } else {
                    format!("{bound:?}")
                };
                if ui.button(text).clicked() && self.binding.is_none() {
                    self.binding = Some(action);
                    EguiPad::start_button_capture(&ctx);
                }
                ui.end_row();
            }
        });

        if self.binding.is_some() && ui.button("Cancel").clicked() {
            self.binding = None;
            EguiPad::cancel_button_capture(&ctx);
        }

        ui.add_space(8.0);
        let mut haptics = config.feedback.haptics.enabled;
        if ui.checkbox(&mut haptics, "Haptic feedback").changed() {
            let mut config = config.clone();
            config.feedback.haptics.enabled = haptics;
            EguiPad::set_config(&ctx, config);
        }
        ui.checkbox(&mut self.sounds.enabled, "Sounds");
        let mut wait = config.injector.slider_mode == SliderMode::Activate;
        if ui
            .checkbox(&mut wait, "Sliders wait for Activate")
            .changed()
        {
            let mut config = config.clone();
            config.injector.slider_mode = if wait {
                SliderMode::Activate
            } else {
                SliderMode::Direct
            };
            EguiPad::set_config(&ctx, config);
        }
        if ui.button("Test vibration").clicked() {
            self.vibration = Some(if EguiPad::rumble(&ctx, Rumble::default()) {
                "Vibrating."
            } else {
                "No connected gamepad can vibrate."
            });
        }
        if let Some(message) = self.vibration {
            ui.label(message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_pad::Direction::{Down, Left, Right, Up};
    use harness::Harness;

    #[test]
    fn settings_rows_are_reached_from_the_radios() {
        let mut demo = Demo::default();
        let mut screen = Harness::new(|ui| demo.main_screen(ui));
        screen.focus("Medium");
        // The button below it most in line with it.
        assert_eq!(screen.after(&[Down]).as_deref(), Some("Open library →"));
        screen.focus("Medium");
        assert_eq!(screen.after(&[Up]).as_deref(), Some("Subtitles"));
        screen.focus("Medium");
        assert_eq!(screen.after(&[Right]).as_deref(), Some("High"));
        assert_eq!(screen.after(&[Left, Left]).as_deref(), Some("Low"));
        assert_eq!(
            screen.after(&[Right, Right, Up]).as_deref(),
            Some("Subtitles")
        );
    }
}
