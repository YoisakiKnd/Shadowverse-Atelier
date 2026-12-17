//! Resolve and decode resources on the worker. Never write into the source asset tree.
use anyhow::{Context, Result};
use eframe::egui::ColorImage;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub struct Assets {
    pub data: PathBuf,
    roots: Vec<PathBuf>,
}

impl Assets {
    pub fn discover(override_dir: Option<PathBuf>) -> Result<Self> {
        let exe = env::current_exe()?;
        let bin = exe.parent().context("无法定位程序目录")?;
        let mut roots = vec![
            bin.to_owned(),
            bin.join("desktop_app"),
            bin.join("../Resources"),
        ];
        let dev = bin
            .ancestors()
            .find(|p| p.join("crates/atelier-desktop/Cargo.toml").is_file());
        // Tests and debug builds may use a shared CARGO_TARGET_DIR outside this checkout.
        #[cfg(any(test, debug_assertions))]
        let dev = dev.or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .filter(|root| root.join("desktop_app").is_dir())
        });
        if let Some(root) = dev {
            roots.extend([root.join("desktop_app"), root.to_owned()]);
        }
        let release = bin.join("影之工坊数据");
        let data = override_dir
            .or_else(|| {
                env::var_os("SZB_CRAFT_DATA")
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
            })
            .unwrap_or_else(|| match dev {
                Some(root) if !release.exists() => root.join("用户数据"),
                _ => release,
            });
        Ok(Self {
            data: std::path::absolute(data)?,
            roots,
        })
    }

    fn file(&self, name: &str) -> Option<PathBuf> {
        self.roots
            .iter()
            .map(|root| root.join(name))
            .find(|p| p.is_file())
    }

    pub fn key(&self) -> Result<Vec<u8>> {
        Ok(fs::read(
            self.file("candidate.bin")
                .context("找不到 candidate.bin，请检查安装目录")?,
        )?)
    }

    pub fn audio(&self) -> Option<PathBuf> {
        self.roots
            .iter()
            .map(|root| root.join("audio"))
            .find(|p| p.is_dir())
    }

    pub fn guide(&self) -> String {
        self.file("初次使用指南.md")
            .and_then(|p| fs::read_to_string(p).ok())
            .unwrap_or_else(|| include_str!("../../../初次使用指南.md").to_owned())
    }

    pub fn covers(&self) -> [Option<ColorImage>; 4] {
        [
            "hero1223/tile0.webp",
            "hero1223/tile1.webp",
            "home_entry.webp",
            "hero1223/hero.png",
        ]
        .map(|name| {
            let path = self.file(name)?;
            // The bundled Spine page contains disjoint limbs, not a rendered portrait.
            if name.ends_with("hero.png") && path.with_extension("atlas").is_file() {
                return None;
            }
            decode(&path)
        })
    }
}

fn decode(path: &Path) -> Option<ColorImage> {
    let image = image::open(path).ok()?;
    let pixels = if image.width().max(image.height()) > 1600 {
        image.thumbnail(1600, 1600)
    } else {
        image
    }
    .into_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [pixels.width() as usize, pixels.height() as usize],
        pixels.as_raw(),
    ))
}
