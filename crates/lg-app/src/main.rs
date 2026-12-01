#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() -> eframe::Result {
    // the plug-in scanner: Studio runs itself to look at one plug-in file (lg_host::scan)
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--scan-plugin") {
        lg_host::scan::child_main(&args[2..]);
    }
    // the audio engine's load and parallel/serial match on synthetic projects (partrack.rs)
    if args.get(1).is_some_and(|a| a == "--engine-check") {
        std::process::exit(if lg_app::audio::partrack::engine_check() { 0 } else { 1 });
    }
    // import a sound pack headless and print what registered (soundpacks.rs)
    if args.get(1).is_some_and(|a| a == "--pack-check") {
        std::process::exit(args.get(2).map_or(2, |p| lg_app::soundpacks::check(std::path::Path::new(p))));
    }
    lg_app::run()
}
