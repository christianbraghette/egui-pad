//! Runs a screen of the demo headless, with egui-pad installed, and names
//! widgets by their label, for tests of how the focus moves.

use eframe::egui;
use egui_pad::{Action, Direction, EguiPad, PadConfig};

pub struct Harness<S> {
    ctx: egui::Context,
    screen: S,
    pass: u32,
    /// Whether Back reached the app since the last push.
    back_seen: bool,
}

impl<S: FnMut(&mut egui::Ui)> Harness<S> {
    /// `screen` draws the screen in a central panel, every pass.
    pub fn new(screen: S) -> Self {
        Self::with_config(PadConfig::directional_first(), screen)
    }

    pub fn with_config(config: PadConfig, screen: S) -> Self {
        let ctx = egui::Context::default();
        EguiPad::install(&ctx, config);
        // In debug builds egui then keeps each widget's label and value.
        ctx.global_style_mut(|style| style.debug.show_interactive_widgets = true);
        let mut harness = Self {
            ctx,
            screen,
            pass: 0,
            back_seen: false,
        };
        harness.run(2);
        harness
    }

    pub fn run(&mut self, passes: u32) {
        for _ in 0..passes {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                time: Some(f64::from(self.pass) / 60.0),
                focused: true,
                ..Default::default()
            };
            let screen = &mut self.screen;
            let back_seen = &mut self.back_seen;
            self.ctx
                .run_ui(raw, |ui| {
                    *back_seen |= EguiPad::handle(ui.ctx(), Action::Back);
                    egui::CentralPanel::default().show(ui, |ui| screen(ui));
                })
                .drop_without_applying_deltas();
            self.pass += 1;
        }
    }

    /// Gives the focus to the widget named `name`.
    pub fn focus(&mut self, name: &str) {
        let id = self
            .find(name)
            .unwrap_or_else(|| panic!("no widget named {name:?}"));
        self.ctx.memory_mut(|m| m.request_focus(id));
        self.run(2);
        assert_eq!(self.focused().as_deref(), Some(name));
    }

    /// Presses `direction` and lets the move finish.
    pub fn press(&mut self, direction: Direction) {
        self.push(Action::Navigate(direction));
    }

    /// Pushes `action` and lets what it does finish.
    pub fn push(&mut self, action: Action) {
        self.back_seen = false;
        EguiPad::push_action(&self.ctx, action);
        self.run(3);
    }

    /// Presses each of `directions` in turn, then gives the focused widget.
    pub fn after(&mut self, directions: &[Direction]) -> Option<String> {
        for direction in directions {
            self.press(*direction);
        }
        self.focused()
    }

    pub fn focused(&self) -> Option<String> {
        let id = self.ctx.memory(|m| m.focused())?;
        self.name(id)
    }

    pub fn ctx(&self) -> &egui::Context {
        &self.ctx
    }

    /// Whether Back reached the app since the last push.
    pub fn back_pressed(&self) -> bool {
        self.back_seen
    }

    /// Whether the focused widget is in a popup.
    pub fn focused_in_popup(&self) -> bool {
        self.focused_id()
            .and_then(|id| self.ctx.read_response(id))
            .is_some_and(|r| r.layer_id.order == egui::Order::Foreground)
    }

    pub fn focused_id(&self) -> Option<egui::Id> {
        self.ctx.memory(|m| m.focused())
    }

    fn find(&self, name: &str) -> Option<egui::Id> {
        let ids: Vec<egui::Id> = self.ctx.viewport(|v| {
            v.prev_pass
                .widgets
                .layers()
                .flat_map(|(_, widgets)| widgets.iter().map(|w| w.id))
                .collect()
        });
        ids.into_iter()
            .find(|id| self.name(*id).as_deref() == Some(name))
    }

    /// A widget's label; without one, its role and value (`Slider 40`).
    fn name(&self, id: egui::Id) -> Option<String> {
        self.ctx.viewport(|v| {
            let info = v.prev_pass.widgets.info(id)?;
            Some(match &info.label {
                Some(label) if !label.is_empty() => label.clone(),
                _ => match (&info.current_text_value, info.value) {
                    (Some(text), _) if !text.is_empty() => text.clone(),
                    (_, Some(value)) => format!("{:?} {value}", info.role),
                    _ => format!("{:?}", info.role),
                },
            })
        })
    }
}

/// The demo's config with sliders adjusted at once by the arrows.
pub fn direct() -> egui_pad::PadConfig {
    let mut config = egui_pad::PadConfig::directional_first();
    config.injector.slider_mode = egui_pad::SliderMode::Direct;
    config
}
