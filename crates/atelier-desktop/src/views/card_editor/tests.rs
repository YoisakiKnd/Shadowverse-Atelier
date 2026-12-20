use super::*;
use crate::views::library::Library;
use atelier_audio::pck::MediaKey;
use atelier_core::cards::{SlotDescriptor, VariantFace};

fn card() -> CardSummary {
    CardSummary {
        id: 10734120,
        name: "卡牌".into(),
        art: "100".into(),
        typ: 1,
        rar: 3,
        pack: "卡包".into(),
        variants: true,
        ..Default::default()
    }
}
pub(crate) fn sample() -> OpenedCard {
    let mut data = OpenedCard {
        card: card(),
        original_name: "原始名称".into(),
        ..Default::default()
    };
    let coords = [1., 1., 0., 0., 1., 1., 0., 0., 1., 1., 0., 0.];
    data.fields.insert(0, Ok((coords, coords)));
    data.faces.push(VariantFace {
        label: "异画".into(),
        variant: 1,
        state: 0,
        art: "102".into(),
        resource: None,
    });
    for (i, kind) in [
        SlotKind::Face,
        SlotKind::Face,
        SlotKind::Header,
        SlotKind::Layer(atelier_core::card_layers::LayerRole::Front),
        SlotKind::Voice,
    ]
    .into_iter()
    .enumerate()
    {
        let image = kind != SlotKind::Voice;
        data.slots.push(SlotDescriptor {
            kind,
            label: format!("槽位 {i}"),
            asset: format!("asset{i}"),
            art: format!("{}", 100 + i),
            variant: 0,
            state: u8::from(i == 1),
            size: image.then_some((64, 64)),
            has_foil: kind == SlotKind::Face,
            media_key: (!image).then_some(MediaKey {
                bank: 1,
                media: None,
            }),
            clip: (!image).then_some(1),
        });
        if image {
            let image = egui::ColorImage::filled([64, 64], egui::Color32::WHITE);
            data.images.insert(
                i,
                SlotImages {
                    current: image.clone(),
                    original: image.clone(),
                    mask: (kind == SlotKind::Header).then_some(image),
                },
            );
        }
    }
    data
}
#[test]
fn library_editor_and_dialogs_render_without_a_display() {
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        egui::__run_test_ctx(|ctx| {
            apply_theme(ctx, mode);
            let worker = Worker::spawn(ctx.clone(), None).unwrap();
            let mut library = Library::default();
            library.load(LibraryData {
                cards: vec![card()],
                modified: [10734120].into(),
                ..Default::default()
            });
            egui::CentralPanel::default().show(ctx, |ui| {
                library.show(ui, &worker);
            });
        });
        for view in 0..5 {
            egui::__run_test_ctx(|ctx| {
                apply_theme(ctx, mode);
                let mut editor = CardEditor::new(ctx, sample());
                editor.voices.play(ctx, 4, vec![0.6; 96], 1.);
                editor.modal = match view {
                    0 => None,
                    1 => Some(Modal::Crop(CropCanvas::new(&editor, 2))),
                    2 => Some(Modal::Foil(FoilModal {
                        index: 0,
                        choice: FoilAction::Common,
                    })),
                    3 => Some(Modal::Rename("月亮".into())),
                    _ => Some(Modal::Discard),
                };
                egui::CentralPanel::default().show(ctx, |ui| {
                    editor.show(ui, false, atelier_core::profiles::ServerMode::Cn);
                });
                editor.modal(ctx, false);
                assert_eq!(editor.counts(), [0; 4]);
            });
        }
    }
}
#[test]
fn staging_rename_and_discard() {
    egui::__run_test_ctx(|ctx| {
        let mut editor = CardEditor::new(ctx, sample());
        editor.receive(ctx, CardOutput::Voices(vec![(4, vec![1, 2, 3])]));
        editor.receive(
            ctx,
            CardOutput::Cropped {
                index: 2,
                png: vec![9],
                image: egui::ColorImage::filled([2, 2], egui::Color32::BLUE),
            },
        );
        editor.receive(ctx, CardOutput::Renamed("月".into()));
        assert_eq!(editor.counts(), [1, 0, 1, 0]);
        editor.back();
        assert!(matches!(editor.modal, Some(Modal::Discard)));
        editor.clear();
        assert_eq!(editor.counts(), [0; 4]);
        assert_eq!(editor.data.card.name, "月");
        assert!(editor.textures[&2].pending.is_none());
    });
}
#[test]
fn rename_validation() {
    for bad in [
        " ",
        "『",
        "』",
        "x<",
        "x>",
        "\n",
        "a\u{7f}",
        &"月".repeat(61),
    ] {
        assert!(!valid_name(bad));
    }
    assert!(valid_name(&"月".repeat(60)));
}
