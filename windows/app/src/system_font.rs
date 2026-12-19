//! Loads Windows' Segoe UI Variable font when running on Windows so the UI looks native.

#[cfg(windows)]
use eframe::egui::{Context, FontData, FontFamily};
#[cfg(windows)]
use std::{path::Path, sync::Arc};

#[cfg(windows)]
pub const NAME: &str = "Segoe UI Variable";

#[cfg(windows)]
pub struct SystemFont {
    face: Arc<FontData>,
    installed: bool,
}

#[cfg(windows)]
impl SystemFont {
    pub fn from_system() -> Option<Self> {
        let windows = std::env::var_os("WINDIR")?;
        let font = Path::new(&windows).join("Fonts").join("SegUIVar.ttf");
        let bytes = std::fs::read(&font).ok()?;
        let mut face = FontData::from_owned(bytes);
        if face.variation_axes().is_empty() {
            return None;
        }
        face.tweak.coords.push(b"wght", 400.0);
        face.tweak.coords.push(b"opsz", 10.5);
        Some(Self {
            face: Arc::new(face),
            installed: false,
        })
    }

    pub fn install_once(&mut self, ctx: &Context) {
        if self.installed {
            return;
        }
        let mut fonts = ctx.fonts(|f| f.definitions().clone());
        let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
        fonts.font_data.insert(NAME.into(), self.face.clone());
        proportional.insert(0, NAME.into());
        ctx.set_fonts(fonts);
        self.installed = true;
    }
}
