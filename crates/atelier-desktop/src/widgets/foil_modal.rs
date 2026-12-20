use crate::{theme::*, views::card_editor::CardEditor};
use atelier_core::foil::FoilAction;
use eframe::egui::{self, vec2, Ui};

pub fn label(action: &FoilAction) -> String {
    match action {
        FoilAction::Current => "当前闪卡".into(),
        FoilAction::Original => "原版闪卡".into(),
        FoilAction::Common => "通用闪卡 · 花瓣金尘".into(),
        FoilAction::CommonFrost => "通用闪卡 · 冰霜气泡".into(),
        FoilAction::CommonSilk => "通用闪卡 · 流光丝绸".into(),
        FoilAction::DonorArt(art) => format!("移植 · {art}"),
    }
}
pub struct FoilModal {
    pub index: usize,
    pub choice: FoilAction,
}
impl FoilModal {
    pub fn show(&mut self, ui: &mut Ui, editor: &mut CardEditor, close: &mut bool) {
        let s = &editor.data.slots[self.index];
        ui.heading(format!("闪卡特效 · {}", s.label));
        ui.vertical_centered(|ui| {
            let h = (ui.ctx().content_rect().height() * 0.4).min(320.);
            let width = h * 848. / 1024.;
            let (frame, _) =
                ui.allocate_exact_size(vec2(width + 20., h + 20.), egui::Sense::hover());
            ui.painter().rect(
                frame,
                10,
                ui.visuals().faint_bg_color,
                ui.visuals().window_stroke,
                egui::StrokeKind::Inside,
            );
            egui::Image::new(editor.texture(self.index))
                .corner_radius(6)
                .paint_at(ui, frame.shrink(10.));
            egui::ComboBox::from_id_salt("foil")
                .width((width + 20.).max(260.))
                .truncate()
                .selected_text(label(&self.choice))
                .show_ui(ui, |ui| {
                    for action in [
                        FoilAction::Original,
                        FoilAction::Common,
                        FoilAction::CommonFrost,
                        FoilAction::CommonSilk,
                    ] {
                        let text = label(&action);
                        ui.selectable_value(&mut self.choice, action, text);
                    }
                    for donor in editor
                        .data
                        .slots
                        .iter()
                        .filter(|d| d.has_foil && d.art != s.art)
                    {
                        ui.selectable_value(
                            &mut self.choice,
                            FoilAction::DonorArt(donor.art.clone()),
                            format!("{} · {}", donor.label, donor.art),
                        );
                    }
                });
        });
        action_row_right(ui, |ui| {
            let confirm = primary_pill_button(ui, "确定").clicked();
            if pill_button(ui, "取消").clicked() {
                *close = true;
            }
            if pill_button(ui, "恢复原版").clicked() {
                self.choice = FoilAction::Original;
            }
            if confirm {
                editor
                    .draft
                    .foils
                    .insert(s.art.clone(), self.choice.clone());
                *close = true;
            }
        });
    }
}
