//! jaM.-specific nightly profile specification for `craft-nightly`.

use std::ffi::OsString;
use std::path::PathBuf;

use craft_nightly::AppProfileSpec;

use crate::build_flavor::{APP_ID as STABLE_PACKAGE_ID, NIGHTLY_PACKAGE_ID};

/// Canonical lowercase app identifier shared with ArtCraft Launcher.
pub const APP_ID: &str = "jam";

const PROFILE_FOLDERS: &[&str] = &["templates", "scripts", "presets", "logs"];

/// Returns jaM.'s [`AppProfileSpec`] populated from the current process environment.
pub fn spec() -> AppProfileSpec {
    spec_with_env(&|key| std::env::var_os(key))
}

fn spec_with_env(env: &impl Fn(&str) -> Option<OsString>) -> AppProfileSpec {
    AppProfileSpec {
        app_id: APP_ID,
        display_name: "jaM.",
        stable_dir_names: &["jam", "jaM."],
        stable_package_id: STABLE_PACKAGE_ID,
        nightly_package_id: NIGHTLY_PACKAGE_ID,
        profile_root_env: None,
        forbidden_env_vars: &["JAM_CONFIG_DIR"],
        portable_markers: &["portable.txt"],
        folder_only_entries: PROFILE_FOLDERS,
        extra_forbidden_roots: extra_forbidden_roots(env),
    }
}

fn non_empty_abs(env: &impl Fn(&str) -> Option<OsString>, key: &str) -> Option<PathBuf> {
    let value = env(key)?;
    if value.is_empty() {
        return None;
    }
    let path = PathBuf::from(value);
    path.is_absolute().then_some(path)
}

fn extra_forbidden_roots(env: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = non_empty_abs(env, "LOCALAPPDATA") {
            roots.push(local.join("Programs").join("ArtCraft").join("jaM."));
        }
        for key in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = non_empty_abs(env, key) {
                roots.push(base.join("jaM."));
                roots.push(base.join("ArtCraft").join("jaM."));
            }
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        roots.extend(["/usr/bin/jam", "/usr/local/bin/jam", "/opt/jam"].map(PathBuf::from));
        if let Some(home) = non_empty_abs(env, "HOME") {
            roots.push(home.join(".var/app/com.prism.jam"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = non_empty_abs(env, "HOME") {
            let library = home.join("Library");
            roots.push(library.join("Preferences/jaM..plist"));
            roots.push(library.join("Preferences/com.prism.jam.plist"));
            roots.push(library.join("Saved Application State/com.prism.jam.savedState"));
            roots.push(home.join("Applications/jaM..app"));
        }
        roots.push(PathBuf::from("/Applications/jaM..app"));
    }
    #[cfg(not(any(unix, target_os = "windows")))]
    let _ = env;
    roots
}

#[cfg(test)]
mod tests {
    use super::{APP_ID, PROFILE_FOLDERS, non_empty_abs, spec, spec_with_env};
    use craft_nightly::{BuildFlavor, ProfileError, validate_and_prepare_root};
    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Fixture {
        root: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = loop {
                let candidate = std::env::temp_dir().join(format!("jam-profile-policy-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
                match std::fs::create_dir(&candidate) {
                    Ok(()) => break std::fs::canonicalize(candidate).unwrap(),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("cannot create owned fixture: {error}"),
                }
            };
            Self { root }
        }

        fn path(&self) -> &Path {
            &self.root
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn failed_profile_preparation_does_not_start_with_stable() {
        let tmp = Fixture::new();
        let root = tmp.path().join("not-a-directory");
        std::fs::write(&root, b"an ordinary file").unwrap();
        let argv = craft_nightly::launch_arguments(&root, &[]);
        let result = crate::launch_profile::prepare_launch(BuildFlavor::NightlyV1, argv);
        assert!(matches!(result, Err(ProfileError::NotADirectory(_))));
        assert_eq!(std::fs::read(&root).unwrap(), b"an ordinary file");
    }

    #[test]
    fn jam_profile_spec_preserves_fencing_configuration() {
        let spec = spec();
        assert_eq!(spec.app_id, APP_ID);
        assert_eq!(spec.display_name, "jaM.");
        assert_eq!(spec.stable_dir_names, &["jam", "jaM."]);
        assert_eq!(spec.stable_package_id, "com.prism.jam");
        assert_eq!(spec.nightly_package_id, "com.prism.jam.nightly");
        assert_eq!(spec.profile_root_env, None);
        assert_eq!(spec.forbidden_env_vars, &["JAM_CONFIG_DIR"]);
        assert_eq!(spec.portable_markers, &["portable.txt"]);
        assert_eq!(spec.folder_only_entries, PROFILE_FOLDERS);
    }

    #[test]
    fn extra_forbidden_roots_include_platform_boundaries() {
        let fixture = Fixture::new();
        let home = fixture.path().join("home");
        let mut env = BTreeMap::<String, OsString>::new();
        env.insert("HOME".into(), home.clone().into_os_string());
        #[cfg(target_os = "windows")]
        {
            env.insert("LOCALAPPDATA".into(), fixture.path().join("local").into_os_string());
            env.insert("ProgramFiles".into(), fixture.path().join("ProgramFiles").into_os_string());
        }
        let spec = spec_with_env(&|key| env.get(key).cloned());
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            assert!(spec.extra_forbidden_roots.contains(&PathBuf::from("/usr/bin/jam")));
            assert!(spec.extra_forbidden_roots.contains(&PathBuf::from("/usr/local/bin/jam")));
            assert!(spec.extra_forbidden_roots.contains(&PathBuf::from("/opt/jam")));
            assert!(spec.extra_forbidden_roots.contains(&home.join(".var/app/com.prism.jam")));
        }
        #[cfg(target_os = "macos")]
        {
            assert!(spec.extra_forbidden_roots.contains(&home.join("Library/Preferences/jaM..plist")));
            assert!(spec.extra_forbidden_roots.contains(&home.join("Library/Preferences/com.prism.jam.plist")));
            assert!(spec.extra_forbidden_roots.contains(&home.join("Library/Saved Application State/com.prism.jam.savedState")));
            assert!(spec.extra_forbidden_roots.contains(&home.join("Applications/jaM..app")));
            assert!(spec.extra_forbidden_roots.contains(&PathBuf::from("/Applications/jaM..app")));
        }
        #[cfg(target_os = "windows")]
        {
            assert!(spec.extra_forbidden_roots.contains(&fixture.path().join("local").join("Programs").join("ArtCraft").join("jaM.")));
            assert!(spec.extra_forbidden_roots.contains(&fixture.path().join("ProgramFiles").join("jaM.")));
            assert!(spec.extra_forbidden_roots.contains(&fixture.path().join("ProgramFiles").join("ArtCraft").join("jaM.")));
        }
    }

    #[test]
    fn nightly_profile_creates_reopens_and_enforces_folder_only_entries() {
        let fixture = Fixture::new();
        let spec = spec();
        let private = fixture.path().join("nightly-reopen");

        assert_eq!(validate_and_prepare_root(&private, &spec).unwrap(), private);
        for name in ["prefs.json", "plugins.json", "library.json"] {
            std::fs::write(private.join(name), b"saved profile data").unwrap();
        }
        for name in PROFILE_FOLDERS {
            std::fs::create_dir(private.join(name)).unwrap();
        }
        assert_eq!(validate_and_prepare_root(&private, &spec).unwrap(), private);
        assert_eq!(std::fs::read(private.join("prefs.json")).unwrap(), b"saved profile data");

        for name in PROFILE_FOLDERS {
            let path = private.join(name);
            std::fs::remove_dir(&path).unwrap();
            std::fs::write(&path, b"not a directory").unwrap();
            assert!(matches!(validate_and_prepare_root(&private, &spec), Err(ProfileError::ExpectedDirectoryEntry(_))), "{name} must stay a directory");
            std::fs::remove_file(&path).unwrap();
            std::fs::create_dir(&path).unwrap();
        }
    }

    #[test]
    fn non_empty_abs_accepts_only_non_empty_absolute_paths() {
        let mut env = BTreeMap::<String, OsString>::new();
        let abs = if cfg!(windows) { r"C:\Program Files" } else { "/opt/jam" };
        env.insert("EMPTY".into(), OsString::new());
        env.insert("REL".into(), OsString::from("relative/path"));
        env.insert("ABS".into(), OsString::from(abs));
        let lookup = |key: &str| env.get(key).cloned();

        assert_eq!(non_empty_abs(&lookup, "MISSING"), None);
        assert_eq!(non_empty_abs(&lookup, "EMPTY"), None);
        assert_eq!(non_empty_abs(&lookup, "REL"), None);
        assert_eq!(non_empty_abs(&lookup, "ABS"), Some(PathBuf::from(abs)));
    }
}
