//! Installed plugins in the desktop app: the host crate loads them for the render, the interface's
//! thread makes and shows them, and the computer is looked through for them as the app starts.

use jam_ui_egui::PluginHost;

/// Makes the host what loads installed plugins, and the calling thread (the one eframe runs the
/// interface on) the one they are made on. Before the session is made: a project opened at the
/// start loads its plugins with it. Raises the open-files limit first: a plugin with a big sample
/// library goes past the usual one.
pub fn install() {
    match jam_plugins::open_files::raise() {
        Ok(Some((before, after))) => log::info!("open-files limit raised from {before} to {after}"),
        Ok(None) => {}
        // No log backend is up yet: say it where a launch from a terminal shows it. A stderr that
        // cannot be written to must not stop the start.
        Err(e) => {
            use std::io::Write as _;
            let _ = writeln!(std::io::stderr().lock(), "jam: open-files limit not raised as asked: {e}");
        }
    }
    jam_plugins::claim_main_thread();
    jam_plugins::install();
}

/// Wakes the interface when a plugin leaves it work, and looks for the installed plugins on a
/// thread of its own, each file in a process of its own: the picker lists them once they are
/// found, and Options ▸ Manage plugins looks again (`plugin.rescan`).
pub fn start(ctx: &egui::Context) {
    let waker = ctx.clone();
    jam_plugins::set_waker(move || waker.request_repaint());
    let ctx = ctx.clone();
    jam_engine::hosting::set_scanner(Box::new(move |folders| {
        let ctx = ctx.clone();
        let looked = std::thread::Builder::new().name("plugin scan".into()).spawn(move || {
            let exe = std::env::current_exe().unwrap_or_default();
            let more: Vec<std::path::PathBuf> = folders.into_iter().map(std::path::PathBuf::from).collect();
            let (found, skipped) = jam_plugins::scan::scan(&exe, &more, jam_engine::hosting::cache_path().as_deref());
            for why in &skipped {
                log::warn!("plugin left out: {why}");
            }
            jam_engine::hosting::finish_scan(found, skipped);
            ctx.request_repaint();
        });
        if let Err(e) = looked {
            jam_engine::hosting::finish_scan(Vec::new(), vec![format!("installed plugins were not looked for: {e}")]);
        }
    }));
    jam_engine::hosting::start_scan(jam_engine::prefs::stored().workspace.plugin_folders);
}

/// The app started only to look inside one plugin file (`--scan-plugin <file>`): prints what it
/// offers as one line of JSON for the app that asked.
pub fn answer(path: &str) {
    println!("{}", jam_plugins::scan::answer(std::path::Path::new(path)));
}

pub struct Plugins;

impl PluginHost for Plugins {
    fn idle(&mut self) {
        jam_plugins::idle();
    }

    fn open_editor(&mut self, handle: u64, title: &str) -> Result<(), String> {
        jam_plugins::open_editor(handle, title)
    }

    fn editor_open(&self, handle: u64) -> bool {
        jam_plugins::editor_open(handle)
    }

    fn stopped(&self, handle: u64) -> Option<String> {
        jam_plugins::stopped(handle)
    }
}
