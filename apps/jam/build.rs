//! Windows resources, and the build-time channel and version baked into the binary.
//!
//! `JAM_BUILD_CHANNEL=nightly-v1` selects the Launcher's nightly-v1 flavor: it must come
//! with an exact `JAM_VERSION` feed identity (`X.Y.Z-nightly.YYYYMMDD.<run>.<attempt>.g<sha12>`)
//! plus the matching `JAM_BUILD_SHA` and `JAM_BUILD_DATE`. Unset, empty or `stable`
//! is the stable build; anything else is a build error, so a runtime environment cannot promote it.
//!
//! The icon and VERSIONINFO go into `jam.exe` only. A missing resource compiler is a
//! warning, so a cross-compile from macOS or Linux still links, unless `JAM_REQUIRE_WINRES=1`
//! (set by the release workflow) turns it into an error.

#[path = "src/build_channel.rs"]
mod build_channel;

fn die(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=JAM_BUILD_CHANNEL");
    println!("cargo:rerun-if-env-changed=JAM_VERSION");
    println!("cargo:rerun-if-env-changed=JAM_OVERRIDE_VERSION");
    println!("cargo:rerun-if-env-changed=JAM_BUILD_SHA");
    println!("cargo:rerun-if-env-changed=JAM_BUILD_DATE");
    println!("cargo:rustc-check-cfg=cfg(jam_nightly_v1)");
    let nightly = match std::env::var("JAM_BUILD_CHANNEL").as_deref() {
        Ok("nightly-v1") => {
            println!("cargo:rustc-cfg=jam_nightly_v1");
            true
        }
        Ok("stable" | "") | Err(std::env::VarError::NotPresent) => false,
        Ok(_) | Err(std::env::VarError::NotUnicode(_)) => die("unsupported JAM_BUILD_CHANNEL (expected stable or nightly-v1)"),
    };
    let built_version = if nightly {
        let prepared = std::env::var("JAM_VERSION").ok();
        let overridden = std::env::var("JAM_OVERRIDE_VERSION").ok();
        if let (Some(prepared), Some(overridden)) = (&prepared, &overridden)
            && prepared != overridden
        {
            die("JAM_VERSION and JAM_OVERRIDE_VERSION disagree");
        }
        let Some(version) = overridden.or(prepared) else {
            die("nightly-v1 requires an explicit JAM_VERSION feed identity");
        };
        if !build_channel::is_nightly_version(&version) {
            die("nightly-v1 requires JAM_VERSION to be X.Y.Z-nightly.YYYYMMDD.<run>.<attempt>.g<sha12>");
        }
        let sha = std::env::var("JAM_BUILD_SHA").unwrap_or_default();
        if sha.len() != 40 || !sha.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            die("nightly-v1 requires JAM_BUILD_SHA to be the 40-hex source commit");
        }
        if build_channel::nightly_commit(&version) != Some(&sha[..12]) {
            die("JAM_VERSION names a different commit than JAM_BUILD_SHA");
        }
        let date = std::env::var("JAM_BUILD_DATE").unwrap_or_default();
        let digits: Vec<char> = date.chars().filter(|c| c.is_ascii_digit()).collect();
        if date.len() != 10 || date.as_bytes()[4] != b'-' || date.as_bytes()[7] != b'-' || digits.iter().collect::<String>() != date.replace('-', "") {
            die("nightly-v1 requires JAM_BUILD_DATE as YYYY-MM-DD");
        }
        if build_channel::nightly_date_digits(&version) != Some(&date.replace('-', "")) {
            die("JAM_VERSION names a different date than JAM_BUILD_DATE");
        }
        println!("cargo:rustc-env=JAM_NIGHTLY_COMMIT={sha}");
        println!("cargo:rustc-env=JAM_BUILD_DATE={date}");
        version
    } else {
        std::env::var("CARGO_PKG_VERSION").unwrap_or_default()
    };
    println!("cargo:rustc-env=JAM_BUILT_VERSION={built_version}");

    println!("cargo:rerun-if-changed=../../assets/app-icon/jam.ico");
    println!("cargo:rerun-if-changed=../../assets/app-icon/jam-nightly.ico");
    println!("cargo:rerun-if-env-changed=JAM_REQUIRE_WINRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon(build_channel::windows_icon_path(nightly))
        .set("ProductName", if nightly { "jaM. Nightly" } else { "jaM." })
        .set("FileDescription", if nightly { "jaM. Nightly music workstation" } else { "jaM. music workstation" })
        .set("CompanyName", "Learning Machines LLC")
        .set("LegalCopyright", "Copyright (c) 2026 ArtCraft Team and the jaM. contributors. MIT OR Apache-2.0.")
        .set("OriginalFilename", "jam.exe")
        .set("InternalName", "jam");
    if nightly {
        // The Launcher verifies the PE ProductVersion against the exact feed identity, not FileVersion.
        res.set("ProductVersion", &built_version);
    }
    if let Err(e) = res.compile() {
        if std::env::var_os("JAM_REQUIRE_WINRES").is_some() {
            die(&format!("embedding Windows resources failed: {e}"));
        }
        println!("cargo:warning=jam.exe built without icon/version resources: {e}");
    }
}
