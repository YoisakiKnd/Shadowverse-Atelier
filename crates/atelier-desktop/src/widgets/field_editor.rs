use crate::{theme::*, views::card_editor::CardEditor};
use atelier_core::cards::{CropEdit, SlotKind};
use atelier_master::battle_field::Coordinates;
use eframe::egui::{self, pos2, vec2, Rect, Sense, Ui, Vec2};

fn edit(before: Coordinates, after: Coordinates) -> Option<CropEdit> {
    let states: Vec<_> = (0..3)
        .filter(|i| before[4 * i..4 * i + 4] != after[4 * i..4 * i + 4])
        .collect();
    (!states.is_empty()).then_some(CropEdit {
        before,
        after,
        states: Some(states),
        compatible: None,
    })
}
fn window(state: usize) -> [f32; 4] {
    if state == 2 {
        [0.012, 0.348, 0.974, 0.594]
    } else {
        [0.065, 0.075, 0.868, 0.86]
    }
}
fn viewport(uv: &[f32], state: usize) -> Rect {
    let [left, bottom, w, h] = window(state);
    Rect::from_min_size(
        pos2(uv[2] + uv[0] * left, 1. - uv[3] - uv[1] * (bottom + h)),
        vec2(uv[0] * w, uv[1] * h),
    )
}
fn adjust(uv: &mut [f32], state: usize, pan: Vec2, scale: f32) {
    let [left, bottom, w, h] = window(state);
    let height = if uv[0] > 0. {
        uv[1] * scale / uv[0]
    } else {
        scale
    };
    uv[2] -= pan.x * uv[0] * w + (scale - uv[0]) * (left + w / 2.);
    uv[3] += pan.y * uv[1] * h - (height - uv[1]) * (bottom + h / 2.);
    uv[0] = scale;
    uv[1] = height;
}
fn label(group: u32) -> String {
    if group == 0 {
        "基础卡面".into()
    } else {
        format!("异画 {group}")
    }
}

pub fn show(ui: &mut Ui, editor: &mut CardEditor) {
    if editor.data.card.typ != 1 {
        return;
    }
    ui.add_space(12.);
    let mut reset = false;
    split_row(
        ui,
        38.,
        |ui| {
            ui.heading("随从战场取景");
            egui::ComboBox::from_id_salt("field-choice")
                .selected_text(label(editor.field_group))
                .show_ui(ui, |ui| {
                    for &group in editor.data.fields.keys() {
                        ui.selectable_value(&mut editor.field_group, group, label(group));
                    }
                });
            ui.weak("拖动卡面调整位置");
        },
        |ui| {
            reset = pill_button(ui, "恢复默认取景").clicked();
        },
    );
    let group = editor.field_group;
    let Some(field) = editor.data.fields.get(&group) else {
        return;
    };
    let &(before, defaults) = match field {
        Ok(v) => v,
        Err(e) => {
            ui.weak(e);
            return;
        }
    };
    let pending = if group == 0 {
        editor.draft.field.as_ref()
    } else {
        editor.draft.variant_fields.get(&group)
    };
    let mut value = pending.map_or(before, |e| e.after);
    ui.columns(3, |cols| {
        for (state, col) in cols.iter_mut().enumerate() {
            card_frame(col).show(col, |ui| {
                ui.strong(["进化前", "进化后", "超进化"][state]);
                let size = ui.available_width().min(286.);
                ui.set_width(ui.available_width());
                let (rect, response) = ui
                    .vertical_centered(|ui| {
                        ui.allocate_exact_size(Vec2::splat(size), Sense::drag())
                    })
                    .inner;
                ui.painter()
                    .rect_filled(rect, 5, ui.visuals().extreme_bg_color);
                let face = editor.data.slots.iter().position(|s| {
                    s.kind == SlotKind::Face
                        && s.variant == group
                        && s.state == u8::from(state != 0)
                });
                let uv = &mut value[state * 4..state * 4 + 4];
                let mut scale = uv[0];
                ui.spacing_mut().slider_width = (size - 116.).max(65.);
                let changed = toolbar_row(ui, CONTROL_H, |ui| {
                    ui.add_enabled(
                        face.is_some(),
                        egui::Slider::new(&mut scale, 0.1..=1.5)
                            .clamping(egui::SliderClamping::Edits)
                            .step_by(0.001)
                            .text("范围"),
                    )
                    .changed()
                });
                let Some(index) = face else {
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "无对应卡面",
                        egui::FontId::proportional(15.),
                        ui.visuals().weak_text_color(),
                    );
                    return;
                };
                if response.dragged() || changed {
                    adjust(uv, state, response.drag_delta() / size, scale);
                }
                response.on_hover_cursor(egui::CursorIcon::Grab);
                let source = viewport(uv, state);
                let visible = source.intersect(Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)));
                if visible.is_positive() {
                    let target =
                        egui::emath::RectTransform::from_to(source, rect).transform_rect(visible);
                    ui.painter().image(
                        editor.texture(index).id(),
                        target,
                        visible,
                        egui::Color32::WHITE,
                    );
                }
            });
        }
    });
    if reset {
        value = defaults;
    }
    let patch = edit(before, value);
    if group == 0 {
        editor.draft.field = patch;
    } else if let Some(patch) = patch {
        editor.draft.variant_fields.insert(group, patch);
    } else {
        editor.draft.variant_fields.remove(&group);
    }
}

#[test]
fn independent_states_centered_zoom_and_reset() {
    let before = [1., 1., 0., 0., 1., 1., 0., 0., 1., 1., 0., 0.];
    let mut after = before;
    for state in 0..3 {
        let uv = &mut after[state * 4..state * 4 + 4];
        let center = viewport(uv, state).center();
        adjust(uv, state, Vec2::ZERO, 0.5);
        assert!(viewport(uv, state).center().distance(center) < 1e-5);
        adjust(uv, state, vec2(0.2, -0.1), 0.5);
        assert!(viewport(uv, state).center().x < center.x);
    }
    let patch = edit(before, after).unwrap();
    assert_eq!(patch.after, after);
    assert_eq!(patch.states.unwrap(), [0, 1, 2]);
    after[..8].copy_from_slice(&before[..8]);
    assert_eq!(edit(before, after).unwrap().states.unwrap(), [2]);
    assert!(edit(before, before).is_none());
}
