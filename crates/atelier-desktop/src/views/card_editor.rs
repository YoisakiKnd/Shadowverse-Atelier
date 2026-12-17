use super::library::{JOBS, RARITIES};
use crate::{
    theme::*,
    widgets::{
        self,
        crop_canvas::CropCanvas,
        field_editor,
        foil_modal::{self, FoilModal},
        voice_panel::{self, VoicePanel},
    },
    worker::*,
};
use atelier_core::{
    cards::{CardApplyRequest, ImageEdit, SlotKind},
    foil::FoilAction,
};
use eframe::egui::{self, vec2, RichText, TextureHandle, Ui};
use std::collections::BTreeMap;

pub struct Textures {
    current: TextureHandle,
    pub original: TextureHandle,
    pub mask: Option<TextureHandle>,
    pending: Option<TextureHandle>,
}
enum Modal {
    Crop(CropCanvas),
    Foil(FoilModal),
    Rename(String),
    Discard,
}
#[derive(Default)]
pub struct CardEditor {
    pub data: OpenedCard,
    pub textures: BTreeMap<usize, Textures>,
    pub draft: CardApplyRequest,
    pub field_group: u32,
    pub voices: VoicePanel,
    modal: Option<Modal>,
    pub leave: bool,
}
fn upload(ctx: &egui::Context, img: DecodedImage) -> TextureHandle {
    ctx.load_texture("slot", img, egui::TextureOptions::LINEAR)
}
impl CardEditor {
    pub fn new(ctx: &egui::Context, mut data: OpenedCard) -> Self {
        let textures = std::mem::take(&mut data.images)
            .into_iter()
            .map(|(i, s)| {
                (
                    i,
                    Textures {
                        current: upload(ctx, s.current),
                        original: upload(ctx, s.original),
                        mask: s.mask.map(|img| upload(ctx, img)),
                        pending: None,
                    },
                )
            })
            .collect();
        Self {
            data,
            textures,
            ..Default::default()
        }
    }
    pub fn texture(&self, index: usize) -> &TextureHandle {
        let t = &self.textures[&index];
        t.pending.as_ref().unwrap_or(&t.current)
    }
    pub fn receive(&mut self, ctx: &egui::Context, result: CardOutput) {
        match result {
            CardOutput::Source {
                image,
                preview,
                aligned,
            } => {
                if let Some(Modal::Crop(c)) = &mut self.modal {
                    c.set(image, upload(ctx, preview), aligned);
                }
            }
            CardOutput::Cropped { index, png, image } => {
                self.draft.images.insert(
                    self.data.slots[index].asset.clone(),
                    ImageEdit {
                        png,
                        donor_asset: None,
                    },
                );
                self.textures.get_mut(&index).unwrap().pending = Some(upload(ctx, image));
                self.modal = None;
            }
            CardOutput::Voices(clips) => {
                for (i, bytes) in clips {
                    if let Some(key) = self.data.slots[i].media_key {
                        self.draft.voices.insert(key, bytes);
                        self.voices.reset(i);
                    }
                }
            }
            CardOutput::Playing(i, wave, duration) => self.voices.play(ctx, i, wave, duration),
            CardOutput::Renamed(name) => {
                self.data.card.name = name;
                self.modal = None;
            }
            _ => unreachable!("app handles navigation and commits"),
        }
    }
    pub fn back(&mut self) {
        if self.counts().iter().sum::<usize>() == 0 {
            self.leave = true;
        } else {
            self.modal = Some(Modal::Discard);
        }
    }
    fn counts(&self) -> [usize; 4] {
        let d = &self.draft;
        [
            d.images.len(),
            d.foils.len(),
            d.voices.len(),
            d.variant_fields.len() + usize::from(d.field.is_some()),
        ]
    }
    pub fn clear(&mut self) {
        self.draft = Default::default();
        self.voices = Default::default();
        for t in self.textures.values_mut() {
            t.pending = None;
        }
    }
    fn actions(&mut self, ui: &mut Ui, cmd: &mut Option<WorkerCommand>) {
        let card = &self.data.card;
        ui.label(RichText::new(&card.name).strong().size(40.));
        let job = JOBS.get(card.job as usize).copied().unwrap_or("未知职业");
        let rarity = RARITIES
            .get(card.rar.saturating_sub(1) as usize)
            .copied()
            .unwrap_or("未知稀有度");
        ui.weak(format!(
            "#{}   /   {job}   /   {rarity}   /   {}",
            card.id, card.pack
        ));
        ui.horizontal_wrapped(|ui| {
            if pill_button(ui, "修改卡名").clicked() {
                self.modal = Some(Modal::Rename(card.name.clone()));
            }
            if pill_button(ui, "导出单卡配置")
                .on_hover_text("仅包含已写入游戏的更改")
                .clicked()
            {
                *cmd = Some(WorkerCommand::Pick(Picker::CardExport(card.id)));
            }
            if primary_pill_button(ui, "跨服导入").clicked() {
                *cmd = Some(WorkerCommand::CrossServerImportCard(card.id));
            }
        });
    }
    fn slots(&mut self, ui: &mut Ui) {
        ui.add_space(14.);
        ui.heading("卡面、分层、横幅与纹章");
        if self.textures.is_empty() {
            ui.weak("尚未下载这张卡的图片资源。");
        }
        let cols = (ui.available_width() / 225.).floor().clamp(3., 6.) as usize;
        for row in self
            .textures
            .keys()
            .copied()
            .collect::<Vec<_>>()
            .chunks(cols)
        {
            ui.columns(cols, |columns| {
                for (&i, col) in row.iter().zip(columns) {
                    let mut modal = None;
                    let s = &self.data.slots[i];
                    let (w, h) = s.size.unwrap();
                    card_frame(col)
                        .inner_margin(12)
                        .fill(col.visuals().window_fill)
                        .show(col, |ui| {
                            let (rect, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 166.),
                                egui::Sense::click(),
                            );
                            if matches!(s.kind, SlotKind::Layer(_)) {
                                widgets::checker(ui, rect);
                            } else {
                                ui.painter()
                                    .rect_filled(rect, 7, ui.visuals().faint_bg_color);
                            }
                            egui::Image::new(self.texture(i))
                                .paint_at(ui, widgets::fit(rect, widgets::aspect(s)));
                            if response.hovered() {
                                ui.painter().rect_stroke(
                                    rect,
                                    7,
                                    (2., accent(ui)),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            let title = ui.add(
                                egui::Label::new(RichText::new(&s.label).strong())
                                    .truncate()
                                    .sense(egui::Sense::click()),
                            );
                            if response
                                .union(title)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                modal = Some(Modal::Crop(CropCanvas::new(self, i)));
                            }
                            ui.horizontal_wrapped(|ui| {
                                ui.weak(format!("{w} × {h}"));
                                if self.draft.images.contains_key(&s.asset) {
                                    badge(ui, "待写入");
                                }
                            });
                            if s.has_foil {
                                let pending = self.draft.foils.get(&s.art);
                                if pill_button(ui, "闪卡特效").clicked() {
                                    modal = Some(Modal::Foil(FoilModal {
                                        index: i,
                                        choice: pending.cloned().unwrap_or(FoilAction::Original),
                                    }));
                                }
                                if let Some(action) = pending {
                                    badge(ui, &foil_modal::label(action));
                                }
                            }
                        });
                    if modal.is_some() {
                        self.modal = modal;
                    }
                }
            });
        }
    }
    pub fn show(&mut self, ui: &mut Ui, busy: bool) -> Option<WorkerCommand> {
        let mut cmd = None;
        if busy {
            ui.disable();
        }
        egui::TopBottomPanel::bottom("apply-card")
            .frame(
                egui::Frame::new()
                    .fill(ui.visuals().window_fill)
                    .inner_margin(14)
                    .stroke(ui.visuals().window_stroke),
            )
            .show_inside(ui, |ui| {
                let [images, foils, voices, fields] = self.counts();
                let total = images + foils + voices + fields;
                ui.horizontal_wrapped(|ui| {
                    badge(ui, &format!("待写入 {total}"));
                    ui.label(format!(
                        "图像 {images}   闪卡 {foils}   语音 {voices}   取景 {fields}"
                    ));
                    ui.add_enabled_ui(total > 0, |ui| {
                        if pill_button(ui, "清空待写入").clicked() {
                            self.clear();
                            cmd = Some(WorkerCommand::StopVoice);
                        }
                        if primary_pill_button(ui, "应用并写入游戏").clicked() {
                            cmd = Some(WorkerCommand::ApplyCardEdits {
                                card_id: self.data.card.id,
                                request: Box::new(self.draft.clone()),
                            });
                        }
                    });
                });
            });
        egui::ScrollArea::vertical()
            .id_salt(("editor", self.data.card.id))
            .show(ui, |ui| {
                egui::Frame::new().inner_margin(18).show(ui, |ui| {
                    self.actions(ui, &mut cmd);
                    self.slots(ui);
                    field_editor::show(ui, self);
                    voice_panel::show(ui, self, &mut cmd);
                });
            });
        cmd
    }
    pub fn modal(&mut self, ctx: &egui::Context, busy: bool) -> Option<WorkerCommand> {
        let mut modal = self.modal.take()?;
        let mut close = false;
        let mut cmd = None;
        let width: f32 = if matches!(modal, Modal::Crop(_)) {
            890.
        } else {
            480.
        };
        let response = egui::Modal::new(egui::Id::new("editor-modal"))
            .frame(modal_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(width.min(ctx.content_rect().width() - 90.));
                if busy {
                    ui.spinner();
                    ui.disable();
                }
                egui::ScrollArea::vertical()
                    .max_height(ctx.content_rect().height() - 115.)
                    .show(ui, |ui| match &mut modal {
                        Modal::Crop(c) => cmd = c.show(ui, self, &mut close),
                        Modal::Foil(f) => f.show(ui, self, &mut close),
                        Modal::Rename(value) => {
                            let card_id = self.data.card.id;
                            ui.heading("修改卡名");
                            ui.weak(format!("原名  {}", self.data.original_name));
                            ui.add(egui::TextEdit::singleline(value).desired_width(f32::INFINITY));
                            let valid = valid_name(value);
                            if !valid {
                                ui.colored_label(
                                    DANGER,
                                    "请输入 1–60 个字符，不能含 <>『』 或控制字符。",
                                );
                            }
                            if card_id == 10734120 {
                                ui.label("会同步修改超进化召唤物及相关说明。");
                            }
                            ui.weak("改名将立即备份并写入游戏，重启游戏后生效。");
                            ui.horizontal(|ui| {
                                if pill_button(ui, "取消").clicked() {
                                    close = true;
                                }
                                let restore = pill_button(ui, "恢复原名").clicked();
                                if restore
                                    || ui
                                        .add_enabled_ui(valid, |ui| {
                                            primary_pill_button(ui, "备份并写入")
                                        })
                                        .inner
                                        .clicked()
                                {
                                    cmd = Some(WorkerCommand::RenameCard {
                                        card_id,
                                        name: value.clone(),
                                        restore,
                                    });
                                }
                            });
                        }
                        Modal::Discard => {
                            ui.heading("放弃本卡待写入的更改？");
                            ui.horizontal(|ui| {
                                if pill_button(ui, "继续编辑").clicked() {
                                    close = true;
                                }
                                if danger_pill_button(ui, "放弃并返回").clicked() {
                                    self.leave = true;
                                    close = true;
                                }
                            });
                        }
                    });
            });
        if !close && (busy || !response.should_close()) {
            self.modal = Some(modal);
        }
        cmd
    }
}
#[cfg(test)]
mod tests;

fn valid_name(s: &str) -> bool {
    !s.trim().is_empty()
        && s.chars().count() <= 60
        && !s.chars().any(|c| c.is_control() || "<>『』".contains(c))
}
