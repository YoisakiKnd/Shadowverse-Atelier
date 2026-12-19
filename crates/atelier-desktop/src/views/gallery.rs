//! Shared, virtualized cover grid. Only visible tiles enter the worker's bounded queue.
use crate::{
    app::AtelierApp,
    motion::{zoom_uv, TileMotion},
    theme::*,
    worker::*,
};
use eframe::egui::{self, vec2, Align2, Color32, FontId, Rect, Sense, TextureHandle, Ui};
use std::collections::{HashSet, VecDeque};

#[derive(Default)]
pub struct CoverCache {
    epoch: u64,
    pending: HashSet<CoverKey>,
    entries: VecDeque<(CoverKey, Option<TextureHandle>)>,
}
impl CoverCache {
    pub fn clear(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.entries.clear();
        self.pending.clear();
    }
    pub fn receive(
        &mut self,
        ctx: &egui::Context,
        epoch: u64,
        key: CoverKey,
        pixels: Option<DecodedImage>,
    ) {
        if self.epoch != epoch || !self.pending.remove(&key) {
            return;
        }
        let tex = pixels
            .map(|img| ctx.load_texture(format!("{key:?}"), img, egui::TextureOptions::LINEAR));
        self.entries.push_front((key, tex));
        self.entries.truncate(48);
    }
    pub fn paint(&mut self, ui: &Ui, worker: &Worker, key: CoverKey, r: Rect, hover: f32) {
        ui.painter()
            .rect_filled(r, 9, ui.visuals().extreme_bg_color);
        if let Some(index) = self.entries.iter().position(|(k, _)| *k == key) {
            let item = self.entries.remove(index).unwrap();
            if let Some(tex) = &item.1 {
                let size = tex.size_vec2();
                let scale = (r.width() / size.x).max(r.height() / size.y);
                let uv = Rect::from_center_size(egui::pos2(0.5, 0.5), r.size() / (size * scale));
                egui::Image::new(tex)
                    .uv(zoom_uv(uv, hover))
                    .corner_radius(9)
                    .paint_at(ui, r);
            } else {
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    "暂无静态封面",
                    FontId::proportional(14.),
                    ui.visuals().weak_text_color(),
                );
            }
            self.entries.push_front(item);
        } else if !self.pending.contains(&key) {
            let cmd = match key {
                CoverKey::Stage(id) => WorkerCommand::LoadStageCover(id),
                CoverKey::Home(id, original) => WorkerCommand::LoadHomeCover { id, original },
            };
            if worker.try_image(self.epoch, cmd) {
                self.pending.insert(key);
            }
        }
    }
}

#[test]
fn cover_cache_rejects_stale_results_and_bounds_entries() {
    let ctx = egui::Context::default();
    let mut cache = CoverCache::default();
    let key = CoverKey::Stage(4);
    cache.clear();
    cache.pending.insert(key);
    cache.receive(&ctx, 0, key, None);
    assert!(cache.entries.is_empty() && cache.pending.contains(&key));
    for id in 1..=60 {
        let key = CoverKey::Home(id, true);
        cache.pending.insert(key);
        cache.receive(&ctx, 1, key, None);
    }
    assert_eq!(cache.entries.len(), 48);
    assert_eq!(cache.entries.front().unwrap().0, CoverKey::Home(60, true));
}

pub struct Tile {
    pub key: CoverKey,
    pub name: String,
    pub available: bool,
    pub modified: bool,
    pub voice: bool,
}

pub fn grid(
    ui: &mut Ui,
    worker: &Worker,
    cache: &mut CoverCache,
    tiles: &[Tile],
    selected: Option<u32>,
    salt: &'static str,
) -> Option<u32> {
    let mut clicked = None;
    let home = matches!(tiles.first()?.key, CoverKey::Home(..));
    let width = ui.available_width() - 16.;
    let columns = ((width / 221.) as usize).clamp(1, 4);
    let gap = 16.;
    let w = (width + gap) / columns as f32 - gap;
    let h = w * if home { 268. / 440. } else { 9. / 16. };
    let row = h + if home { 69. } else { 46. };
    ui.spacing_mut().item_spacing = vec2(gap, gap);
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink([false; 2])
        .show_rows(ui, row, tiles.len().div_ceil(columns), |ui, rows| {
            for i in rows {
                toolbar_row(ui, row, |ui| {
                    for tile in tiles.iter().skip(i * columns).take(columns) {
                        let id = match tile.key {
                            CoverKey::Stage(id) | CoverKey::Home(id, _) => id,
                        };
                        let (r, response) = ui.allocate_exact_size(
                            vec2(w, row),
                            if tile.available {
                                Sense::click()
                            } else {
                                Sense::hover()
                            },
                        );
                        let motion = TileMotion::paint(ui, r, &response, 12, selected == Some(id));
                        let r = motion.rect;
                        let p = ui.painter();
                        let cover = Rect::from_min_size(r.min, vec2(w, h)).shrink(3.);
                        cache.paint(ui, worker, tile.key, cover, motion.t);
                        let text = ui.visuals().text_color();
                        let bottom = r.left_bottom();
                        p.with_clip_rect(r.shrink(10.)).text(
                            bottom + vec2(14., if home { -46. } else { -23. }),
                            Align2::LEFT_CENTER,
                            &tile.name,
                            FontId::proportional(17.),
                            text,
                        );
                        if home {
                            let label = if tile.available {
                                "已下载"
                            } else {
                                "未下载"
                            };
                            for (i, badge) in [Some(label), tile.voice.then_some("含语音")]
                                .into_iter()
                                .flatten()
                                .enumerate()
                            {
                                let b = Rect::from_min_size(
                                    bottom + vec2(12. + i as f32 * 70., -31.),
                                    vec2(62., 23.),
                                );
                                p.rect_filled(b, 12, ui.visuals().extreme_bg_color);
                                p.text(
                                    b.center(),
                                    Align2::CENTER_CENTER,
                                    badge,
                                    FontId::proportional(13.),
                                    text,
                                );
                            }
                        }
                        if tile.modified {
                            let b = Rect::from_min_size(r.min + vec2(12., 12.), vec2(68., 26.));
                            p.rect_filled(b, 13, accent(ui));
                            p.text(
                                b.center(),
                                Align2::CENTER_CENTER,
                                "已修改",
                                FontId::proportional(13.),
                                Color32::WHITE,
                            );
                        }
                        if !tile.available {
                            p.rect_filled(r, 12, ui.visuals().panel_fill.gamma_multiply(0.48));
                            response.on_hover_text("请先在游戏内下载此主界面");
                        } else if response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(&tile.name)
                            .clicked()
                        {
                            clicked = Some(id);
                        }
                    }
                });
            }
        });
    clicked
}

pub fn apply_bar(ui: &mut Ui, title: &str, enabled: bool, busy: bool) -> bool {
    egui::TopBottomPanel::bottom("workshop-actions")
        .exact_height(62.)
        .show_inside(ui, |ui| {
            let mut clicked = false;
            split_row(
                ui,
                ui.available_height(),
                |ui| {
                    if busy {
                        ui.spinner();
                        ui.label("正在处理，请稍候…");
                    } else {
                        ui.weak("写入前请先关闭游戏，工坊会备份原始资源。");
                    }
                },
                |ui| {
                    clicked = ui
                        .add_enabled_ui(enabled && !busy, |ui| primary_pill_button(ui, title))
                        .inner
                        .clicked();
                },
            );
            clicked
        })
        .inner
}

impl AtelierApp {
    pub fn workshop_header(
        &mut self,
        ui: &mut Ui,
        name: &str,
        restore: &str,
        available: bool,
        reset: WorkerCommand,
        cross: WorkerCommand,
    ) {
        let width = ui.available_width()
            - pill_width(ui, restore)
            - pill_width(ui, "跨服导入")
            - 2. * ui.spacing().item_spacing.x;
        split_row(
            ui,
            44.,
            |ui| {
                row_label(ui, width, name, 32.);
            },
            |ui| {
                if primary_pill_button(ui, "跨服导入").clicked() {
                    self.confirm(
                        format!(
                            "将{}已写入的「{name}」导入另一服？待写入内容不会传输。请先关闭两服游戏。",
                            self.state.server.label()
                        ),
                        cross,
                    );
                }
                if ui
                    .add_enabled_ui(available, |ui| pill_button(ui, restore))
                    .inner
                    .clicked()
                {
                    self.confirm(
                        format!("确认还原「{name}」的原始资源？请先关闭游戏。"),
                        reset,
                    );
                }
            },
        );
    }
}
