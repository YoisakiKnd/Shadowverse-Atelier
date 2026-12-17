use crate::{theme::*, views::card_editor::CardEditor, worker::WorkerCommand};
use eframe::egui::{self, vec2, Sense, Ui};
use std::{collections::BTreeMap, time::Duration};

#[derive(Default)]
pub struct VoicePanel {
    waves: BTreeMap<usize, Vec<f32>>,
    playing: Option<(usize, f64)>,
}
impl VoicePanel {
    pub fn play(&mut self, ctx: &egui::Context, index: usize, wave: Vec<f32>, duration: f64) {
        self.waves.insert(index, wave);
        self.playing = Some((index, ctx.input(|i| i.time) + duration));
        ctx.request_repaint_after(Duration::from_secs_f64(duration));
    }
    pub fn reset(&mut self, index: usize) {
        self.waves.remove(&index);
    }
    pub fn stop(&mut self) {
        self.playing = None;
    }
    fn wave(&self, ui: &mut Ui, index: usize) {
        let width = (ui.available_width() - 340.).clamp(80., 380.);
        let (rect, _) = ui.allocate_exact_size(vec2(width, 40.), Sense::hover());
        ui.painter()
            .rect_filled(rect, 7, ui.visuals().extreme_bg_color);
        let center = rect.center();
        if let Some(wave) = self.waves.get(&index) {
            for (i, &level) in wave.iter().enumerate() {
                let start =
                    rect.left_center() + vec2((i as f32 + 0.5) * width / wave.len() as f32, 0.);
                let dy = vec2(0., (level * 18.).max(0.8));
                ui.painter()
                    .line_segment([start - dy, start + dy], (1.5, accent(ui)));
            }
        } else {
            ui.painter().text(
                center,
                egui::Align2::CENTER_CENTER,
                "试听加载波形",
                egui::FontId::proportional(12.),
                ui.visuals().weak_text_color(),
            );
        }
    }
}
pub fn show(ui: &mut Ui, editor: &mut CardEditor, cmd: &mut Option<WorkerCommand>) {
    if !editor.data.slots.iter().any(|s| s.media_key.is_some()) {
        return;
    }
    let card_id = editor.data.card.id;
    ui.add_space(12.);
    ui.horizontal(|ui| {
        ui.heading("动作语音");
        if editor.data.card.variants {
            egui::ComboBox::from_id_salt("voice-sync")
                .selected_text("一键同步异画语音")
                .show_ui(ui, |ui| {
                    for f in editor
                        .data
                        .faces
                        .iter()
                        .filter(|f| f.variant > 0 && f.state == 0)
                    {
                        if ui
                            .selectable_label(false, format!("异画 {}", f.variant))
                            .clicked()
                        {
                            *cmd = Some(WorkerCommand::LoadVariantVoicePlan {
                                card_id,
                                group: f.variant,
                            });
                        }
                    }
                });
        }
    });
    let voices = &mut editor.voices;
    if voices
        .playing
        .is_some_and(|(_, until)| ui.input(|i| i.time) >= until)
    {
        voices.stop();
        if cmd.is_none() && ui.is_enabled() {
            *cmd = Some(WorkerCommand::StopVoice);
        }
    }
    if matches!(
        cmd,
        Some(WorkerCommand::LoadVariantVoicePlan { .. } | WorkerCommand::ApplyCardEdits { .. })
    ) {
        voices.stop();
    }
    for (slot_index, s) in editor.data.slots.iter().enumerate() {
        let Some(key) = s.media_key else { continue };
        let pending = editor.draft.voices.get(&key);
        ui.horizontal_wrapped(|ui| {
            ui.add_sized([160., 36.], egui::Label::new(&s.label).wrap());
            if pending.is_some() {
                badge(ui, "待写入");
            }
            voices.wave(ui, slot_index);
            let playing = voices.playing.is_some_and(|(n, _)| n == slot_index);
            if pill_button(ui, if playing { "停止" } else { "试听" }).clicked() {
                voices.stop();
                *cmd = Some(if playing {
                    WorkerCommand::StopVoice
                } else {
                    WorkerCommand::DecodeVoicePreview {
                        card_id,
                        slot_index,
                        pending_wem: pending.cloned(),
                    }
                });
            }
            if pill_button(ui, "替换音频").clicked() {
                voices.stop();
                *cmd = Some(WorkerCommand::PickAudio {
                    card_id,
                    slot_index,
                });
            }
            if pill_button(ui, "恢复原语音").clicked() {
                voices.stop();
                *cmd = Some(WorkerCommand::RestoreVoice {
                    card_id,
                    slot_index,
                });
            }
        });
        ui.separator();
    }
}
