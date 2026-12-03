use egui::{
    TextEdit,
    theme::{DefaultStyle, StyleProvider},
    widget_style::{StyleArgs, TextEditStyle, WidgetState},
};

use crate::EguiPad;

/// Styles text fields so that editing is a visible state, as on a TV.
///
/// A field that is not being edited, focused or not, has the background of
/// a button: it is just something to select. Only while it is being edited
/// does it get the theme's text-field background. Every colour comes from
/// the current [`egui::Visuals`]; everything but the background is egui's
/// default text-field style.
///
/// Read-only fields, and fields with their own
/// [`TextEdit::background_color`], are left as they are.
pub(crate) struct TvTextFields;

impl StyleProvider<TextEditStyle> for TvTextFields {
    fn style(&mut self, args: &StyleArgs<'_>) -> TextEditStyle {
        let mut style: TextEditStyle = DefaultStyle.style(args);
        if args.has_class(&TextEdit::CLASS_READ_ONLY) {
            return style;
        }
        let (enabled, editing) = EguiPad::text_field_state(args.ctx);
        if !enabled {
            return style;
        }

        let visuals = &args.style.visuals;
        let fill = match args.state {
            // Only the focused field (or one being pressed) is active, and
            // only a focused field can be the one being edited.
            WidgetState::Active if editing => visuals.text_edit_bg_color(),
            WidgetState::Noninteractive => return style,
            WidgetState::Hovered => visuals.widgets.hovered.weak_bg_fill,
            WidgetState::Inactive | WidgetState::Active => {
                visuals.widgets.inactive.weak_bg_fill
            }
        };
        style.atom_layout.frame.fill = fill;
        style
    }
}
