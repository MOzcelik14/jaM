//! The app's look as framework data: the two library themes (`themes/*.json`) the preferences pick
//! between, the root env the preferences ask for, and the UI font stack. One style (flat faces with
//! tight corners, one accent for what is lit, on, chosen or playing) in three palettes that differ
//! only in colour: Charcoal, the default, cool slate greys with a violet accent (the app icon's
//! colour); Dark, the same deeper towards blue-black; Light, cool light greys with dark lettering
//! and a deeper violet. Nothing is sampled from any other application's screens (AGENTS.md §2).

use std::sync::{Arc, OnceLock};

use craft::audio::ui::meter::MeterLook;
use craft::theme::{AppSizes, ContrastChoice, ModeChoice, MotionChoice, Rgba, ThemeDef, ThemeId};
use craft::timeline::ui::{TimelineLook, TransportLook};
use craft::ui::buttons::{ActiveLook, PushButtonLook, TextToggleLook};
use craft::ui::controls::disclosure::SubmenuArrow;
use craft::ui::fonts::{EmbeddedFace, Emoji, FontRef, LanguageScripts, UiFonts, emoji_icon_font, noto_emoji};
use craft::ui::list::{ChosenOption, CommandHighlight};
use craft::ui::menu::{MenuIcons, MenuMnemonics, MenuShortcutType};
use craft::ui::pickers::PickListWidth;
use craft::ui::runtime::drag::DragBadgeLook;
use craft::ui::runtime::env::{RootEnv, Scale};
use craft::ui::style::ModalBackdrop;
use craft::ui::text::NumberEnter;
use craft::ui::value_drag::{DialDragAxes, DialDragModifiers, DialDragThreshold, DialLook, DialTravel, SliderCapLook};
use loopcraft_engine::Theme;
use loopcraft_engine::prefs::Prefs;

/// The piano roll's note colour groups after the first, which wears its channel's colour: one set
/// for every theme, apart in hue and light enough for dark lettering on them.
pub(crate) const NOTE_GROUPS: [Rgba; 15] = [
    Rgba::rgb(240, 110, 110),
    Rgba::rgb(244, 150, 92),
    Rgba::rgb(238, 196, 86),
    Rgba::rgb(206, 222, 96),
    Rgba::rgb(140, 214, 110),
    Rgba::rgb(96, 208, 150),
    Rgba::rgb(88, 206, 200),
    Rgba::rgb(96, 180, 236),
    Rgba::rgb(118, 142, 240),
    Rgba::rgb(152, 124, 246),
    Rgba::rgb(196, 120, 236),
    Rgba::rgb(236, 118, 204),
    Rgba::rgb(240, 128, 160),
    Rgba::rgb(176, 186, 200),
    Rgba::rgb(214, 170, 130),
];

/// Roboto Condensed (SIL OFL 1.1, see ATTRIBUTION.md), a variable font: one file gives both faces.
const UI_FONT: &[u8] = include_bytes!("../../../assets/fonts/RobotoCondensed-Variable.ttf");

/// The shared craft-fonts faces for other scripts; empty unless built with `CRAFT_FONTS_DIR` (build.rs).
static CRAFT_FONTS: &[EmbeddedFace] = include!(concat!(env!("OUT_DIR"), "/craft_fonts.rs"));

/// Charcoal: dark only, with its high-contrast values.
const CHARCOAL_FILE: &[u8] = include_bytes!("../themes/loopcraft-charcoal.json");
/// Dark and Light: one theme in its two modes.
const DESK_FILE: &[u8] = include_bytes!("../themes/loopcraft-desk.json");
/// The app's own base sizes over the size set's (a menu as narrow as its rows).
const SIZES_FILE: &[u8] = include_bytes!("../themes/loopcraft-sizes.json");

/// The parsed [`SIZES_FILE`], once.
fn sizes() -> Arc<AppSizes> {
    static SIZES: OnceLock<Arc<AppSizes>> = OnceLock::new();
    Arc::clone(SIZES.get_or_init(|| Arc::new(AppSizes::parse_or_default(SIZES_FILE))))
}

/// The font stack with the app face and the craft faces, for `embed::install`. Dense panels need
/// narrow letters, so Roboto Condensed leads the interface family; the medium weight of headers
/// and displays comes from the framework's text roles on the same variable face.
// `Emoji` is `#[non_exhaustive]`: outside its crate it is built by assigning fields.
#[allow(clippy::field_reassign_with_default)]
pub fn fonts<'a>(scripts: &'a dyn LanguageScripts) -> UiFonts<'a> {
    // The star that marks a favourite, which the app's face lacks: egui's monochrome emoji faces.
    let mut emoji = Emoji::default();
    emoji.monochrome = noto_emoji();
    let mut fonts = UiFonts::new(scripts).app_face("Roboto Condensed", egui::FontData::from_static(UI_FONT), &[FontRef::proportional()]);
    if let Some(icons) = emoji_icon_font() {
        fonts = fonts.app_face("emoji-icon-font", icons, &[FontRef::proportional()]);
    }
    fonts.emoji(emoji).craft_faces(CRAFT_FONTS)
}

/// The motion the preferences ask for: reduced, full, or (left unset) the system's.
pub fn motion(prefs: &Prefs) -> MotionChoice {
    match prefs.reduce_motion {
        Some(true) => MotionChoice::Reduced,
        Some(false) => MotionChoice::Full,
        None => MotionChoice::System,
    }
}

/// The root env the preferences ask for: the library theme and its mode, contrast, motion, scale,
/// no tooltips, and the app-wide looks (the drag badge's landing edge, the desk meter, the
/// sequencer transport). Contrast, motion and scale the user left unset follow the system's.
pub fn root_env(prefs: &Prefs, base: RootEnv) -> RootEnv {
    let (theme, dark) = library(prefs.theme);
    let mut env = base
        .mode(if dark { ModeChoice::Dark } else { ModeChoice::Light })
        .contrast(match prefs.high_contrast {
            Some(true) => ContrastChoice::High,
            Some(false) => ContrastChoice::Standard,
            None => ContrastChoice::System,
        })
        .tooltips(false);
    env.motion = motion(prefs);
    env.sizes = sizes();
    env = match prefs.ui_scale {
        Some(scale) => env.scale(Scale::new(scale as f32)),
        // The OS text scale, 1 where it gives none.
        None => env.system_scale(),
    };
    if let Some(theme) = theme {
        env = env.library_theme(Arc::clone(theme));
    }
    // Enter in a number field first ends the typing; the next one answers the dialog around it.
    env.values.set(NumberEnter::EndsEdit);
    // Escape in a field gives the keyboard back to the window (the typing keyboard, the shortcuts), as it always did.
    env.escape_leaves_fields = true;
    // The arrangement, piano roll and sample editor share the music timeline surfaces.
    env.values.set(TimelineLook::Music);
    env.values.set(DragBadgeLook::Status).set(MeterLook::Desk).set(TransportLook::Sequencer);
    env.values.set(DialLook::Knob).set(DialTravel::Fixed(140)).set(SliderCapLook::Ridged);
    // A knob follows only the vertical part of a drag. Shift gives fine pointer control.
    env.values.set(DialDragAxes::VerticalClamped).set(DialDragModifiers::ShiftFine).set(DialDragThreshold::Desktop);
    // One accent for what is on: an on key, tool or picked segment is a solid accent tile.
    env.values.set(ActiveLook::Solid);
    // A filled face separates idle actions without boxing every label in a bright outline.
    if prefs.high_contrast != Some(true) {
        env.values.set(PushButtonLook::Filled).set(TextToggleLook::default().filled());
    }
    // Prompts and dialogs stand on their own shadow; the window behind them is not dimmed.
    env.values.set(ModalBackdrop::Clear);
    // Quiet text menus: the hover tint (no accent fill), no row icons, slanted dim shortcuts, no
    // underlined letters, a stroked `›` for a submenu; pick lists mark their choice with a radio
    // and are as wide as their rows.
    env.values
        .set(CommandHighlight::Hover)
        .set(MenuIcons::Hidden)
        .set(MenuShortcutType::Slanted)
        .set(MenuMnemonics::Hidden)
        .set(SubmenuArrow::Chevron)
        .set(ChosenOption::Radio)
        .set(PickListWidth::Content);
    env
}

/// The parsed def and dark flag of a theme, for the theme chips.
// PLAN: `Option` because a theme file that fails to parse has no def; settings-performance-w5 shows the framework's default look for `None`.
pub(crate) fn def(theme: Theme) -> Option<(&'static ThemeDef, bool)> {
    let (def, dark) = library(theme);
    def.map(|def| (def.as_ref(), dark))
}

/// The one map from the preference to a library theme and whether it shows in dark mode. A theme
/// whose file fails to parse has none: the root env then keeps the framework's own default theme.
fn library(theme: Theme) -> (Option<&'static Arc<ThemeDef>>, bool) {
    static CHARCOAL: OnceLock<Option<Arc<ThemeDef>>> = OnceLock::new();
    static DESK: OnceLock<Option<Arc<ThemeDef>>> = OnceLock::new();
    match theme {
        Theme::Charcoal => (CHARCOAL.get_or_init(|| parsed(CHARCOAL_FILE)).as_ref(), true),
        Theme::Dark => (DESK.get_or_init(|| parsed(DESK_FILE)).as_ref(), true),
        Theme::Light => (DESK.get_or_init(|| parsed(DESK_FILE)).as_ref(), false),
    }
}

/// The theme in `bytes`; a file that fails to parse (which the tests below rule out) gives the
/// suite's default theme, so the app still opens in a complete look.
fn parsed(bytes: &[u8]) -> Option<Arc<ThemeDef>> {
    let own = craft::theme::format::parse(bytes).map(|file| file.theme).ok();
    let theme = own.or_else(|| craft::theme::builtins().iter().find(|t| t.id == ThemeId::suite_default()).cloned());
    theme.map(Arc::new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::ui::fonts::{I18nScripts, SystemFonts};

    #[test]
    fn every_symbol_the_interface_letters_with_has_a_glyph() {
        let ctx = egui::Context::default();
        // The app's own faces only: what the installed fonts of the machine running the test have says nothing.
        fonts(&I18nScripts).system_fonts(SystemFonts::Off).install(&ctx);
        // Fonts set in a pass are there from the next one.
        for _ in 0..2 {
            ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        }
        // Every character outside ASCII in the interface's lettering.
        let symbols = "\u{b0}\u{b1}\u{b7}\u{d7}\u{e9}\u{2013}\u{2014}\u{2022}\u{2026}\u{2212}\u{2605}";
        let face = egui::FontId::new(12.0, FontRef::proportional().family());
        let missing: String = symbols.chars().filter(|c| !ctx.fonts_mut(|fonts| fonts.has_glyph(&face, *c))).collect();
        assert!(missing.is_empty(), "no glyph for {:?} in {face:?}", missing.escape_unicode().to_string());
    }

    /// The favourite star and a Japanese name lay out with the faces the build embedded, with
    /// craft-fonts (`CRAFT_FONTS_DIR`, how releases and the look captures build) or without:
    /// a missing glyph would panic here, as it does under egui_kittest.
    #[test]
    fn the_star_and_names_in_other_scripts_lay_out_with_the_embedded_faces() {
        let ctx = egui::Context::default();
        ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Panic);
        fonts(&I18nScripts).system_fonts(SystemFonts::Off).install(&ctx);
        let text = if CRAFT_FONTS.is_empty() { "\u{2605} Lead" } else { "\u{2605} \u{97f3}\u{697d}" };
        for _ in 0..3 {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.label(text);
                ui.label(egui::RichText::new(text).font(egui::FontId::new(12.0, FontRef::proportional().family())));
            })
            .textures_delta
            .clear();
        }
    }

    /// The app draws its favourite star in the plugin manager under egui_kittest, which panics on
    /// a glyph no face has, with the faces the build embedded.
    #[test]
    fn the_plugin_managers_favourite_star_draws_in_the_running_app() {
        let mut rig = crate::rig::Rig::with(loopcraft_engine::Session::default(), 0.25);
        rig.run("options.plugins", serde_json::json!({"open": true}));
        rig.click("plugins.sampler.favorite");
        rig.frames(3);
        assert!(rig.has("plugins.sampler.favorite"), "the plugin manager stays open with its star");
    }

    /// The app's sizes file names only base values the size set has, in range: a bad one would
    /// be dropped silently at run time.
    #[test]
    fn the_app_sizes_file_parses() {
        let sizes = AppSizes::parse(SIZES_FILE).unwrap_or_else(|errors| panic!("loopcraft-sizes.json does not parse:\n{errors}"));
        assert!(!sizes.is_empty(), "the sizes file sets its overrides");
    }

    #[test]
    fn lettering_and_marks_stand_out_from_what_they_are_on_in_every_theme() {
        for (name, bytes) in [("loopcraft-charcoal.json", CHARCOAL_FILE), ("loopcraft-desk.json", DESK_FILE)] {
            let file = match craft::theme::format::parse(bytes) {
                Ok(file) => file,
                Err(errors) => panic!("{name} does not parse:\n{errors}"),
            };
            // Every mode the theme has, in standard and high contrast, compact and comfortable.
            let report = craft::theme::report::contrast_report(&file.theme);
            assert!(!report.appearances.is_empty(), "{name}: the sweep resolved no appearance");
            for appearance in &report {
                assert!(appearance.warnings.is_empty(), "{name}, {}: {:?}", appearance.label(), appearance.warnings);
            }
        }
    }
}
