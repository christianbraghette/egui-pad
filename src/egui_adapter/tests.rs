use super::*;
use egui::{Modal, Pos2, Rect, ScrollArea, vec2};
use std::time::Duration;

struct Harness {
    ctx: Context,
    injector: ActionInjector,
    time: f64,
    /// Whether the last pass asked the platform for text input (IME),
    /// which is what brings up an on-screen keyboard.
    wants_text_input: bool,
    /// What the last pass painted.
    shapes: Vec<egui::epaint::ClippedShape>,
}

impl Harness {
    fn new() -> Self {
        Self::with_config(InjectorConfig::default())
    }

    fn with_config(config: InjectorConfig) -> Self {
        Self {
            ctx: Context::default(),
            injector: ActionInjector::new(config),
            time: 0.0,
            wants_text_input: false,
            shapes: Vec::new(),
        }
    }

    fn always() -> Self {
        Self::with_config(InjectorConfig {
            focus_policy: FocusPolicy::Always,
            ..Default::default()
        })
    }

    /// Runs one pass with keyboard `events` and gamepad `actions`.
    fn pass<R>(
        &mut self,
        events: Vec<Event>,
        actions: &[Action],
        mut ui_fn: impl FnMut(&mut egui::Ui) -> R,
    ) -> R {
        self.time += 1.0 / 60.0;
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
            time: Some(self.time),
            focused: true,
            events,
            ..Default::default()
        };
        self.injector.inject(&self.ctx, &mut raw, actions);
        let mut result = None;
        let injector = &mut self.injector;
        let mut output = self.ctx.run_ui(raw, |ui| {
            injector.begin_pass(ui.ctx());
            result = Some(ui_fn(ui));
        });
        self.injector
            .end_pass(&self.ctx, &mut output.platform_output);
        self.wants_text_input = output.platform_output.ime.is_some();
        self.shapes = std::mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        result.unwrap()
    }

    /// Runs passes with no input until egui settles.
    fn idle<R>(&mut self, mut ui_fn: impl FnMut(&mut egui::Ui) -> R) -> R {
        for _ in 0..3 {
            self.pass(vec![], &[], &mut ui_fn);
        }
        self.pass(vec![], &[], ui_fn)
    }

    fn focused(&self) -> Option<Id> {
        self.ctx.memory(|m| m.focused())
    }

    /// Whether the last pass outlined `rect` the way egui shows focus on
    /// a text field: a frame stroked in the selection colour.
    fn outlined_as_focused(&self, rect: Rect) -> bool {
        fn find(shape: &egui::Shape, color: egui::Color32, rect: Rect) -> bool {
            match shape {
                egui::Shape::Rect(r) => {
                    r.stroke.width > 0.0
                        && r.stroke.color == color
                        && r.rect.expand(2.0).contains_rect(rect.shrink(2.0))
                }
                egui::Shape::Vec(shapes) => shapes.iter().any(|s| find(s, color, rect)),
                _ => false,
            }
        }
        let color = self.ctx.global_style().visuals.selection.stroke.color;
        self.shapes.iter().any(|c| find(&c.shape, color, rect))
    }
}

/// Two buttons stacked vertically. Returns their ids and whether each was clicked.
fn two_buttons(ui: &mut egui::Ui) -> ([Id; 2], [bool; 2]) {
    let a = ui.button("A");
    let b = ui.button("B");
    ([a.id, b.id], [a.clicked(), b.clicked()])
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

const DOWN: Action = Action::Navigate(Direction::Down);
const UP: Action = Action::Navigate(Direction::Up);

#[test]
fn first_navigation_focuses_first_widget() {
    let mut h = Harness::new();
    let (ids, _) = h.pass(vec![], &[], two_buttons);
    assert_eq!(h.focused(), None);
    h.pass(vec![], &[DOWN], two_buttons);
    assert_eq!(h.focused(), Some(ids[0]));
}

#[test]
fn first_navigation_up_focuses_last_widget() {
    let mut h = Harness::new();
    let (ids, _) = h.pass(vec![], &[], two_buttons);
    h.pass(vec![], &[UP], two_buttons);
    assert_eq!(h.focused(), Some(ids[1]));
}

#[test]
fn navigates_and_activates() {
    let mut h = Harness::new();
    let (ids, _) = h.pass(vec![], &[DOWN], two_buttons);
    h.pass(vec![], &[DOWN], two_buttons);
    assert_eq!(h.focused(), Some(ids[1]));
    let (_, clicked) = h.pass(vec![], &[Action::Activate], two_buttons);
    assert_eq!(clicked, [false, true]);
    assert_eq!(h.injector.modality(), InputModality::Directional);
}

#[test]
fn first_keyboard_arrow_focuses_without_moving() {
    let mut h = Harness::new();
    let (ids, _) = h.pass(vec![], &[], two_buttons);
    h.pass(vec![key(Key::ArrowDown)], &[], two_buttons);
    assert_eq!(h.focused(), Some(ids[0]));
}

#[test]
fn back_keeps_focus() {
    let mut h = Harness::new();
    let (ids, _) = h.pass(vec![], &[DOWN], two_buttons);
    h.pass(vec![], &[Action::Back], two_buttons);
    assert!(h.injector.back_pressed());
    assert_eq!(h.focused(), Some(ids[0]));
    h.pass(vec![], &[], two_buttons);
    assert!(!h.injector.back_pressed());
}

#[test]
fn app_actions_are_reported_for_one_pass() {
    let mut h = Harness::new();
    let app = [
        Action::Menu,
        Action::View,
        Action::PreviousTab,
        Action::NextTab,
    ];
    let (ids, _) = h.pass(vec![], &[DOWN], two_buttons);
    for action in app {
        h.pass(vec![], &[action], two_buttons);
        assert!(h.injector.pressed(action), "{action:?}");
        assert!(app.iter().all(|a| *a == action || !h.injector.pressed(*a)));
        assert_eq!(
            h.focused(),
            Some(ids[0]),
            "{action:?} leaves the focus alone"
        );
        h.pass(vec![], &[], two_buttons);
        assert!(!h.injector.pressed(action), "{action:?} lasts one pass");
    }
    assert!(
        !h.injector.pressed(DOWN),
        "applied by egui-pad, not reported"
    );
}

fn alt(key: Key, repeat: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat,
        modifiers: Modifiers::ALT,
    }
}

#[test]
fn alt_arrows_switch_tabs_and_keep_the_focus() {
    let mut h = Harness::new();
    let (ids, _) = h.pass(vec![], &[DOWN], two_buttons);
    h.pass(vec![alt(Key::ArrowRight, false)], &[], two_buttons);
    assert!(h.injector.pressed(Action::NextTab));
    h.pass(vec![alt(Key::ArrowLeft, false)], &[], two_buttons);
    assert!(h.injector.pressed(Action::PreviousTab));
    h.pass(vec![alt(Key::ArrowRight, true)], &[], two_buttons);
    assert!(
        !h.injector.pressed(Action::NextTab),
        "holding does not repeat tabs"
    );
    h.idle(two_buttons);
    assert_eq!(h.focused(), Some(ids[0]));
}

#[test]
fn escape_and_alt_letters_are_the_gamepad_buttons() {
    let mut h = Harness::new();
    let (ids, _) = h.pass(vec![], &[DOWN], two_buttons);
    h.pass(vec![key(Key::Escape)], &[], two_buttons);
    assert!(h.injector.pressed(Action::Back), "Escape is B");
    h.pass(vec![shift(Key::Escape)], &[], two_buttons);
    assert!(h.injector.pressed(Action::Back), "Shift + Escape is X");
    h.pass(vec![alt(Key::M, false)], &[], two_buttons);
    assert!(h.injector.pressed(Action::Menu));
    h.pass(vec![alt(Key::V, false)], &[], two_buttons);
    assert!(h.injector.pressed(Action::View));
    h.idle(two_buttons);
    assert_eq!(h.focused(), Some(ids[0]), "the focus stays");

    // Editing a field: Escape stops editing only, Shift + Escape also
    // goes back in the app.
    let mut text = String::new();
    focus_field(&mut h, &mut text);
    h.pass(vec![key(Key::Enter)], &[], |ui| {
        button_and_field(ui, &mut text)
    });
    assert!(h.injector.is_editing_text());
    h.pass(vec![key(Key::Escape)], &[], |ui| {
        button_and_field(ui, &mut text)
    });
    assert!(!h.injector.is_editing_text());
    assert!(!h.injector.pressed(Action::Back));
    h.pass(vec![key(Key::Enter)], &[], |ui| {
        button_and_field(ui, &mut text)
    });
    assert!(h.injector.is_editing_text());
    h.pass(vec![shift(Key::Escape)], &[], |ui| {
        button_and_field(ui, &mut text)
    });
    assert!(!h.injector.is_editing_text());
    assert!(h.injector.pressed(Action::Back));
}

fn shift(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::SHIFT,
    }
}

fn release(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn holding_escape_is_x_where_configured() {
    let mut h = Harness::with_config(InjectorConfig {
        escape_hold: Some(Duration::from_millis(500)),
        ..Default::default()
    });
    h.pass(vec![], &[DOWN], two_buttons);

    // A short press: Back, once released.
    h.pass(vec![key(Key::Escape)], &[], two_buttons);
    assert!(!h.injector.pressed(Action::Back), "not yet");
    h.pass(vec![release(Key::Escape)], &[], two_buttons);
    assert!(h.injector.pressed(Action::Back));
    assert_eq!(h.injector.escape_actions(), [Action::Back]);

    // Held: X after half a second (30 passes), and nothing on release.
    h.pass(vec![key(Key::Escape)], &[], two_buttons);
    let mut when = None;
    for pass in 0..40 {
        h.pass(vec![], &[], two_buttons);
        if h.injector.escape_actions() == [Action::CloseAll] {
            assert!(h.injector.pressed(Action::Back), "the app's Back");
            when.get_or_insert(pass);
        }
    }
    assert!(
        when.is_some_and(|pass| (28..32).contains(&pass)),
        "{when:?}"
    );
    h.pass(vec![release(Key::Escape)], &[], two_buttons);
    assert!(!h.injector.pressed(Action::Back));
    assert!(h.injector.escape_actions().is_empty());

    // Shift + Escape is X at once, as everywhere.
    h.pass(vec![shift(Key::Escape)], &[], two_buttons);
    assert!(h.injector.pressed(Action::Back));
}

#[test]
fn alt_arrows_scroll() {
    let mut h = Harness::new();
    h.pass(vec![], &[DOWN], long_list);
    let before = h.idle(long_list);
    h.pass(vec![alt(Key::ArrowDown, false)], &[], long_list);
    h.pass(vec![alt(Key::ArrowDown, true)], &[], long_list);
    let after = h.idle(long_list);
    assert!(after > before, "offset {before} -> {after}");
}

#[test]
fn alt_arrows_move_by_word_while_editing() {
    let mut h = Harness::new();
    let mut value = String::from("one two");
    focus_field(&mut h, &mut value);
    h.pass(vec![], &[Action::Activate], |ui| {
        button_and_field(ui, &mut value)
    });
    h.pass(vec![alt(Key::ArrowRight, false)], &[], |ui| {
        button_and_field(ui, &mut value)
    });
    assert!(
        !h.injector.pressed(Action::NextTab),
        "the field gets the keys"
    );
    assert!(h.injector.is_editing_text());
}

#[test]
fn shift_turns_scrolling_sideways() {
    let keys = KeyMap::default();
    let alt_shift = Modifiers::ALT | Modifiers::SHIFT;
    let right = Action::Scroll(Direction::Right);
    assert_eq!(keys.action_for(Key::ArrowRight, alt_shift), Some(right));
    assert_eq!(
        keys.action_for(Key::ArrowRight, Modifiers::ALT),
        Some(Action::NextTab)
    );
    let ctrl_alt = Modifiers::ALT | Modifiers::CTRL;
    assert_eq!(
        keys.action_for(Key::ArrowRight, ctrl_alt),
        None,
        "exact modifiers"
    );
}

#[test]
fn shortcuts_can_be_rebound() {
    let mut keys = KeyMap::default();
    keys.bindings
        .push((KeyBinding::new(Modifiers::NONE, Key::F1), Action::Menu));
    let mut h = Harness::with_config(InjectorConfig {
        keys,
        ..Default::default()
    });
    h.pass(vec![], &[DOWN], two_buttons);
    h.pass(vec![key(Key::F1)], &[], two_buttons);
    assert!(h.injector.pressed(Action::Menu));
    h.pass(vec![alt(Key::ArrowRight, false)], &[], two_buttons);
    assert!(h.injector.pressed(Action::NextTab), "defaults still there");
}

#[test]
fn pointer_input_switches_modality() {
    let mut h = Harness::new();
    h.pass(vec![], &[DOWN], two_buttons);
    assert_eq!(h.injector.modality(), InputModality::Directional);
    let click = Event::PointerButton {
        pos: Pos2::new(5.0, 5.0),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    };
    h.pass(vec![click], &[], two_buttons);
    assert_eq!(h.injector.modality(), InputModality::Pointer);
}

#[test]
fn always_policy_focuses_first_widget_without_input() {
    let mut h = Harness::always();
    let (ids, _) = h.pass(vec![], &[], two_buttons);
    assert_eq!(h.focused(), Some(ids[0]));
    assert_eq!(h.injector.modality(), InputModality::Directional);
}

#[test]
fn always_policy_does_not_steal_focus_from_pointer_users() {
    let mut h = Harness::always();
    h.pass(vec![], &[], two_buttons);
    let click_nothing = |pressed| Event::PointerButton {
        pos: Pos2::new(390.0, 290.0),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.pass(vec![click_nothing(true)], &[], two_buttons);
    h.pass(vec![click_nothing(false)], &[], two_buttons);
    h.idle(two_buttons);
    assert_eq!(h.injector.modality(), InputModality::Pointer);
    assert_eq!(h.focused(), None);
}

/// Two screens with two buttons each, under distinct id scopes.
fn screen(ui: &mut egui::Ui, name: &str) -> [Id; 2] {
    ui.push_id(name, |ui| [ui.button("1").id, ui.button("2").id])
        .inner
}

#[test]
fn focus_returns_to_previous_screen() {
    let mut h = Harness::always();
    let a = h.pass(vec![], &[], |ui| screen(ui, "a"));
    h.pass(vec![], &[DOWN], |ui| screen(ui, "a"));
    assert_eq!(h.focused(), Some(a[1]));

    // Open screen b: the focus lands on its first widget.
    let b = h.idle(|ui| screen(ui, "b"));
    assert_eq!(h.focused(), Some(b[0]));

    // Back to a: the focus returns where it was, not to the top.
    h.idle(|ui| screen(ui, "a"));
    assert_eq!(h.focused(), Some(a[1]));
}

#[test]
fn focus_is_not_restored_to_a_label_that_reuses_an_id() {
    // Without `push_id`, the label of screen b gets the automatic id the
    // button of screen a had.
    let mut h = Harness::always();
    let a = h.idle(|ui| ui.button("a").id);
    assert_eq!(h.focused(), Some(a));

    let [label, button] = h.idle(|ui| [ui.label("b").id, ui.button("b").id]);
    assert_eq!(label, a, "the test needs the ids to collide");
    assert_eq!(h.focused(), Some(button));
}

#[test]
fn restore_on_input_policy_waits_for_navigation() {
    let mut h = Harness::new();
    let a = h.pass(vec![], &[DOWN], |ui| screen(ui, "a"));
    h.pass(vec![], &[DOWN], |ui| screen(ui, "a"));
    h.idle(|ui| screen(ui, "b"));
    assert_eq!(h.focused(), None);

    h.idle(|ui| screen(ui, "a"));
    assert_eq!(h.focused(), None);
    h.pass(vec![], &[DOWN], |ui| screen(ui, "a"));
    assert_eq!(h.focused(), Some(a[1]), "restored, and not moved further");
}

/// A button that opens a modal with an OK button that closes it.
struct ModalScreen {
    open: bool,
    opener: Option<Id>,
    ok: Option<Id>,
}

impl ModalScreen {
    fn ui(&mut self, ui: &mut egui::Ui) {
        let _ = ui.button("Before");
        let opener = ui.button("Open");
        self.opener = Some(opener.id);
        if opener.clicked() {
            self.open = true;
        }
        if self.open {
            Modal::new(Id::unique("dialog")).show(ui.ctx(), |ui| {
                let ok = ui.button("OK");
                self.ok = Some(ok.id);
                if ok.clicked() {
                    self.open = false;
                }
            });
        }
    }
}

#[test]
fn focus_moves_into_modal_and_back() {
    let mut h = Harness::always();
    let mut s = ModalScreen {
        open: false,
        opener: None,
        ok: None,
    };
    h.pass(vec![], &[], |ui| s.ui(ui));
    h.pass(vec![], &[DOWN], |ui| s.ui(ui));
    assert_eq!(h.focused(), s.opener);

    h.pass(vec![], &[Action::Activate], |ui| s.ui(ui));
    assert!(s.open);
    h.idle(|ui| s.ui(ui));
    assert_eq!(h.focused(), s.ok, "focus is inside the dialog");

    h.pass(vec![], &[Action::Activate], |ui| s.ui(ui));
    assert!(!s.open);
    h.idle(|ui| s.ui(ui));
    assert_eq!(h.focused(), s.opener, "focus is back on the opener");
}

#[test]
fn gamepad_leaves_a_text_field_sideways() {
    // A single-line field lets Up/Down through but keeps Left/Right for
    // its cursor.
    let mut h = Harness::new();
    let mut text = String::from("hello");
    let mut ui_fn = |ui: &mut egui::Ui| {
        ui.horizontal(|ui| {
            let field = ui.text_edit_singleline(&mut text).id;
            let button = ui.button("Next to it").id;
            [field, button]
        })
        .inner
    };
    let ids = h.pass(vec![], &[DOWN], &mut ui_fn);
    h.idle(&mut ui_fn);
    assert_eq!(h.focused(), Some(ids[0]));
    assert!(h.ctx.text_edit_focused());

    h.pass(vec![], &[Action::Navigate(Direction::Right)], &mut ui_fn);
    h.idle(&mut ui_fn);
    assert_eq!(h.focused(), Some(ids[1]));
}

#[test]
fn gamepad_leaves_a_drag_value_without_changing_it() {
    let mut h = Harness::new();
    let mut value = 70.0_f32;
    let mut ui_fn = |ui: &mut egui::Ui| {
        let a = ui.button("Above").id;
        let drag = ui.add(egui::DragValue::new(&mut value)).id;
        let b = ui.button("Below").id;
        [a, drag, b]
    };
    let ids = h.pass(vec![], &[DOWN], &mut ui_fn);
    h.pass(vec![], &[DOWN], &mut ui_fn);
    h.idle(&mut ui_fn);
    assert_eq!(h.focused(), Some(ids[1]));
    assert!(
        h.ctx.text_edit_focused(),
        "DragValue edits as text on focus"
    );

    h.pass(vec![], &[DOWN], &mut ui_fn);
    h.idle(&mut ui_fn);
    assert_eq!(h.focused(), Some(ids[2]));
    h.pass(vec![], &[UP], &mut ui_fn);
    h.pass(vec![], &[UP], &mut ui_fn);
    h.idle(&mut ui_fn);
    assert_eq!(h.focused(), Some(ids[0]));
    assert_eq!(value, 70.0);
}

#[test]
fn gamepad_still_adjusts_a_slider() {
    let mut h = Harness::new();
    let mut value = 50.0_f32;
    let seen = std::cell::Cell::new(value);
    let mut ui_fn = |ui: &mut egui::Ui| {
        let id = ui
            .add(egui::Slider::new(&mut value, 0.0..=100.0).show_value(false))
            .id;
        seen.set(value);
        id
    };
    let slider = h.pass(vec![], &[DOWN], &mut ui_fn);
    assert_eq!(h.focused(), Some(slider));
    let right = Action::Navigate(Direction::Right);
    h.pass(vec![], &[right], &mut ui_fn);
    h.idle(&mut ui_fn);
    assert_eq!(seen.get(), 50.0, "not before Activate");
    h.pass(vec![], &[Action::Activate], &mut ui_fn);
    h.pass(vec![], &[right], &mut ui_fn);
    h.idle(&mut ui_fn);
    assert!(seen.get() > 50.0, "value is {}", seen.get());
    assert_eq!(h.focused(), Some(slider));
}

#[test]
fn focused_widget_shows_its_tooltip() {
    let mut h = Harness::new();
    let mut ui_fn = |ui: &mut egui::Ui| {
        let a = ui.button("A").on_hover_text("Tip A");
        let b = ui.button("B").on_hover_text("Tip B");
        (a.id, b.id, a.is_tooltip_open(), b.is_tooltip_open())
    };
    // Long enough to pass egui's tooltip delay (0.5 s), at 60 passes a
    // second.
    let rest = |h: &mut Harness, ui_fn: &mut dyn FnMut(&mut egui::Ui) -> (Id, Id, bool, bool)| {
        for _ in 0..45 {
            h.pass(vec![], &[], &mut *ui_fn);
        }
        h.pass(vec![], &[], ui_fn)
    };
    h.pass(vec![], &[DOWN], &mut ui_fn);
    let (a, _, open_a, _) = rest(&mut h, &mut ui_fn);
    assert_eq!(h.focused(), Some(a));
    assert!(open_a, "the focused widget's tooltip");

    h.pass(vec![], &[DOWN], &mut ui_fn);
    let (_, b, open_a, open_b) = rest(&mut h, &mut ui_fn);
    assert_eq!(h.focused(), Some(b));
    assert!(!open_a && open_b, "it follows the focus");

    // The mouse moves elsewhere: its hover wins until the focus moves.
    h.pass(
        vec![Event::PointerMoved(Pos2::new(390.0, 290.0))],
        &[],
        &mut ui_fn,
    );
    let (_, _, open_a, open_b) = rest(&mut h, &mut ui_fn);
    assert!(!open_a && !open_b, "the mouse rests on nothing");
}

/// A button above a text field. Returns their ids.
fn button_and_field(ui: &mut egui::Ui, text: &mut String) -> [Id; 2] {
    let button = ui.button("Button").id;
    let field = ui.text_edit_singleline(text).id;
    [button, field]
}

fn text(s: &str) -> Event {
    Event::Text(s.to_owned())
}

/// Focuses the field of [`button_and_field`] with the gamepad.
fn focus_field(h: &mut Harness, text: &mut String) -> [Id; 2] {
    let ids = h.pass(vec![], &[DOWN], |ui| button_and_field(ui, text));
    h.pass(vec![], &[DOWN], |ui| button_and_field(ui, text));
    h.idle(|ui| button_and_field(ui, text));
    assert_eq!(h.focused(), Some(ids[1]));
    ids
}

#[test]
fn focused_field_is_not_edited_until_activated() {
    let mut h = Harness::new();
    let mut value = String::from("hello");
    let ids = focus_field(&mut h, &mut value);
    assert!(!h.injector.is_editing_text());
    assert!(!h.wants_text_input, "no cursor, no on-screen keyboard");

    h.pass(vec![], &[Action::Activate], |ui| {
        button_and_field(ui, &mut value)
    });
    h.idle(|ui| button_and_field(ui, &mut value));
    assert!(h.injector.is_editing_text());
    assert!(h.wants_text_input, "editing asks for text input");
    assert_eq!(h.focused(), Some(ids[1]));

    h.pass(vec![text("!")], &[], |ui| button_and_field(ui, &mut value));
    assert!(value.contains('!'), "typed into the field: {value:?}");

    // B closes the editing, keeps the focus, and is not a Back for the app.
    h.pass(vec![], &[Action::Back], |ui| {
        button_and_field(ui, &mut value)
    });
    assert!(!h.injector.back_pressed());
    h.idle(|ui| button_and_field(ui, &mut value));
    assert!(!h.injector.is_editing_text());
    assert!(!h.wants_text_input);
    assert_eq!(h.focused(), Some(ids[1]));

    // Now B is a Back for the app again, and Up leaves the field.
    h.pass(vec![], &[Action::Back], |ui| {
        button_and_field(ui, &mut value)
    });
    assert!(h.injector.back_pressed());
    h.pass(vec![], &[UP], |ui| button_and_field(ui, &mut value));
    h.idle(|ui| button_and_field(ui, &mut value));
    assert_eq!(h.focused(), Some(ids[0]));
}

#[test]
fn focused_field_is_highlighted_before_and_while_editing() {
    let mut h = Harness::new();
    let mut value = String::from("hello");
    let rect = |ui: &mut egui::Ui, value: &mut String| {
        let _ = ui.button("Button");
        ui.text_edit_singleline(value).rect
    };
    let field = h.idle(|ui| rect(ui, &mut value));
    assert!(!h.outlined_as_focused(field), "no highlight without focus");

    focus_field(&mut h, &mut value);
    h.idle(|ui| rect(ui, &mut value));
    assert!(!h.injector.is_editing_text());
    assert!(
        h.outlined_as_focused(field),
        "highlighted while only focused"
    );

    let cursor = |h: &Harness| h.ctx.global_style().visuals.text_cursor.stroke;
    assert_eq!(
        cursor(&h),
        Stroke::NONE,
        "no text cursor while only focused"
    );

    h.pass(vec![], &[Action::Activate], |ui| rect(ui, &mut value));
    h.idle(|ui| rect(ui, &mut value));
    assert!(h.injector.is_editing_text());
    assert!(
        h.outlined_as_focused(field),
        "still highlighted while editing"
    );
    assert_eq!(
        cursor(&h),
        Context::default().global_style().visuals.text_cursor.stroke
    );
}

/// Whether field `id` currently shows a selection (not just a cursor).
fn has_selection(h: &Harness, id: Id) -> bool {
    egui::text_edit::TextEditState::load(&h.ctx, id)
        .and_then(|s| s.cursor.char_range())
        .is_some_and(|r| r.primary != r.secondary)
}

#[test]
fn next_and_previous_do_not_select_the_text_of_a_drag_value() {
    for action in [Action::Next, Action::Previous] {
        let mut h = Harness::new();
        let mut value = 70.0_f32;
        let mut ui_fn = |ui: &mut egui::Ui| ui.add(egui::DragValue::new(&mut value)).id;
        h.pass(vec![], &[], &mut ui_fn);
        let id = h.pass(vec![], &[action], &mut ui_fn);
        for _ in 0..4 {
            h.pass(vec![], &[], &mut ui_fn);
            assert!(!has_selection(&h, id), "{action:?}: text selected");
        }
        assert_eq!(h.focused(), Some(id));
    }
}

#[test]
fn activate_confirms_editing_and_keeps_focus() {
    let mut h = Harness::always();
    let mut value = String::new();
    let ids = focus_field(&mut h, &mut value);
    h.pass(vec![], &[Action::Activate], |ui| {
        button_and_field(ui, &mut value)
    });
    assert!(h.injector.is_editing_text());
    h.pass(vec![], &[Action::Activate], |ui| {
        button_and_field(ui, &mut value)
    });
    h.idle(|ui| button_and_field(ui, &mut value));
    assert!(!h.injector.is_editing_text());
    assert_eq!(h.focused(), Some(ids[1]));
}

#[test]
fn keyboard_navigates_through_a_field_and_edits_with_enter() {
    let mut h = Harness::new();
    let mut value = String::from("abc");
    let mut ui_fn = |ui: &mut egui::Ui| {
        ui.horizontal(|ui| {
            let field = ui.text_edit_singleline(&mut value).id;
            let button = ui.button("Next to it").id;
            [field, button]
        })
        .inner
    };
    let ids = h.pass(vec![key(Key::ArrowDown)], &[], &mut ui_fn);
    h.idle(&mut ui_fn);
    assert_eq!(h.focused(), Some(ids[0]));
    assert!(!h.wants_text_input);

    // Enter edits; now Right moves the text cursor, not the focus.
    h.pass(vec![key(Key::Enter)], &[], &mut ui_fn);
    h.idle(&mut ui_fn);
    assert!(h.injector.is_editing_text());
    h.pass(vec![key(Key::ArrowRight)], &[], &mut ui_fn);
    h.idle(&mut ui_fn);
    assert_eq!(h.focused(), Some(ids[0]));

    // Escape stops editing and keeps the focus; then Right moves it.
    h.pass(vec![key(Key::Escape)], &[], &mut ui_fn);
    h.idle(&mut ui_fn);
    assert!(!h.injector.is_editing_text());
    assert_eq!(h.focused(), Some(ids[0]));
    h.pass(vec![key(Key::ArrowRight)], &[], &mut ui_fn);
    h.idle(&mut ui_fn);
    assert_eq!(h.focused(), Some(ids[1]));
}

#[test]
fn typing_on_a_focused_field_starts_editing() {
    let mut h = Harness::new();
    let mut value = String::new();
    focus_field(&mut h, &mut value);
    h.pass(vec![text("x")], &[], |ui| button_and_field(ui, &mut value));
    assert!(h.injector.is_editing_text());
    assert_eq!(value, "x");
}

#[test]
fn clicking_a_field_edits_at_once() {
    let mut h = Harness::new();
    let mut value = String::new();
    let field = h.idle(|ui| ui.text_edit_singleline(&mut value).rect);
    let pos = field.center();
    let pointer = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.pass(vec![Event::PointerMoved(pos)], &[], |ui| {
        ui.text_edit_singleline(&mut value)
    });
    h.pass(vec![pointer(true)], &[], |ui| {
        ui.text_edit_singleline(&mut value)
    });
    h.pass(vec![pointer(false)], &[], |ui| {
        ui.text_edit_singleline(&mut value)
    });
    h.idle(|ui| ui.text_edit_singleline(&mut value));
    assert!(h.ctx.text_edit_focused());
    assert!(h.injector.is_editing_text());
    assert!(h.wants_text_input);
}

fn long_list(ui: &mut egui::Ui) -> f32 {
    ScrollArea::vertical()
        .max_height(100.0)
        .show(ui, |ui| {
            for i in 0..40 {
                let _ = ui.button(format!("Item {i}"));
            }
        })
        .state
        .clamped_offset()
        .y
}

/// Moves the focus 16 items down a 40-item list in a 100 px tall
/// scroll area and returns the final vertical scroll offset.
fn scroll_offset_after_navigating(config: InjectorConfig) -> f32 {
    let mut h = Harness::with_config(config);
    for _ in 0..16 {
        h.pass(vec![], &[DOWN], long_list);
    }
    h.pass(vec![], &[], long_list)
}

#[test]
fn scrolls_focused_widget_into_view() {
    let offset = scroll_offset_after_navigating(InjectorConfig::default());
    assert!(offset > 0.0, "scroll offset is {offset}");
}

#[test]
fn without_scroll_to_focus_egui_does_not_scroll() {
    let offset = scroll_offset_after_navigating(InjectorConfig {
        scroll_to_focus: false,
        ..Default::default()
    });
    assert_eq!(offset, 0.0);
}

#[test]
fn scroll_action_scrolls_area_of_focused_widget() {
    let mut h = Harness::new();
    h.pass(vec![], &[DOWN], long_list);
    let focused = h.focused();
    let before = h.idle(long_list);
    h.pass(vec![], &[Action::Scroll(Direction::Down)], long_list);
    let after = h.idle(long_list);
    assert!(after > before, "offset {before} -> {after}");
    assert_eq!(h.focused(), focused, "scrolling does not move the focus");

    h.pass(vec![], &[Action::Scroll(Direction::Up)], long_list);
    let back = h.idle(long_list);
    assert!(back < after, "offset {after} -> {back}");
}
