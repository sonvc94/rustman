//! Fonts compiled into the binary, so the UI looks the same on every machine
//! (wine, older macOS, Windows without Segoe symbols) instead of depending on
//! whichever emoji or symbol fonts the system happens to have.
//!
//! - Icons come from Phosphor (`egui-phosphor`, MIT). Use the [`icon`]
//!   constants rather than emoji or dingbats: egui's own fonts have none.
//! - egui's Ubuntu-Light and Hack lack most Vietnamese letters (ạ, ể, ộ…), so
//!   small Noto Sans / Noto Sans Mono subsets follow them (OFL; regenerate with
//!   `scripts/make-fonts.sh`).
//! - Hack also backs up the proportional text, for arrows and shapes such as
//!   → ⋯ ▾ ● that Ubuntu-Light lacks.
//!
//! eframe's system font provider stays on after these, for user content in
//! other scripts (CJK, emoji in response bodies).

use egui::{FontData, FontDefinitions, FontFamily};

pub use egui_phosphor::regular as icon;

const PHOSPHOR: &str = "phosphor";
const SANS_VI: &str = "NotoSans-Vietnamese";
const MONO_VI: &str = "NotoSansMono-Vietnamese";

/// egui's text fonts, which every family below is built around.
const UBUNTU: &str = "Ubuntu-Light";
const HACK: &str = "Hack";

pub fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    fonts.font_data.insert(
        SANS_VI.into(),
        FontData::from_static(include_bytes!("../assets/fonts/NotoSans-Vietnamese.ttf")).into(),
    );
    fonts.font_data.insert(
        MONO_VI.into(),
        FontData::from_static(include_bytes!(
            "../assets/fonts/NotoSansMono-Vietnamese.ttf"
        ))
        .into(),
    );

    // Text font, Vietnamese, icons, then Hack for symbols, then egui's own
    // fallbacks. Phosphor maps a-z to blank ligature parts, so it must never
    // come before a text font. In proportional text it goes before Hack, whose
    // powerline glyphs share Phosphor's private-use range (U+E0A0..).
    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
    prop.retain(|f| f != PHOSPHOR);
    insert_after(prop, UBUNTU, SANS_VI);
    insert_after(prop, SANS_VI, PHOSPHOR);
    insert_after(prop, PHOSPHOR, HACK);

    let mono = fonts.families.entry(FontFamily::Monospace).or_default();
    insert_after(mono, HACK, MONO_VI);
    insert_after(mono, UBUNTU, PHOSPHOR);
    fonts
}

/// Puts `name` right after `anchor` (or at the end without it), once.
fn insert_after(family: &mut Vec<String>, anchor: &str, name: &str) {
    family.retain(|f| f != name);
    let at = family
        .iter()
        .position(|f| f == anchor)
        .map_or(family.len(), |i| i + 1);
    family.insert(at, name.to_owned());
}

pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(definitions());
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::FontId;

    /// Every icon the UI uses and some Vietnamese text resolve from the
    /// bundled fonts alone: a bare Context has no system font provider.
    #[test]
    fn bundled_fonts_cover_icons_and_vietnamese() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let vi = "Kiểm tra đơn hàng: Xin chào thế giới, Đặt hàng thành công ₫ ỹ Ữ";
        let symbols = "→ ⋯ ▾ ● · … — ×";
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let id = FontId::new(14.0, family);
            ctx.fonts_mut(|f| {
                for c in vi
                    .chars()
                    .chain(symbols.chars())
                    .chain(ICONS.concat().chars())
                {
                    assert!(f.has_glyph(&id, c), "{:?} lacks {c:?}", id.family);
                }
            });
        }
    }

    #[test]
    fn family_order() {
        let fonts = definitions();
        let names = |family| fonts.families[&family].join(",");
        assert_eq!(
            names(FontFamily::Proportional),
            "Ubuntu-Light,NotoSans-Vietnamese,phosphor,Hack,egui-icons"
        );
        assert_eq!(
            names(FontFamily::Monospace),
            "Hack,NotoSansMono-Vietnamese,Ubuntu-Light,phosphor,egui-icons"
        );
    }

    const ICONS: &[&str] = &[
        icon::CARET_DOWN,
        icon::CHART_LINE_UP,
        icon::CHECK,
        icon::CLOCK_COUNTER_CLOCKWISE,
        icon::COMMAND,
        icon::COPY,
        icon::DOTS_THREE,
        icon::EYE,
        icon::FLOPPY_DISK,
        icon::FOLDER,
        icon::FOLDER_OPEN,
        icon::GEAR,
        icon::GLOBE,
        icon::MAGNIFYING_GLASS,
        icon::MOON,
        icon::SUN,
        icon::TRASH,
        icon::WARNING,
    ];
}
