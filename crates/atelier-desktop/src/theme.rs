use eframe::egui::{
    self, vec2, Button, Color32, CornerRadius, FontId, Frame, Margin, Response, RichText, Stroke,
    TextStyle, Ui, Visuals,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
pub const DANGER: Color32 = rgb(0xc93642);

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let dark = mode == ThemeMode::Dark;
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let color = |light, dark_hex| rgb(if dark { dark_hex } else { light });
    let blue = color(0x244aff, 0x4c6fff);
    let text = color(0x101319, 0xf5f7ff);
    let border = color(0xd5dbe5, 0x2d3648);
    v.panel_fill = color(0xffffff, 0x12161f);
    v.window_fill = color(0xffffff, 0x1a202d);
    v.window_stroke = Stroke::new(1_f32, border);
    v.window_corner_radius = CornerRadius::same(14);
    v.faint_bg_color = color(0xfafbfd, 0x1a202d);
    v.extreme_bg_color = color(0xeef1f6, 0x232c3b);
    v.text_edit_bg_color = Some(v.panel_fill);
    v.weak_text_color = Some(color(0x596174, 0xb9c4da));
    v.hyperlink_color = blue;
    v.selection.bg_fill = blue;
    v.selection.stroke = Stroke::new(1_f32, Color32::WHITE);
    for (w, fill, edge) in [
        (&mut v.widgets.noninteractive, v.window_fill, border),
        (
            &mut v.widgets.inactive,
            v.window_fill,
            color(0xc6cbd3, 0x39455e),
        ),
        (&mut v.widgets.hovered, color(0xeff2ff, 0x263457), blue),
        (&mut v.widgets.active, color(0xdfe6ff, 0x314478), blue),
        (&mut v.widgets.open, v.extreme_bg_color, blue),
    ] {
        w.weak_bg_fill = fill;
        w.bg_fill = fill;
        w.bg_stroke = Stroke::new(1_f32, edge);
        w.fg_stroke = Stroke::new(1.5_f32, text);
        w.corner_radius = CornerRadius::same(8);
        w.expansion = 0.;
    }
    let theme = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(theme);
    ctx.style_mut_of(theme, |s| {
        s.visuals = v;
        s.spacing.item_spacing = vec2(10., 10.);
        s.spacing.button_padding = vec2(16., 7.);
        s.spacing.interact_size.y = 30.;
        s.spacing.window_margin = Margin::same(22);
        for (style, size) in [
            (TextStyle::Body, 15.),
            (TextStyle::Button, 15.),
            (TextStyle::Heading, 24.),
        ] {
            s.text_styles.insert(style, FontId::proportional(size));
        }
    });
}

pub fn accent(ui: &Ui) -> Color32 {
    ui.visuals().selection.bg_fill
}
fn pill(ui: &mut Ui, label: &str, fill: Option<Color32>) -> Response {
    let text = RichText::new(label).strong();
    let button = if let Some(bg) = fill {
        Button::new(text.color(Color32::WHITE))
            .fill(bg)
            .stroke(Stroke::NONE)
    } else {
        Button::new(text)
    };
    ui.add(
        button
            .min_size(vec2(64., 36.))
            .corner_radius(CornerRadius::same(18)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}
pub fn pill_button(ui: &mut Ui, label: &str) -> Response {
    pill(ui, label, None)
}
pub fn primary_pill_button(ui: &mut Ui, label: &str) -> Response {
    pill(ui, label, Some(accent(ui)))
}
pub fn danger_pill_button(ui: &mut Ui, label: &str) -> Response {
    pill(ui, label, Some(DANGER))
}
pub fn card_frame(ui: &Ui) -> Frame {
    Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().window_stroke)
        .corner_radius(10)
        .inner_margin(16)
}
pub fn modal_frame(ctx: &egui::Context) -> Frame {
    Frame::window(&ctx.style()).corner_radius(14)
}
pub fn badge(ui: &mut Ui, label: &str) {
    Frame::new()
        .corner_radius(18)
        .inner_margin(Margin::symmetric(12, 5))
        .fill(ui.visuals().widgets.hovered.bg_fill)
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .size(14.)
                    .color(if ui.visuals().dark_mode {
                        rgb(0xb7c8ff)
                    } else {
                        accent(ui)
                    }),
            );
        });
}

#[test]
fn gallery_and_studio_palettes() {
    let ctx = egui::Context::default();
    for (mode, bg, accent) in [
        (ThemeMode::Light, 0xffffff, 0x244aff),
        (ThemeMode::Dark, 0x12161f, 0x4c6fff),
    ] {
        apply_theme(&ctx, mode);
        let style = ctx.style();
        assert_eq!(style.visuals.panel_fill, rgb(bg));
        assert_eq!(style.visuals.selection.bg_fill, rgb(accent));
        assert_eq!(style.visuals.widgets.hovered.bg_stroke.color, rgb(accent));
    }
}
