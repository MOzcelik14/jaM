//! Optional build input: with `CRAFT_FONTS_DIR=<absolute path to a storytold/craft-fonts checkout>`,
//! embed its sans faces as fallbacks behind Roboto Condensed, so names typed in other scripts
//! (Japanese, Chinese, Korean, Arabic, Hebrew, Thai, Devanagari, Georgian, symbols) are drawn
//! instead of boxes. Unset, the table is empty and LoopCraft uses its own font alone. craft-fonts is
//! never a Cargo dependency (craftrules standards/fonts.md); release builds set
//! `CRAFT_FONTS_REQUIRED=1`. The web build embeds none: it has a size budget.

mod i18n_build;

/// The faces for names in other scripts, in fallback order: Japanese before Chinese, so shared Han
/// characters take Japanese forms.
const FAMILIES: &[&str] = &[
    "BIZ UDPGothic",
    "Noto Sans CJK SC",
    "NanumGothic",
    "Noto Sans Arabic",
    "Noto Sans Hebrew",
    "Noto Sans Thai",
    "Noto Sans Devanagari",
    "Noto Sans Georgian",
    "Noto Sans Symbols",
    "Noto Sans Symbols 2",
];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    i18n_build::embed();
    if craft_fonts_build::target_is_wasm() {
        // The web build embeds none (size budget), even when CRAFT_FONTS_REQUIRED=1 is set for desktop CI.
        let Some(out_dir) = std::env::var_os("OUT_DIR") else {
            println!("cargo::error=OUT_DIR is unset");
            return;
        };
        if let Err(e) = std::fs::write(std::path::Path::new(&out_dir).join("craft_fonts.rs"), "&[]\n") {
            println!("cargo::error=write craft_fonts.rs: {e}");
        }
        return;
    }
    let embedded = craft_fonts_build::Embed::documents(FAMILIES).filter(|face| face.style == "Regular").write("craft_fonts.rs");
    if let Err(e) = embedded {
        println!("cargo::error={e}");
    }
}
