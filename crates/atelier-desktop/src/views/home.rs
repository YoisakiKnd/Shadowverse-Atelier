use crate::{
    app::{AtelierApp, Route},
    motion::{zoom_uv, TileMotion},
    theme::*,
    worker::WorkerCommand,
};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Painter, Rect, RichText, Sense, Stroke,
    TextureHandle, Ui,
};

// Rounded vertical gradient. Use the same silhouette for the fallback and photo scrim.
fn gradient(p: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    let height = rect.height();
    for i in 0..=32 {
        let t = i as f32 / 32.;
        let y = height * (1. - (t * std::f32::consts::PI).cos()) * 0.5;
        let d = (10. - y.min(height - y)).max(0.);
        let inset = 10. - (100. - d * d).max(0.).sqrt();
        let color = top.lerp_to_gamma(bottom, y / height);
        for x in [rect.left() + inset, rect.right() - inset] {
            mesh.colored_vertex(pos2(x, rect.top() + y), color);
        }
        if i > 0 {
            let j = i * 2;
            mesh.add_triangle(j - 2, j - 1, j);
            mesh.add_triangle(j, j - 1, j + 1);
        }
    }
    p.add(mesh);
}

fn photo(ui: &Ui, rect: Rect, texture: &TextureHandle, focal_y: f32, t: f32, shift: egui::Vec2) {
    let ratio = rect.aspect_ratio() / texture.aspect_ratio();
    let size = vec2(ratio.min(1.), ratio.recip().min(1.));
    let uv = Rect::from_min_size(pos2((1. - size.x) / 2., (1. - size.y) * focal_y), size);
    egui::Image::from_texture(texture)
        .uv(zoom_uv(uv, t).translate(shift * size))
        .corner_radius(10)
        .paint_at(ui, rect);
}

fn artwork(ui: &Ui, rect: Rect, portrait: Option<&TextureHandle>) {
    let p = ui.painter_at(rect);
    let dark = ui.visuals().dark_mode;
    let colors = if dark {
        [
            Color32::from_rgb(28, 36, 61),
            Color32::from_rgb(50, 66, 125),
        ]
    } else {
        [
            Color32::from_rgb(249, 251, 255),
            Color32::from_rgb(208, 222, 255),
        ]
    };
    gradient(&p, rect, colors[0], colors[1]);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "ATELIER",
        FontId::proportional(rect.width() / 3.7),
        Color32::from_black_alpha(15),
    );
    let target = ui
        .ctx()
        .pointer_hover_pos()
        .filter(|p| rect.contains(*p) && ui.rect_contains_pointer(rect))
        .map_or(egui::Vec2::ZERO, |p| (p - rect.center()) / rect.size());
    let follow = |axis, value| {
        ui.ctx()
            .animate_value_with_time(ui.id().with(axis), value, 0.18)
    };
    let offset = vec2(follow("hero-x", target.x), follow("hero-y", target.y));
    if let Some(image) = portrait {
        photo(ui, rect, image, 0.4, 1., -0.03 * offset);
        return;
    }
    let unit = rect.height().min(rect.width() * 0.65);
    let center = rect.center() + offset * 14.;
    for r in [0.41, 0.47, 0.61] {
        p.circle_stroke(
            center,
            unit * r,
            Stroke::new(1_f32, Color32::from_white_alpha(165)),
        );
    }
    // A fan of three foil cards with an inset rule and a four-point star.
    for (index, angle) in [(-1., -0.32), (1., 0.32), (0., 0.)] {
        let rotation = egui::emath::Rot2::from_angle(angle);
        let point = |x, y| {
            center
                + unit
                    * (vec2(index * 0.24, if index == 0. { -0.035 } else { 0.05 })
                        + rotation * vec2(x, y))
        };
        for scale in [1., 0.90] {
            let poly = [
                (-0.203, -0.29),
                (0.203, -0.29),
                (0.203, 0.29),
                (-0.203, 0.29),
            ]
            .map(|(x, y)| point(x * scale, y * scale));
            let fill = if scale < 1. {
                Color32::TRANSPARENT
            } else if index == 0. {
                accent(ui)
            } else {
                Color32::from_rgb(134, 159, 255)
            };
            p.add(egui::Shape::convex_polygon(
                poly.into(),
                fill,
                Stroke::new(1.3_f32, Color32::from_white_alpha(190)),
            ));
        }
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                p.add(egui::Shape::convex_polygon(
                    vec![
                        point(0., 0.),
                        point(0.125 * x, 0.),
                        point(0.036 * x, 0.045 * y),
                        point(0., 0.18 * y),
                    ],
                    Color32::WHITE,
                    Stroke::NONE,
                ));
            }
        }
    }
}

impl AtelierApp {
    pub fn home(&mut self, ui: &mut Ui) {
        let height = ui.ctx().content_rect().height();
        let width = ui.available_width();
        let h = (height * 0.48).clamp(280., 510.);
        let (hero, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
        let split = hero.left() + width * 0.47;
        artwork(
            ui,
            Rect::from_min_max(pos2(split, hero.top()), hero.max),
            self.covers[3].as_ref(),
        );
        let size = (width * 0.076).clamp(52., 100.);
        let status = if !self.ready && self.busy {
            "正在读取工作区…".into()
        } else if self.state.connected {
            format!(
                "已连接{}  ·  {} 张卡牌",
                self.state.server.label(),
                self.state.counts[0]
            )
        } else {
            "尚未连接游戏，请在设置中选择游戏目录".into()
        };
        let lines = [
            RichText::new("SHADOWVERSE ATELIER")
                .monospace()
                .color(accent(ui))
                .size(16.),
            RichText::new("影之工坊").size(size).strong(),
            RichText::new(status).weak(),
        ]
        .map(|text| {
            egui::WidgetText::from(text).into_galley(
                ui,
                Some(egui::TextWrapMode::Wrap),
                split - hero.left() - 24.,
                egui::TextStyle::Body,
            )
        });
        let gap = ui.spacing().item_spacing.y;
        let content_h = lines.iter().map(|line| line.size().y + gap).sum::<f32>() + CONTROL_H;
        let mut origin = hero.left_center() + vec2(0., -content_h / 2.);
        for line in lines {
            let advance = line.size().y + gap;
            ui.painter().galley(origin, line, ui.visuals().text_color());
            origin.y += advance;
        }
        let mut controls = ui.new_child(
            egui::UiBuilder::new().max_rect(Rect::from_min_max(origin, pos2(split, hero.bottom()))),
        );
        controls.add_enabled_ui(self.ready && !self.busy, |ui| {
            if primary_pill_button(ui, "设置").clicked() {
                self.open_settings();
            }
        });
        ui.add_space(14.);
        self.recovery_bar(ui);
        let gap = 18.;
        let card_w = ((width - 2. * gap) / 3.).floor();
        let card_h = (height * 0.29).clamp(160., 300.);
        toolbar_row(ui, card_h, |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (i, route) in [Route::Library, Route::Stages, Route::Homes]
                .into_iter()
                .enumerate()
            {
                let (r, response) = ui.allocate_exact_size(vec2(card_w, card_h), Sense::click());
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                let tile = TileMotion::paint(ui, r, &response, 10, false);
                let r = tile.rect;
                let p = ui.painter();
                if let Some(image) = &self.covers[i] {
                    photo(
                        ui,
                        r,
                        image,
                        if i == 0 { 0.23 } else { 0.5 },
                        tile.t,
                        egui::Vec2::ZERO,
                    );
                } else {
                    gradient(p, r, Color32::from_rgb(154, 186, 255), accent(ui));
                }
                gradient(
                    p,
                    Rect::from_min_max(pos2(r.left(), r.top() + r.height() * 0.24), r.max),
                    Color32::TRANSPARENT,
                    Color32::from_rgba_unmultiplied(4, 10, 32, 228),
                );
                tile.border(ui, false);
                let caption = p.text(
                    r.left_bottom() + vec2(18., -16.),
                    Align2::LEFT_BOTTOM,
                    format!(
                        "{} {}",
                        self.state.counts[i],
                        ["张卡牌", "个场地", "个主界面"][i]
                    ),
                    FontId::proportional(15.),
                    Color32::WHITE,
                );
                p.text(
                    caption.left_top() - vec2(0., 4.),
                    Align2::LEFT_BOTTOM,
                    format!("{}  ↗", route.title()),
                    FontId::proportional(30.),
                    Color32::WHITE,
                );
                if response.clicked() && !self.busy {
                    match route {
                        Route::Library => self.library.invalidate(),
                        Route::Stages => self.submit(WorkerCommand::LoadStages),
                        Route::Homes => self.submit(WorkerCommand::LoadHomes),
                        _ => unreachable!(),
                    }
                    self.nav.visit(route);
                }
            }
        });
    }

    fn recovery_bar(&mut self, ui: &mut Ui) {
        let recovery = &self.state.recovery;
        let pending = recovery.pending.len();
        let legacy = recovery.legacy_available;
        if pending == 0 && recovery.restored == 0 && !legacy {
            return;
        }
        let status = if legacy {
            "发现旧版备份，可登记仍保留的文本与取景更改。".into()
        } else {
            format!(
                "更新恢复  ·  已恢复 {} 项，待确认 {pending} 项",
                recovery.restored
            )
        };
        card_frame(ui).show(ui, |ui| {
            toolbar_row(ui, CONTROL_H, |ui| {
                ui.label(status);
                ui.add_enabled_ui(!self.busy, |ui| {
                    if primary_pill_button(
                        ui,
                        if legacy {
                            "迁移旧版更改"
                        } else {
                            "立即恢复"
                        },
                    )
                    .clicked()
                    {
                        self.submit(WorkerCommand::ReplayMaster {
                            force: false,
                            migrate: legacy,
                        });
                    }
                    if pending > 0 && danger_pill_button(ui, "强制重放").clicked() {
                        self.confirm_force();
                    }
                });
            });
        });
    }
}
