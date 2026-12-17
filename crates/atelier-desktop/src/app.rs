use crate::{
    theme::*,
    views::{card_editor::CardEditor, library::Library},
    worker::*,
};
use atelier_core::packs::{PackAction, PackScope};
use eframe::egui::{self, Align, Layout, RichText};
use std::{path::PathBuf, sync::mpsc::TryRecvError};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Route {
    #[default]
    Home,
    Library,
    CardEditor(i64),
    Stages,
    Homes,
}
impl Route {
    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "影之工坊",
            Self::Library | Self::CardEditor(_) => "卡牌",
            Self::Stages => "背景",
            Self::Homes => "主界面",
        }
    }
}
#[derive(Default)]
pub struct Navigation(Vec<Route>);
impl Navigation {
    fn current(&self) -> Route {
        self.0.last().copied().unwrap_or_default()
    }
    pub fn visit(&mut self, route: Route) {
        if route == Route::Home {
            self.0.clear();
        } else if route != self.current() {
            self.0.push(route);
        }
    }
    fn back(&mut self) {
        self.0.pop();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dialog {
    Settings,
    Guide,
    Diagnostics,
    Confirm,
    Notice,
}

pub struct AtelierApp {
    worker: Worker,
    mode: ThemeMode,
    fonts: Option<bool>,
    closing: bool,
    pub state: Snapshot,
    pub ready: bool,
    pub busy: bool,
    pub nav: Navigation,
    pub library: Library,
    editor: CardEditor,
    pub covers: [Option<egui::TextureHandle>; 4],
    pub dialogs: Vec<Dialog>,
    pub confirmation: Option<(String, WorkerCommand)>,
    pub notice: (bool, String),
    pub game: String,
    pub backup: String,
    pub scope: PackScope,
    pub progress: Option<(f32, String)>,
    pub guide: String,
    pub hidden: bool,
    pub description: String,
    pub preview: String,
    pub level: &'static str,
}
impl AtelierApp {
    pub fn new(ctx: &egui::Context, data: Option<PathBuf>) -> std::io::Result<Self> {
        apply_theme(ctx, ThemeMode::Light);
        let mut app = Self {
            worker: Worker::spawn(ctx.clone(), data)?,
            mode: ThemeMode::Light,
            fonts: None,
            closing: false,
            nav: Default::default(),
            library: Default::default(),
            editor: Default::default(),
            state: Default::default(),
            ready: false,
            busy: false,
            covers: Default::default(),
            dialogs: vec![],
            confirmation: None,
            notice: Default::default(),
            game: String::new(),
            backup: String::new(),
            scope: PackScope {
                cards: true,
                stages: true,
                homes: true,
            },
            progress: None,
            guide: String::new(),
            hidden: false,
            description: String::new(),
            preview: String::new(),
            level: "INFO",
        };
        app.submit(WorkerCommand::Bootstrap);
        Ok(app)
    }
    pub fn submit(&mut self, command: WorkerCommand) {
        if self.busy {
            return;
        }
        self.busy = self.worker.commands.send(command).is_ok();
        if !self.busy {
            self.disconnected();
        }
    }
    fn disconnected(&mut self) {
        self.busy = false;
        self.ready = false;
        self.notify(true, "后台线程已停止，请重新启动影之工坊".into());
    }
    pub fn notify(&mut self, error: bool, message: String) {
        self.notice = (error, message);
        self.dialogs.retain(|d| *d != Dialog::Notice);
        self.dialogs.push(Dialog::Notice);
    }
    pub fn confirm(&mut self, prompt: String, command: WorkerCommand) {
        self.confirmation = Some((prompt, command));
        self.dialogs.push(Dialog::Confirm);
    }
    pub fn open_settings(&mut self) {
        self.reset_paths();
        self.progress = None;
        self.dialogs.push(Dialog::Settings);
    }
    fn reset_paths(&mut self) {
        self.game.clone_from(&self.state.game);
        self.backup.clone_from(&self.state.backup);
    }
    pub fn transfer(&self, action: PackAction, path: Option<PathBuf>) -> WorkerCommand {
        WorkerCommand::TransferPack {
            action,
            path,
            scope: self.scope,
            single_card: None,
        }
    }
    fn picked(&mut self, picker: Picker, path: PathBuf) {
        match picker {
            Picker::CardExport(id) => self.submit(WorkerCommand::TransferPack {
                action: PackAction::Export,
                scope: PackScope {
                    cards: true,
                    ..Default::default()
                },
                single_card: Some(id),
                path: Some(path),
            }),
            Picker::Image | Picker::Audio => unreachable!("worker handles media pickers"),
            Picker::Game => self.game = path.display().to_string(),
            Picker::Backup => self.backup = path.display().to_string(),
            Picker::Export => self.submit(self.transfer(PackAction::Export, Some(path))),
            Picker::Import => self.confirm(
                format!(
                    "将所选类别的配置写入{}游戏？请先关闭游戏。\n{}",
                    self.state.server.label(),
                    path.display()
                ),
                self.transfer(PackAction::Import, Some(path)),
            ),
            Picker::Diagnostics => self.submit(WorkerCommand::ExportDiagnostics {
                description: self.description.clone(),
                min_level: self.level.into(),
                target_path: path,
            }),
        }
    }
    fn finish(&mut self, ctx: &egui::Context, result: Result<Output, String>) {
        self.busy = false;
        match result {
            Ok(Output::Card(result)) => match *result {
                CardOutput::Library(data) => self.library.load(data),
                CardOutput::Open(data) => {
                    self.nav.visit(Route::CardEditor(data.card.id));
                    self.editor = CardEditor::new(ctx, *data);
                }
                CardOutput::Applied(report) => {
                    self.library.invalidate();
                    self.editor.clear();
                    self.notify(
                        false,
                        format!(
                            "已备份并写入「{}」的 {} 项资源。",
                            report.name,
                            report.assets.len()
                        ),
                    );
                    self.submit(WorkerCommand::OpenCard(report.card_id));
                }
                output => {
                    if matches!(output, CardOutput::Renamed(_)) {
                        self.library.invalidate();
                    }
                    self.editor.receive(ctx, output);
                }
            },
            Ok(Output::Ready | Output::Picked(_, None)) => {}
            Ok(Output::Picked(kind, Some(path))) => self.picked(kind, path),
            Ok(Output::Saved) => {
                self.dialogs.clear();
                self.notify(
                    false,
                    if self.state.connected {
                        format!("已保存设置，读取 {} 张卡牌", self.state.counts[0])
                    } else {
                        "已保存设置，尚未连接游戏".into()
                    },
                );
            }
            Ok(Output::Switched) => {
                self.reset_paths();
                self.progress = None;
                self.notify(false, format!("已切换至{}", self.state.server.label()));
            }
            Ok(Output::GuideHidden(hidden)) => self.hidden = hidden,
            Ok(Output::Preview(json)) => self.preview = json,
            Ok(Output::Message(message)) => self.notify(false, message),
            Err(message) => {
                self.progress = None;
                self.notify(true, message);
            }
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        loop {
            match self.worker.events.try_recv() {
                Ok(WorkerEvent::FontsReady(ok)) => {
                    self.fonts = Some(ok);
                    // Font definitions take effect on the next pass.
                    ctx.request_discard("install CJK font");
                }
                Ok(WorkerEvent::Guide { text, hidden }) => {
                    self.guide = text;
                    self.hidden = hidden;
                    if !hidden {
                        self.dialogs.push(Dialog::Guide);
                    }
                }
                Ok(WorkerEvent::Covers(images)) => {
                    for (i, image) in images.into_iter().enumerate() {
                        self.covers[i] = image.map(|img| {
                            ctx.load_texture(
                                format!("cover-{i}"),
                                img,
                                egui::TextureOptions::LINEAR,
                            )
                        });
                    }
                }
                Ok(WorkerEvent::Image(epoch, result)) => self.library.receive(ctx, epoch, result),
                Ok(WorkerEvent::State(state)) => {
                    self.library.invalidate();
                    self.state = state;
                    self.ready = true;
                }
                Ok(WorkerEvent::TransferProgress { percent, label }) => {
                    self.progress = Some((percent, label))
                }
                Ok(WorkerEvent::Finished(result)) => self.finish(ctx, result),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if self.busy {
                        self.disconnected();
                    }
                    break;
                }
            }
        }
    }
    fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("navigation")
            .show_separator_line(false)
            .exact_height(76.)
            .show(ctx, |ui| {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(25.);
                    let editing = matches!(self.nav.current(), Route::CardEditor(_));
                    if self.nav.current() != Route::Home
                        && ui
                            .add_enabled_ui(!self.busy, |ui| pill_button(ui, "‹ 返回"))
                            .inner
                            .clicked()
                    {
                        if editing {
                            self.editor.back();
                        } else {
                            self.nav.back();
                        }
                    }
                    ui.label(RichText::new("影之工坊").strong().size(21.));
                    badge(ui, self.state.server.label());
                    if self.busy {
                        ui.spinner();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(25.);
                        ui.add_enabled_ui(self.ready && !self.busy && !editing, |ui| {
                            if primary_pill_button(ui, "设置").clicked() {
                                self.open_settings();
                            }
                        });
                        let light = self.mode == ThemeMode::Light;
                        if pill_button(
                            ui,
                            if light {
                                "深色模式"
                            } else {
                                "浅色模式"
                            },
                        )
                        .clicked()
                        {
                            self.mode = if light {
                                ThemeMode::Dark
                            } else {
                                ThemeMode::Light
                            };
                            apply_theme(ctx, self.mode);
                        }
                        ui.add_space(8.);
                        ui.label(
                            RichText::new("SHADOWVERSE ATELIER")
                                .monospace()
                                .size(14.)
                                .color(accent(ui)),
                        );
                    });
                });
            });
    }
}
impl eframe::App for AtelierApp {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.render(ctx);
    }
}
impl AtelierApp {
    fn card_view(&mut self, ui: &mut egui::Ui) {
        if let Some(command) = self.editor.show(ui, self.busy) {
            if matches!(command, WorkerCommand::CrossServerImportCard(_)) {
                let source = self.state.server.label();
                self.confirm(
                    format!("将{source}已写入的单卡配置导入另一服？待写入内容不参与传输。请先关闭两服游戏。"),
                    command,
                );
            } else {
                self.submit(command);
            }
        }
    }
    fn library_view(&mut self, ui: &mut egui::Ui) {
        if self.library.dirty && !self.busy && self.dialogs.is_empty() {
            self.library.dirty = false;
            self.submit(WorkerCommand::LoadLibrary);
        }
        if self.busy {
            ui.disable();
        }
        if let Some(id) = self.library.show(ui, &self.worker) {
            self.submit(WorkerCommand::OpenCard(id));
        }
    }
    fn render(&mut self, ctx: &egui::Context) {
        self.poll(ctx);
        if self.busy && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.closing = true;
        }
        if self.closing && !self.busy {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.fonts.is_none() && self.busy {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.centered_and_justified(|ui| ui.spinner());
            });
            return;
        }
        self.header(ctx);
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.fonts == Some(false) {
                ui.label("Chinese font not found. Install Noto Sans CJK SC and restart.");
            }
            match self.nav.current() {
                Route::Library => return self.library_view(ui),
                Route::CardEditor(_) => return self.card_view(ui),
                _ => {}
            }
            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| match self.nav.current() {
                    Route::Home => self.home(ui),
                    route => {
                        ui.vertical_centered(|ui| {
                            ui.add_space(120.);
                            ui.heading(route.title());
                            ui.weak("编辑器将在后续任务接入");
                            if pill_button(ui, "返回首页").clicked() {
                                self.nav.visit(Route::Home);
                            }
                        });
                    }
                });
        });
        if self.dialogs.is_empty() && matches!(self.nav.current(), Route::CardEditor(_)) {
            if let Some(command) = self.editor.modal(ctx, self.busy) {
                self.submit(command);
            }
            if self.editor.leave && !self.busy {
                self.editor = CardEditor::default();
                self.nav.back();
                self.submit(WorkerCommand::StopVoice);
            }
        }
        self.show_dialog(ctx);
    }
}

#[test]
fn gallery_and_modals_render_headlessly() -> anyhow::Result<()> {
    use std::time::{Duration, Instant};
    let data = tempfile::tempdir()?;
    let ctx = egui::Context::default();
    let mut app = AtelierApp::new(&ctx, Some(data.path().to_owned()))?;
    let start = Instant::now();
    while app.busy {
        app.poll(&ctx);
        anyhow::ensure!(
            start.elapsed() < Duration::from_secs(20),
            "bootstrap timeout"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(app.ready && app.fonts == Some(true));
    assert!(app.covers[..3].iter().all(Option::is_some));
    for (mode, size) in [
        (ThemeMode::Light, egui::vec2(1240., 820.)),
        (ThemeMode::Dark, egui::vec2(820., 570.)),
    ] {
        apply_theme(&ctx, mode);
        app.mode = mode;
        for dialog in [
            None,
            Some(Dialog::Guide),
            Some(Dialog::Settings),
            Some(Dialog::Diagnostics),
            Some(Dialog::Notice),
        ] {
            app.dialogs = dialog.into_iter().collect();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            for _ in 0..3 {
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ctx| app.render(ctx),
                );
                assert!(!ctx
                    .tessellate(output.shapes, output.pixels_per_point)
                    .is_empty());
            }
            if let Some(d) = dialog {
                let area = ctx.memory(|m| m.area_rect(egui::Id::new(d))).unwrap();
                assert!(
                    screen.contains_rect(area),
                    "modal overflow {area:?} at {size:?}"
                );
            }
        }
    }
    for font in [
        egui::FontId::proportional(15.),
        egui::FontId::monospace(15.),
    ] {
        assert!(ctx.fonts_mut(|f| f.has_glyphs(&font, "影之工坊设置主界面")));
    }
    Ok(())
}

#[test]
fn route_stack_stops_at_home() {
    let mut nav = Navigation::default();
    nav.visit(Route::Library);
    nav.visit(Route::Stages);
    nav.visit(Route::Stages);
    nav.back();
    assert_eq!(nav.current(), Route::Library);
    nav.visit(Route::Homes);
    nav.visit(Route::Home);
    nav.back();
    assert_eq!(nav.current(), Route::Home);
}
