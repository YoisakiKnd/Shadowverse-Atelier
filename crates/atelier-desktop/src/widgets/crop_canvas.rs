use crate::{theme::*, views::card_editor::CardEditor, worker::WorkerCommand};
use atelier_core::cards::SlotKind;
use eframe::egui::{self, vec2, Rect, Sense, TextureHandle, Ui, Vec2};
use image::RgbaImage;
use std::sync::Arc;

pub enum CropSource {
    Current,
    Png(Vec<u8>),
    Pixels(Arc<RgbaImage>),
}
// Rectangle in normalized canvas space. The stored Unity image can have a
// different aspect ratio from its display (notably faces and headers).
#[derive(Clone, Copy)]
pub struct CropView {
    offset: Vec2,
    zoom: f32,
    extent: Vec2,
}
impl Default for CropView {
    fn default() -> Self {
        Self {
            offset: Vec2::ZERO,
            zoom: 1.,
            extent: Vec2::splat(1.),
        }
    }
}
impl CropView {
    fn cover(source_ratio: f32, canvas_ratio: f32) -> Self {
        let scale = source_ratio / canvas_ratio;
        Self {
            extent: vec2(scale.max(1.), (1. / scale).max(1.)),
            ..Default::default()
        }
    }
    fn rect(self, canvas: Rect) -> Rect {
        Rect::from_center_size(
            canvas.center() + self.offset * canvas.size(),
            canvas.size() * self.extent * self.zoom,
        )
    }
    fn pan(&mut self, delta: Vec2, size: Vec2) {
        self.offset += delta / size;
    }
    pub fn render(
        self,
        src: &RgbaImage,
        (w, h): (u32, u32),
        mask: Option<&RgbaImage>,
    ) -> anyhow::Result<Vec<u8>> {
        let canvas = Rect::from_min_size(egui::Pos2::ZERO, vec2(w as f32, h as f32));
        let draw = self.rect(canvas);
        let clip = draw.intersect(canvas);
        anyhow::ensure!(clip.is_positive(), "图片已移出画布，请重置位置");
        let start = clip.min.round();
        let end = clip.max.round();
        let (width, height) = ((end.x - start.x) as u32, (end.y - start.y) as u32);
        let dims = vec2(src.width() as f32, src.height() as f32);
        let a = ((clip.min - draw.min) / draw.size() * dims).max(Vec2::ZERO);
        let b = ((clip.max - draw.min) / draw.size() * dims).min(dims);
        let mut output = if draw == canvas && src.dimensions() == (w, h) {
            src.clone()
        } else {
            let crop = atelier_tex::crop_lanczos3(
                src,
                width,
                height,
                [a.x.into(), a.y.into(), b.x.into(), b.y.into()],
            )?;
            let mut result = RgbaImage::new(w, h);
            image::imageops::replace(&mut result, &crop, start.x as i64, start.y as i64);
            result
        };
        if let Some(mask) = mask {
            anyhow::ensure!(mask.dimensions() == (w, h), "原始蒙版尺寸不符");
            for (p, m) in output.pixels_mut().zip(mask.pixels()) {
                p[3] = p[3].min(m[3]);
            }
        }
        Ok(atelier_tex::write_png(&output)?)
    }
}

pub struct CropCanvas {
    index: usize,
    view: CropView,
    image: Option<(Arc<RgbaImage>, TextureHandle)>,
    ratio: f32,
}
impl CropCanvas {
    pub fn new(editor: &CardEditor, index: usize) -> Self {
        Self {
            index,
            view: Default::default(),
            image: None,
            ratio: super::aspect(&editor.data.slots[index]),
        }
    }
    pub fn set(&mut self, image: Arc<RgbaImage>, texture: TextureHandle, aligned: bool) {
        self.view = if aligned {
            CropView::default()
        } else {
            CropView::cover(image.width() as f32 / image.height() as f32, self.ratio)
        };
        self.image = Some((image, texture));
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        editor: &CardEditor,
        close: &mut bool,
    ) -> Option<WorkerCommand> {
        let slot_index = self.index;
        let card_id = editor.data.card.id;
        let slot = &editor.data.slots[slot_index];
        let (w, h) = slot.size?;
        ui.heading(&slot.label);
        ui.weak(format!("{w} × {h}   ·   拖动图片定位，滚轮缩放"));
        let width = (ui.available_width() - 10.) / 2.;
        let height = (width / self.ratio).min(ui.ctx().content_rect().height() * 0.45);
        let textures = &editor.textures[&slot_index];
        let image = self
            .image
            .as_ref()
            .map(|(_, t)| t)
            .unwrap_or_else(|| editor.texture(slot_index));
        ui.columns(2, |cols| {
            for (i, col) in cols.iter_mut().enumerate() {
                col.strong(["原图参考", "裁剪画布"][i]);
                let (r, response) = col.allocate_exact_size(
                    vec2(width, height),
                    if i == 1 {
                        Sense::drag()
                    } else {
                        Sense::hover()
                    },
                );
                let r = super::fit(r, self.ratio);
                col.painter().rect_stroke(
                    r.expand(2.),
                    8,
                    col.visuals().window_stroke,
                    egui::StrokeKind::Outside,
                );
                super::checker(col, r);
                if i == 0 {
                    egui::Image::new(&textures.original).paint_at(col, r);
                    continue;
                }
                if response.dragged() {
                    self.view.pan(response.drag_delta(), r.size());
                }
                if response.hovered() {
                    let wheel =
                        col.input_mut(|input| std::mem::take(&mut input.smooth_scroll_delta.y));
                    self.view.zoom = (self.view.zoom * (wheel * 0.003).exp()).clamp(0.2, 5.);
                }
                response.on_hover_cursor(egui::CursorIcon::Grab);
                let p = col.painter().with_clip_rect(r.intersect(col.clip_rect()));
                p.image(
                    image.id(),
                    self.view.rect(r),
                    Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                    egui::Color32::WHITE,
                );
                if let Some(mask) = &textures.mask {
                    egui::Image::new(mask).paint_at(col, r);
                }
            }
        });
        toolbar_row(ui, 36., |ui| {
            ui.add(
                egui::Slider::new(&mut self.view.zoom, 0.2..=5.)
                    .text("缩放")
                    .suffix("×"),
            );
            if pill_button(ui, "重置位置").clicked() {
                self.view.offset = Vec2::ZERO;
                self.view.zoom = 1.;
            }
        });
        let mut cmd = None;
        let mut confirm = false;
        action_separator(ui);
        split_row(
            ui,
            CONTROL_H,
            |ui| {
                if pill_button(ui, "选择图片").clicked() {
                    cmd = Some(WorkerCommand::PickImage);
                }
                if slot.kind == SlotKind::Header
                    && pill_button(ui, "使用当前卡面自动生成").clicked()
                {
                    let face = editor
                        .data
                        .slots
                        .iter()
                        .find(|s| s.kind == SlotKind::Face && s.art == slot.art);
                    let replacement_png = face
                        .and_then(|s| editor.draft.images.get(&s.asset))
                        .map(|e| e.png.clone());
                    cmd = Some(WorkerCommand::GenerateHeader {
                        card_id,
                        face_art: slot.art.clone(),
                        replacement_png,
                    });
                }
                if pill_button(ui, "恢复原图").clicked() {
                    cmd = Some(WorkerCommand::LoadSlotOriginal {
                        card_id,
                        slot_index,
                    });
                }
            },
            |ui| {
                confirm = primary_pill_button(ui, "确定").clicked();
                if pill_button(ui, "取消").clicked() {
                    *close = true;
                }
            },
        );
        if confirm {
            let source = if let Some((img, _)) = &self.image {
                CropSource::Pixels(img.clone())
            } else if let Some(edit) = editor.draft.images.get(&slot.asset) {
                CropSource::Png(edit.png.clone())
            } else {
                CropSource::Current
            };
            cmd = Some(WorkerCommand::RenderCrop {
                card_id,
                slot_index,
                source,
                view: self.view,
            });
        }
        cmd
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cover_pan_zoom_and_mask() -> anyhow::Result<()> {
        let mut view = CropView::cover(2., 1.);
        let canvas = Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(100.));
        assert_eq!(view.rect(canvas).left(), -50.);
        view.pan(vec2(50., 0.), canvas.size());
        assert_eq!(view.rect(canvas).left(), 0.);
        let img = RgbaImage::from_pixel(32, 16, image::Rgba([255, 32, 40, 255]));
        let mask = RgbaImage::from_fn(10, 8, |x, _| {
            image::Rgba([0, 0, 0, if x == 0 { 64 } else { 255 }])
        });
        let out = atelier_tex::read_png(&view.render(&img, (10, 8), Some(&mask))?)?;
        assert_eq!(out.dimensions(), (10, 8));
        assert_eq!(out[(0, 2)][3], 64);
        view.zoom = 0.5;
        view.offset = Vec2::ZERO;
        let out = atelier_tex::read_png(&view.render(&img, (10, 8), None)?)?;
        assert_eq!(out[(1, 0)][3], 0);
        assert_eq!(out[(1, 3)][3], 255);
        Ok(())
    }
    #[test]
    fn identity_preserves_transparent_pixels() {
        let img = RgbaImage::from_pixel(8, 8, image::Rgba([10, 20, 30, 0]));
        assert_eq!(
            atelier_tex::read_png(&CropView::default().render(&img, (8, 8), None).unwrap())
                .unwrap(),
            img
        );
    }
}
