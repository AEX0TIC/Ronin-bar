//! The interface typeface: Windows' own Segoe UI Variable (Windows 11) or Segoe UI (Windows 10),
//! read from the system's font folder, in a regular and a semibold weight, with Cascadia Mono or
//! Consolas for figures. Nothing is bundled: when a file is missing, egui's own fonts stay, and
//! anything the chosen fonts lack (other scripts, emoji) is found by the system font fallback.
use eframe::egui::{self, epaint::text::{FontTweak, VariationCoords}, FontData, FontDefinitions, FontFamily, FontId};
use std::path::PathBuf;
use std::sync::Arc;

/// The family for headings, the clock and anything that should stand out.
const SEMIBOLD: &str = "semibold";

/// Text in the semibold weight.
pub fn semibold(size: f32) -> FontId { FontId::new(size, FontFamily::Name(SEMIBOLD.into())) }

fn font_dir() -> PathBuf {
    let windir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    windir.join("Fonts")
}

fn read(name: &str) -> Option<Vec<u8>> { std::fs::read(font_dir().join(name)).ok().filter(|b| b.len() > 1024) }

/// A face of a variable font at this weight.
fn weighted(bytes: Vec<u8>, weight: f32) -> FontData {
    FontData::from_owned(bytes).tweak(FontTweak { coords: VariationCoords::new([(b"wght", weight)]), ..Default::default() })
}

pub fn install(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let fallback = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    // Regular and semibold: the variable font at two weights, or the two static files.
    let faces = match read("SegUIVar.ttf") {
        Some(var) => Some((weighted(var.clone(), 400.0), weighted(var, 600.0))),
        None => read("segoeui.ttf").map(|r| (FontData::from_owned(r.clone()), read("seguisb.ttf").map(FontData::from_owned).unwrap_or_else(|| FontData::from_owned(r)))),
    };
    let mut semibold = fallback.clone();
    if let Some((regular, bold)) = faces {
        defs.font_data.insert("ui".into(), Arc::new(regular));
        defs.font_data.insert("ui-semibold".into(), Arc::new(bold));
        if let Some(list) = defs.families.get_mut(&FontFamily::Proportional) { list.insert(0, "ui".into()); }
        semibold.insert(0, "ui-semibold".into());
    }
    defs.families.insert(FontFamily::Name(SEMIBOLD.into()), semibold);
    if let Some(mono) = read("CascadiaMono.ttf").or_else(|| read("consola.ttf")) {
        defs.font_data.insert("ui-mono".into(), Arc::new(FontData::from_owned(mono)));
        if let Some(list) = defs.families.get_mut(&FontFamily::Monospace) { list.insert(0, "ui-mono".into()); }
    }
    ctx.set_fonts(defs);
}
