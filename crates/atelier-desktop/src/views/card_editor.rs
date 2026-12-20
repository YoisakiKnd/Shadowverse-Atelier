use super::library::{JOBS, RARITIES};
use crate::{
    motion::{zoom_uv, ModalTransition, TileMotion},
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
    packs::{PackAction, PackScope},
};
use eframe::egui::{self, vec2, TextureHandle, Ui};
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
    pub fn transfer(&self, action: PackAction, path: Option<std::path::PathBuf>) -> WorkerCommand {
        WorkerCommand::TransferPack {
            action,
            path,
            single_card: Some(self.data.card.id),
            scope: PackScope {
                cards: true,
                ..Default::default()
            },
        }
    }
    fn actions(
        &mut self,
        ui: &mut Ui,
        cmd: &mut Option<WorkerCommand>,
        server: atelier_core::profiles::ServerMode,
    ) {
        let card = &self.data.card;
        let clean = self.counts() == [0; 4];
        let name_width =
            ui.available_width() - pill_width(ui, "修改卡名") - ui.spacing().item_spacing.x;
        split_row(
            ui,
            48.,
            |ui| {
                row_label(ui, name_width, &card.name, 34.);
            },
            |ui| {
                if pill_button(ui, "修改卡名").clicked() {
                    self.modal = Some(Modal::Rename(card.name.clone()));
                }
            },
        );
        let job = JOBS.get(card.job as usize).copied().unwrap_or("未知职业");
        let rarity = RARITIES
            .get(card.rar.saturating_sub(1) as usize)
            .copied()
            .unwrap_or("未知稀有度");
        ui.weak(format!(
            "#{}   /   {job}   /   {rarity}   /   {}",
            card.id, card.pack
        ));
        toolbar_row(ui, CONTROL_H, |ui| {
            if pill_button(ui, "导出单卡配置")
                .on_hover_text("仅包含已写入游戏的更改")
                .clicked()
            {
                *cmd = Some(WorkerCommand::Pick(Picker::CardExport(card.id)));
            }
            ui.add_enabled_ui(clean, |ui| {
                if pill_button(ui, "导入单卡配置").clicked() {
                    *cmd = Some(WorkerCommand::Pick(Picker::Import));
                }
                if danger_pill_button(ui, "恢复原状").clicked() {
                    *cmd = Some(self.transfer(PackAction::Restore, None));
                }
            })
            .response
            .on_disabled_hover_text("请先写入或清空待写入更改");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_pill_button(ui, super::cross_server_label(server)).clicked() {
                    *cmd = Some(WorkerCommand::CrossServerImportCard(card.id));
                }
            });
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
            let gap = ui.spacing().item_spacing.x;
            let width = ((ui.available_width() + gap) / cols as f32 - gap).floor();
            let height = 12. * 2. + CONTROL_H * 2. + 166. + 2. * gap;
            toolbar_row(ui, height, |ui| {
                for &i in row {
                    let s = &self.data.slots[i];
                    let (w, h) = s.size.unwrap();
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
                    let response = ui.interact(
                        rect,
                        ui.make_persistent_id(("slot", i)),
                        egui::Sense::click(),
                    );
                    let tile = TileMotion::paint(ui, rect, &response, 10, false);
                    let mut content = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(tile.rect.shrink(12.))
                            .layout(egui::Layout::top_down(egui::Align::LEFT)),
                    );
                    let pending = self.draft.images.contains_key(&s.asset);
                    let label_width = content.available_width() - if pending { 76. } else { 0. };
                    split_row(
                        &mut content,
                        CONTROL_H,
                        |ui| {
                            fixed_label(ui, label_width, &s.label);
                        },
                        |ui| {
                            if pending {
                                badge(ui, "待写入");
                            }
                        },
                    );
                    let (_, preview) =
                        content.allocate_space(vec2(content.available_width(), 166.));
                    if matches!(s.kind, SlotKind::Layer(_)) {
                        widgets::checker(&content, preview);
                    } else {
                        content
                            .painter()
                            .rect_filled(preview, 7, content.visuals().faint_bg_color);
                    }
                    egui::Image::new(self.texture(i))
                        .uv(zoom_uv(
                            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                            tile.t,
                        ))
                        .paint_at(&content, widgets::fit(preview, widgets::aspect(s)));
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(&s.label)
                        .clicked()
                    {
                        self.modal = Some(Modal::Crop(CropCanvas::new(self, i)));
                    }
                    split_row(
                        &mut content,
                        CONTROL_H,
                        |ui| {
                            ui.weak(format!("{w} × {h}"));
                        },
                        |ui| {
                            if s.has_foil {
                                let pending = self.draft.foils.get(&s.art);
                                let button = pill_button(
                                    ui,
                                    if pending.is_some() {
                                        "闪卡 · 待写"
                                    } else {
                                        "闪卡特效"
                                    },
                                );
                                if button.clicked() {
                                    self.modal = Some(Modal::Foil(FoilModal {
                                        index: i,
                                        choice: pending.cloned().unwrap_or(FoilAction::Original),
                                    }));
                                }
                                if let Some(action) = pending {
                                    button.on_hover_text(foil_modal::label(action));
                                }
                            }
                        },
                    );
                }
            });
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        busy: bool,
        server: atelier_core::profiles::ServerMode,
    ) -> Option<WorkerCommand> {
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
                split_row(
                    ui,
                    CONTROL_H,
                    |ui| {
                        if busy {
                            ui.spinner();
                        }
                        badge(ui, &format!("待写入 {total}"));
                        ui.label(format!(
                            "图像 {images}   闪卡 {foils}   语音 {voices}   取景 {fields}"
                        ));
                    },
                    |ui| {
                        ui.add_enabled_ui(total > 0, |ui| {
                            if primary_pill_button(ui, "应用并写入游戏").clicked() {
                                cmd = Some(WorkerCommand::ApplyCardEdits {
                                    card_id: self.data.card.id,
                                    request: Box::new(self.draft.clone()),
                                });
                            }
                            if pill_button(ui, "清空待写入").clicked() {
                                self.clear();
                                cmd = Some(WorkerCommand::StopVoice);
                            }
                        });
                    },
                );
            });
        egui::ScrollArea::vertical()
            .id_salt(("editor", self.data.card.id))
            .show(ui, |ui| {
                page_container(ui, 1320., |ui| {
                    self.actions(ui, &mut cmd, server);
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
        let response = ModalTransition::show(ctx, egui::Id::new("editor-modal"), |ui| {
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
                        styled_text_edit(ui, value, ui.available_width(), "输入新卡名");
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
                        action_row_right(ui, |ui| {
                            let save = ui
                                .add_enabled_ui(valid, |ui| primary_pill_button(ui, "备份并写入"))
                                .inner
                                .clicked();
                            let restore = pill_button(ui, "恢复原名").clicked();
                            if pill_button(ui, "取消").clicked() {
                                close = true;
                            }
                            if restore || save {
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
                        action_row_right(ui, |ui| {
                            if danger_pill_button(ui, "放弃并返回").clicked() {
                                self.leave = true;
                                close = true;
                            }
                            if pill_button(ui, "继续编辑").clicked() {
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
pub(crate) mod tests;

fn valid_name(s: &str) -> bool {
    !s.trim().is_empty()
        && s.chars().count() <= 60
        && !s.chars().any(|c| c.is_control() || "<>『』".contains(c))
}
