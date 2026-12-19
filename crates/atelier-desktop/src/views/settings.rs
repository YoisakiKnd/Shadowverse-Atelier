use crate::{
    app::{AtelierApp, Dialog},
    motion::segmented_control,
    theme::*,
    worker::{Picker, WorkerCommand},
};
use atelier_core::{packs::PackAction, profiles::ServerMode};
use eframe::egui::{self, Ui};

const LABEL_W: f32 = 80.;

fn path_row(ui: &mut Ui, label: &str, path: &mut String) -> bool {
    toolbar_row(ui, CONTROL_H, |ui| {
        fixed_label(ui, LABEL_W, label);
        let width = ui.available_width() - pill_width(ui, "选择目录") - ui.spacing().item_spacing.x;
        styled_text_edit(ui, path, width, "请选择目录");
        pill_button(ui, "选择目录").clicked()
    })
}

impl AtelierApp {
    pub fn server_switch(&mut self, ui: &mut Ui) {
        let displayed = match &self.confirmation {
            Some((_, WorkerCommand::SwitchServer(server))) => *server,
            _ => self.state.server,
        };
        let mut selected = usize::from(displayed == ServerMode::Global);
        let servers = [ServerMode::Cn, ServerMode::Global];
        if segmented_control(ui, &mut selected, &servers.map(|s| s.label())).changed() {
            let server = servers[selected];
            self.confirm(
                format!(
                    "切换至{}并重新读取独立配置？未保存的路径将被丢弃。",
                    server.label()
                ),
                WorkerCommand::SwitchServer(server),
            );
        }
    }
    pub fn settings(&mut self, ui: &mut Ui) {
        ui.heading("设置");
        toolbar_row(ui, CONTROL_H, |ui| {
            fixed_label(ui, LABEL_W, "当前服务器");
            self.server_switch(ui);
        });
        toolbar_row(ui, CONTROL_H, |ui| {
            fixed_label(ui, LABEL_W, "数据目录");
            ui.add(egui::Label::new(&self.state.data_dir).truncate())
                .on_hover_text(&self.state.data_dir);
        });
        if path_row(ui, "游戏路径", &mut self.game) {
            self.submit(WorkerCommand::Pick(Picker::Game));
        }
        if path_row(ui, "备份路径", &mut self.backup) {
            self.submit(WorkerCommand::Pick(Picker::Backup));
        }
        ui.weak("选择游戏安装目录或 Persistent 文件夹。更换备份路径时，保存会迁移原有备份。");
        let loaded = self.state.connected
            && self.game == self.state.game
            && self.backup == self.state.backup;
        card_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.strong("更改管理");
            if !loaded {
                ui.weak("请先保存并读取游戏，再管理当前服务器的更改。");
            }
            toolbar_row(ui, CONTROL_H, |ui| {
                ui.checkbox(&mut self.scope.cards, "卡牌");
                ui.checkbox(&mut self.scope.stages, "背景");
                ui.checkbox(&mut self.scope.homes, "主界面");
            });
            let scope = self.scope;
            ui.add_enabled_ui(
                loaded && (scope.cards || scope.stages || scope.homes),
                |ui| {
                    toolbar_row(ui, CONTROL_H, |ui| {
                        if pill_button(ui, "导出所有更改").clicked() {
                            self.submit(WorkerCommand::Pick(Picker::Export));
                        }
                        if pill_button(ui, "导入配置文件").clicked() {
                            self.submit(WorkerCommand::Pick(Picker::Import));
                        }
                        if danger_pill_button(ui, "一键还原所有更改").clicked() {
                            let groups = [
                                (scope.cards, "卡牌"),
                                (scope.stages, "背景"),
                                (scope.homes, "主界面"),
                            ]
                            .into_iter()
                            .filter_map(|(yes, name)| yes.then_some(name))
                            .collect::<Vec<_>>()
                            .join("、");
                            self.confirm(
                                format!(
                                    "还原{}的{groups}？将用原始备份覆盖所选更改，请先关闭游戏。",
                                    self.state.server.label()
                                ),
                                self.transfer(PackAction::Restore, None),
                            );
                        }
                    });
                },
            );
            if let Some((percent, label)) = &self.progress {
                ui.add(
                    egui::ProgressBar::new(*percent / 100.)
                        .fill(accent(ui))
                        .text(format!("{percent:.0}%  {label}")),
                );
            }
        });
        toolbar_row(ui, CONTROL_H, |ui| {
            if pill_button(ui, "使用指南").clicked() {
                self.dialogs.push(Dialog::Guide);
            }
            if pill_button(ui, "导出错误日志").clicked() {
                self.open_diagnostics();
            }
            ui.add_enabled_ui(loaded, |ui| {
                if pill_button(ui, "恢复更新后的文本与取景").clicked() {
                    if self.state.recovery.pending.is_empty() {
                        self.submit(WorkerCommand::ReplayMaster {
                            force: false,
                            migrate: true,
                        });
                    } else {
                        self.confirm_force();
                    }
                }
            });
        });
        action_row_right(ui, |ui| {
            if primary_pill_button(ui, "保存并读取游戏").clicked() {
                let game = self.game.trim();
                self.submit(WorkerCommand::SaveSettings {
                    game_path: (!game.is_empty()).then(|| game.into()),
                    backup_path: self.backup.trim().into(),
                });
            }
            if danger_pill_button(ui, "取消").clicked() {
                self.dialogs.pop();
            }
        });
    }
}
