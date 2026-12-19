use super::gallery::{apply_bar, grid, Tile};
use crate::{
    app::{AtelierApp, Route},
    motion::{segmented_control, toggle_switch, ModalTransition},
    theme::*,
    worker::*,
};
use atelier_core::home::HomeEntry;
use eframe::egui::{self, vec2, RichText, Sense, Ui};

#[derive(Default)]
struct Filter {
    search: String,
    downloaded: bool,
    modified: bool,
    voice: bool,
}
impl Filter {
    fn accepts(&self, item: &HomeEntry, exclude: Option<u32>) -> bool {
        let query = self.search.trim();
        exclude != Some(item.id)
            && (item.available || (!self.downloaded && exclude.is_none()))
            && (!self.voice || item.has_voice)
            && (!self.modified || item.modified)
            && (item.name.to_lowercase().contains(&query.to_lowercase())
                || item.id.to_string().contains(query))
    }
    fn search(&mut self, ui: &mut Ui) {
        styled_text_edit(ui, &mut self.search, 254., "搜索主界面名称或编号");
    }
}
#[derive(Default)]
pub struct Homes {
    pub entries: Vec<HomeEntry>,
    filter: Filter,
    sources: Filter,
    pub picker: bool,
    pub donor: Option<u32>,
    pub original: bool,
}
impl Homes {
    fn tiles(&self, target: Option<u32>) -> Vec<Tile> {
        let filter = if target.is_some() {
            &self.sources
        } else {
            &self.filter
        };
        self.entries
            .iter()
            .filter(|e| filter.accepts(e, target))
            .map(|e| Tile {
                key: CoverKey::Home(e.id, true),
                name: format!("{} · {}", e.name, e.id),
                modified: e.modified,
                available: e.available,
                voice: e.has_voice,
            })
            .collect()
    }
}
fn donor_button(
    ui: &mut Ui,
    worker: &Worker,
    cache: &mut super::gallery::CoverCache,
    src: &HomeEntry,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(340., 58.), Sense::click());
    let visuals = ui.style().interact(&response);
    ui.painter().rect(
        rect,
        14,
        visuals.bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let thumb = egui::Rect::from_min_size(rect.min + vec2(6., 5.), vec2(79., 48.));
    cache.paint(ui, worker, CoverKey::Home(src.id, true), thumb, 0.);
    ui.painter().with_clip_rect(rect.shrink(6.)).text(
        rect.left_center() + vec2(98., 0.),
        egui::Align2::LEFT_CENTER,
        format!("{} · {}  ▾", src.name, src.id),
        egui::FontId::proportional(16.),
        ui.visuals().text_color(),
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(&src.name)
        .clicked()
}

impl AtelierApp {
    pub fn homes_view(&mut self, ui: &mut Ui) {
        let f = &mut self.homes.filter;
        let Filter {
            downloaded,
            modified,
            voice,
            search,
        } = f;
        let width = (ui.available_width() * 0.26).min(254.);
        split_row(
            ui,
            44.,
            |ui| {
                ui.label(RichText::new("主界面").size(34.).strong());
                styled_text_edit(ui, search, width, "搜索主界面名称或编号");
            },
            |ui| {
                toggle_switch(ui, voice, "含语音");
                toggle_switch(ui, modified, "仅看已修改");
                toggle_switch(ui, downloaded, "仅看已下载");
            },
        );
        let tiles = self.homes.tiles(None);
        if tiles.is_empty() && !self.busy {
            ui.weak("没有符合条件的主界面。请检查筛选条件或游戏路径。");
        }
        if let Some(id) = grid(
            ui,
            &self.worker,
            &mut self.cover_cache,
            &tiles,
            None,
            "homes",
        ) {
            self.homes.donor = self
                .homes
                .entries
                .iter()
                .find(|e| e.available && e.id != id)
                .map(|e| e.id);
            self.homes.original = false;
            self.nav.visit(Route::HomeEditor(id));
        }
    }
    pub fn home_picker(&mut self, ctx: &egui::Context, target: u32) {
        let modal = ModalTransition::show(ctx, "home-donor".into(), |ui| {
            ui.set_width((ctx.content_rect().width() - 100.).min(880.));
            split_row(
                ui,
                38.,
                |ui| {
                    ui.heading("选择来源主界面");
                    self.homes.sources.search(ui);
                },
                |ui| {
                    if pill_button(ui, "关闭").clicked() {
                        self.homes.picker = false;
                    }
                },
            );
            let tiles = self.homes.tiles(Some(target));
            if tiles.is_empty() {
                ui.weak("没有符合条件的已下载来源。");
            }
            ui.set_max_height(ctx.content_rect().height() * 0.62);
            if let Some(id) = grid(
                ui,
                &self.worker,
                &mut self.cover_cache,
                &tiles,
                self.homes.donor,
                "donors",
            ) {
                self.homes.donor = Some(id);
                self.homes.picker = false;
            }
        });
        if modal.should_close() {
            self.homes.picker = false;
        }
    }
    pub fn home_editor(&mut self, ui: &mut Ui, target: u32) {
        let Some(entry) = self
            .homes
            .entries
            .iter()
            .find(|e| e.id == target && e.available)
        else {
            ui.weak("目标主界面不可用，请返回画廊。");
            return;
        };
        let (name, modified, voice) = (entry.name.clone(), entry.modified, entry.has_voice);
        self.workshop_header(
            ui,
            &name,
            "还原主界面",
            modified,
            WorkerCommand::RestoreHome(target),
            WorkerCommand::CrossServerImportHome(target),
        );
        let donor = self
            .homes
            .entries
            .iter()
            .find(|e| Some(e.id) == self.homes.donor && e.id != target && e.available);
        let apply = apply_bar(ui, "应用并写入主界面", donor.is_some(), self.busy);
        egui::ScrollArea::vertical().id_salt("home-editor").show(ui, |ui| {
            toolbar_row(ui,62.,|ui| {
                ui.strong("替换为");
                if let Some(src) = donor {
                    if donor_button(ui, &self.worker, &mut self.cover_cache, src) {
                        self.homes.sources.search.clear();
                        self.homes.picker = true;
                    }
                } else {
                    ui.weak("暂无可用来源，请先在游戏内下载其他主界面。");
                }
            });
            ui.columns(2, |cols| {
                toolbar_row(&mut cols[0],36.,|ui| {
                    ui.strong("目标封面");
                    let mut selected = usize::from(self.homes.original);
                    segmented_control(ui,&mut selected,&["当前","原始"]);
                    self.homes.original = selected == 1;
                });
                toolbar_row(&mut cols[1],36.,|ui| {
                    ui.strong("选定来源封面");
                });
                let keys = [
                    Some(CoverKey::Home(target, self.homes.original || !modified)),
                    donor.map(|d| CoverKey::Home(d.id, true)),
                ];
                for (col, key) in cols.iter_mut().zip(keys) {
                    let w = col.available_width();
                    let (rect, _) = col.allocate_exact_size(vec2(w, w * 9. / 16.), Sense::hover());
                    if let Some(key) = key {
                        self.cover_cache.paint(col, &self.worker, key, rect,0.);
                    }
                }
            });
            card_frame(ui).show(ui, |ui| {
                ui.label("写入时会内嵌来源依赖，扁平化为单个 CAB，并按目标事件重绑定点击语音与字幕台词。");
                if !voice || donor.is_some_and(|s| !s.has_voice) {
                    ui.weak("目标或来源缺少独立语音包，无法同步点击语音。");
                }
                ui.weak("仅展示静态封面，暂不支持动态 Spine 骨骼预览。请在游戏中查看实际效果。");
            });
        });
        if let Some(d) = donor.filter(|_| apply) {
            self.confirm(
                format!("确认用「{}」替换已拥有的「{name}」？请先关闭游戏。", d.name),
                WorkerCommand::ApplyHome {
                    target,
                    donor: d.id,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn searches_and_filters_also_exclude_unavailable_donors_and_target() {
        let mut item = HomeEntry {
            id: 900005,
            name: "黎明 Dawn".into(),
            modified: false,
            available: false,
            has_voice: false,
        };
        let mut filter = Filter::default();
        for term in ["黎明", "dAwN ", " 005", ""] {
            filter.search = term.into();
            assert!(filter.accepts(&item, None));
            assert!(!filter.accepts(&item, Some(1)));
        }
        filter.downloaded = true;
        assert!(!filter.accepts(&item, None));
        item.available = true;
        assert!(!filter.accepts(&item, Some(item.id)));
        assert!(filter.accepts(&item, Some(1)));
        filter.modified = true;
        assert!(!filter.accepts(&item, None));
        item.modified = true;
        assert!(filter.accepts(&item, None));
        filter.search = "未命中".into();
        assert!(!filter.accepts(&item, None));
    }
}
