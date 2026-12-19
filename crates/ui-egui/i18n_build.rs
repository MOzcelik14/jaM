//! Optional shared translation catalogs, embedded at build time from `CRAFT_I18N_DIR`.

use std::fmt::Write as _;
use std::path::Path;

/// Collects `locales/<locale>/loopcraft.tsv` (and `common.tsv`) from `dir`, returning the Rust source
/// for `OUT_DIR/craft_i18n.rs`.
pub fn collect(dir: Option<&Path>, required: bool) -> Result<String, String> {
    let mut source = String::from("pub static CRAFT_I18N: &craft_i18n::Embedded = &[\n");
    let finish = |mut s: String| {
        s.push_str("];\n");
        s
    };

    let Some(dir) = dir else {
        let bundled = std::env::var_os("CARGO_MANIFEST_DIR").map(std::path::PathBuf::from);
        if let Some(manifest) = bundled {
            if manifest.join("locales").is_dir() {
                return collect(Some(&manifest), required);
            }
        }
        if required {
            return Err("CRAFT_I18N_REQUIRED=1 requires CRAFT_I18N_DIR".into());
        }
        return Ok(finish(source));
    };

    if !dir.is_absolute() {
        return Err("CRAFT_I18N_DIR must be an absolute path".into());
    }

    let locales = dir.join("locales");
    println!("cargo::rerun-if-changed={}", locales.display());
    let entries = std::fs::read_dir(&locales).map_err(|e| format!("{}: {e}", locales.display()))?;

    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            paths.push(entry.path());
        }
    }
    paths.sort();

    let mut count = 0;
    let mut catalogs = Vec::new();

    for path in paths {
        println!("cargo::rerun-if-changed={}", path.display());
        let app = path.join("loopcraft.tsv");
        if !app.is_file() {
            continue;
        }

        let locale = path.file_name().and_then(|n| n.to_str()).ok_or("non-UTF-8 locale")?;
        let common = path.join("common.tsv");
        let embed = |file: &Path| -> Result<(String, &'static str), String> {
            let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
            let name = file.to_str().ok_or("non-UTF-8 catalog path")?;
            println!("cargo::rerun-if-changed={name}");
            Ok((format!("include_str!({name:?})"), Box::leak(text.into_boxed_str())))
        };

        let (shared, shared_text) = if common.is_file() { embed(&common)? } else { ("\"\"".into(), "") };
        let (app, app_text) = embed(&app)?;
        let code: &'static str = Box::leak(locale.to_owned().into_boxed_str());
        catalogs.push((code, shared_text, app_text));
        let _ = writeln!(source, "    ({locale:?}, {shared}, {app}),");
        count += 1;
    }

    if count == 0 {
        if let Some(manifest) = std::env::var_os("CARGO_MANIFEST_DIR").map(std::path::PathBuf::from) {
            if manifest != dir && manifest.join("locales").is_dir() {
                return collect(Some(&manifest), required);
            }
        }
        if required {
            return Err("no LoopCraft translation catalogs found".into());
        }
    }

    let (runtime, mut problems) = craft_i18n::I18n::new(Box::leak(catalogs.into_boxed_slice()), &[]);
    problems.extend(runtime.check_all());
    if !problems.is_empty() {
        return Err(format!("invalid translation catalogs in {}: {}", locales.display(), problems.join("; ")));
    }

    Ok(finish(source))
}

/// Writes `OUT_DIR/craft_i18n.rs`, warning on optional failures or erroring when required.
pub fn embed() {
    println!("cargo::rerun-if-env-changed=CRAFT_I18N_DIR");
    println!("cargo::rerun-if-env-changed=CRAFT_I18N_REQUIRED");
    let dir = std::env::var_os("CRAFT_I18N_DIR").map(std::path::PathBuf::from);
    let required = std::env::var("CRAFT_I18N_REQUIRED").is_ok_and(|v| v == "1");
    let out_dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default());
    let source = match collect(dir.as_deref(), required) {
        Ok(embedded) => embedded,
        Err(error) => {
            if required {
                println!("cargo::error={error}");
            } else {
                println!("cargo::warning=building without craft-i18n: {error}");
            }
            String::from("pub static CRAFT_I18N: &craft_i18n::Embedded = &[];\n")
        }
    };

    let out = out_dir.join("craft_i18n.rs");
    if let Err(error) = std::fs::write(&out, source) {
        println!("cargo::error=writing {}: {error}", out.display());
    }
}
