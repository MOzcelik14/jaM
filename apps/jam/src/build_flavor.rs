//! Build-time channel is distinct from a launch selector. A runtime environment cannot promote a
//! stable build.

use std::ffi::OsString;

pub use craft_nightly::BuildFlavor;

pub const APP_ID: &str = "com.prism.jam";
pub const NIGHTLY_APP_ID: &str = "com.prism.jam.nightly-v1";
pub const NIGHTLY_PACKAGE_ID: &str = "com.prism.jam.nightly";

pub const COMPILED: BuildFlavor = if cfg!(jam_nightly_v1) { BuildFlavor::NightlyV1 } else { BuildFlavor::Stable };

/// The version baked in by `build.rs`: the workspace version for stable, the exact feed identity
/// for nightly.
pub const VERSION: &str = env!("JAM_BUILT_VERSION");

/// The plain `jam --version` line for stable builds.
pub const STABLE_VERSION_LINE: &str = concat!("jam ", env!("CARGO_PKG_VERSION"));

/// The packaging/version probe must work even when no profile location can be resolved.
pub fn version_query(args: &[OsString]) -> bool {
    matches!(args, [arg] if arg == "--version" || arg == "-V")
}

/// The line `--version` prints: `jaM. <version> (nightly-v1)` for nightly, stable's own form
/// otherwise.
pub fn version_line(flavor: BuildFlavor, stable: &str, version: &str) -> String {
    match flavor {
        BuildFlavor::Stable => stable.to_owned(),
        BuildFlavor::NightlyV1 => format!("jaM. {version} (nightly-v1)"),
    }
}

#[cfg(test)]
mod tests {
    use super::{BuildFlavor, COMPILED, VERSION, version_line, version_query};
    use std::path::{Path, PathBuf};

    #[test]
    fn nightly_build_self_isolates_on_direct_launch_without_launcher_flags() {
        let expected = craft_nightly::canonical_profile_root(crate::profile_root::APP_ID).unwrap();
        let launch = crate::launch_profile::parse_startup(BuildFlavor::NightlyV1, Vec::new()).unwrap();
        assert_eq!(launch.profile, craft_nightly::Profile::NightlyV1(expected));
        assert!(launch.passthrough_args.is_empty());
    }

    #[test]
    fn stable_flavor_rejects_nightly_flags_while_nightly_accepts_them() {
        let root = if cfg!(windows) { r"C:\NightlyData\profiles\jam" } else { "/nightly-data/profiles/jam" };
        let nightly_args = craft_nightly::launch_arguments(Path::new(root), &[]);

        let stable = crate::launch_profile::parse_startup(BuildFlavor::Stable, Vec::new()).unwrap();
        assert_eq!(stable.profile, craft_nightly::Profile::Stable);

        let stable_with_flags = crate::launch_profile::parse_startup(BuildFlavor::Stable, nightly_args.clone());
        assert!(matches!(stable_with_flags, Err(craft_nightly::ProfileError::NightlyFlagsInStableBuild)));

        let nightly = crate::launch_profile::parse_startup(BuildFlavor::NightlyV1, nightly_args).unwrap();
        assert_eq!(nightly.profile, craft_nightly::Profile::NightlyV1(PathBuf::from(root)));
    }

    #[test]
    fn nightly_version_query_is_unambiguous_and_never_reinterprets_file_arguments() {
        let version = "0.1.1-nightly.20261202.17.1.gabcdef012345";
        assert_eq!(version_line(BuildFlavor::Stable, "jam 0.1.1", version), "jam 0.1.1");
        assert_eq!(version_line(BuildFlavor::NightlyV1, "jam 0.1.1", version), format!("jaM. {version} (nightly-v1)"));
        assert!(version_query(&["--version".into()]));
        assert!(version_query(&["-V".into()]));
        assert!(!version_query(&["--".into(), "--version".into()]));
        assert!(!version_query(&[]));
    }

    #[test]
    fn the_compiled_version_is_the_flavor_s_own() {
        match COMPILED {
            BuildFlavor::Stable => assert_eq!(VERSION, env!("CARGO_PKG_VERSION")),
            BuildFlavor::NightlyV1 => {
                assert!(crate::build_channel::is_nightly_version(VERSION), "{VERSION}")
            }
        }
    }
}
