//! Check explicit file requests before either the local session or the UI bridge sees them.
use craft_mcp::roots::{Access, Roots};
use loopcraft_automation::Backend;
use serde_json::Value;
use std::path::Path;

pub(crate) struct Scoped {
    pub(crate) backend: Box<dyn Backend>,
    pub(crate) roots: Roots,
}

impl Backend for Scoped {
    fn call(&mut self, method: &str, request: &Value) -> Result<Value, String> {
        let (id, params) = match method {
            "engine.execute" => (request["command"].as_str().unwrap_or_default(), &request["params"]),
            _ => (method, request),
        };
        if id == "script.run" {
            return Err("Use the headless server for scripts. The running app cannot check each nested command against the bridge's file grants.".into());
        }
        check(&self.roots, id, params)?;
        self.backend.call(method, request)
    }
}

pub(crate) fn check(roots: &Roots, id: &str, params: &Value) -> Result<(), String> {
    let write =
        id.starts_with("file.export") || matches!(id, "file.save" | "file.saveAs" | "ui.screenshot" | "preset.save" | "channel.saveState" | "mixer.saveState");
    if matches!(id, "file.save" | "file.saveAs") && !params["path"].is_string() {
        return Err("An agent must specify a destination inside its write root.".into());
    }
    if matches!(
        id,
        "file.saveNewVersion"
            | "file.revert"
            | "file.saveAsTemplate"
            | "file.recover"
            | "file.backups"
            | "browser.search"
            | "preset.save"
            | "script.save"
            | "script.list"
    ) || (id.starts_with("script.") && params["name"].is_string())
    {
        return Err(format!("{id} uses implicit paths outside the agent's file grants"));
    }
    if id == "audio.batch" && !(params["folder"].is_string() && params["out"].is_string()) {
        return Err("Specify both the input folder and the output folder for a batch.".into());
    }
    for (key, access) in [
        ("path", if write { Access::Write } else { Access::Read }),
        ("soundfont", Access::Read),
        ("sample", Access::Read),
        ("folder", Access::Read),
        ("out", Access::Write),
    ] {
        if let Some(path) = params[key].as_str() {
            roots.check(Path::new(path), access).map_err(|e| e.to_string())?;
        }
    }
    // A preset is named, not given as a path: its file, and the files it plays, are read all the same.
    let preset = match id {
        "channel.add" | "mixer.addEffect" => params["preset"].as_str().map(|name| (Some(params["kind"].as_str().unwrap_or("sampler")), name)),
        // An effect run over the sample editor's audio, unless a mixer slot gives it as it is set.
        "audio.op" if params["insert"].is_null() => params["preset"].as_str().filter(|name| !name.is_empty()).map(|name| (params["kind"].as_str(), name)),
        "preset.apply" => params["name"].as_str().map(|name| (params["kind"].as_str(), name)),
        _ => None,
    };
    if let Some((kind, name)) = preset {
        loopcraft_engine::userpresets::check_reads(kind, name, |path| {
            roots.check(path, Access::Read).map_err(|e| loopcraft_engine::Error::BadParam(e.to_string()))?;
            Ok(())
        })
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_preset_is_held_to_the_read_roots() {
        loopcraft_engine::scope::isolate();
        let dir = std::env::temp_dir().join(format!("loopcraft-cli-{}-preset-grants", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (read, other) = (dir.join("read"), dir.join("other"));
        std::fs::create_dir_all(&read).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        loopcraft_engine::autosave::set_data_dir(read.join("data"));
        let mut session = loopcraft_engine::Session::default();
        for (name, sample) in [("Near", read.join("a.wav")), ("Far", other.join("a.wav"))] {
            session.execute("channel.add", &json!({"kind": "sampler", "sample": sample})).unwrap();
            session.execute("preset.save", &json!({"name": name})).unwrap();
        }
        session.execute("mixer.addEffect", &json!({"insert": 1, "kind": "reverb"})).unwrap();
        session.execute("preset.save", &json!({"insert": 1, "slot": 0, "name": "Mine"})).unwrap();
        let roots = Roots::required(std::slice::from_ref(&read), std::slice::from_ref(&read)).unwrap();
        let elsewhere = Roots::required(std::slice::from_ref(&other), std::slice::from_ref(&other)).unwrap();

        for (command, key) in [("channel.add", "preset"), ("preset.apply", "name")] {
            assert!(check(&roots, command, &json!({key: "near"})).is_ok(), "{command}");
            assert!(check(&roots, command, &json!({key: "Far"})).is_err(), "{command}: its sample is outside");
        }
        let effect = json!({"kind": "reverb", "preset": "Mine"});
        assert!(check(&roots, "mixer.addEffect", &effect).is_ok());
        assert!(check(&elsewhere, "mixer.addEffect", &effect).is_err(), "the preset file is outside");
        let render = json!({"op": "effect", "kind": "reverb", "preset": "Mine"});
        assert!(check(&roots, "audio.op", &render).is_ok());
        assert!(check(&elsewhere, "audio.op", &render).is_err(), "the sample editor reads the preset file too");
        assert!(check(&elsewhere, "audio.op", &json!({"op": "effect", "kind": "reverb", "preset": ""})).is_ok(), "no preset is named");
        assert!(check(&elsewhere, "mixer.addEffect", &json!({"kind": "delay", "preset": "Slapback"})).is_ok(), "a factory preset reads no file");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
