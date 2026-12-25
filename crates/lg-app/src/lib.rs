//! Bramble Studio (working name): a music app modelled 1-1 on Logic Pro, opening Logic's own
//! projects. The window, its parts and their behaviour follow the Logic research
//! (logic-research: menus, key commands, screenshots); the files are read by lg-core.

/// The app's working name, as shown in its menus, windows and help tags. (Commands, file
/// formats and folders keep "Bramble Studio" inside, so nothing saved changes.)
pub const APP_NAME: &str = "Echoes Pro Studio";

/// `text` with the app's old display name swapped for the working name.
pub fn shown_name(text: &str) -> String {
    text.replace("Bramble Studio", APP_NAME)
}

pub mod stackbus;
pub mod uiscale;
pub mod irasset;
pub mod projpreview;
pub mod surflearn;
pub mod allfiles;
pub mod allfilters;
pub mod lgpopover;
pub mod app;
#[cfg(test)]
mod issue_checks;
#[cfg(test)]
mod ui_snap_tests;
pub mod arp;
pub mod arpzones;
pub mod midifxviz;
pub mod arrmarks;
pub mod chordtrk;
pub mod regconvert;
pub mod beatmapping;
pub mod globalclip;
pub mod stmulti;
pub mod tempointerp;
pub mod stextra;
pub mod wavtempo;
pub mod arrange8;
pub mod arrange10;
pub mod rulerunits;
mod arranging;
pub mod audio;
pub mod audiotrace;
pub mod rtprio;
pub mod chase;
pub mod audioedit;
pub mod ateselect;
pub mod llmulti;
pub mod autohdr;
pub mod hdrcheck;
pub mod spsplit;
mod automation;
mod autoext;
mod ateauto;
mod spx;
mod spplus;
mod tempogroup;
mod samplerprefs;
mod recthin;
mod rowcolors;
mod outtrack;
mod scoresyms;
mod scoremulti;
mod scoreregion;
mod scorefin;
mod scorebar;
mod recentalt;
mod stmidi;
mod menuroute;
mod hiddennotes;
mod soundlibask;
mod soundsfetch;
mod stdownmix;
mod undohist;
pub mod browser;
mod chrome;
mod controlbar;
pub mod demo;
mod dialogs;
pub mod envhub;
pub mod envwin;
pub mod envsysex;
pub mod envx;
pub mod metroset;
pub mod midictl;
pub mod midiout;
pub mod movie;
pub mod videosync;
pub mod surfaces;
pub mod surfext;
pub mod surfgrp;
pub mod artichead;
pub mod snap28;
pub mod snap29;
pub mod b28c;
pub mod moveout;
pub mod surfmodes;
pub mod surflaunch;
pub mod surfpref;
pub mod meterball;
pub mod scrollnum;
pub mod autoarm;
pub mod hotplug;
pub mod rmb;
pub mod surfdialog;
pub mod autosurfx;
pub mod syncmidi;
pub mod syncmmc;
pub mod linksync;
pub mod drummer;
pub mod glyphs;
pub mod edit;
pub mod eq;
pub mod flex;
pub mod flashback;
pub mod follow;
mod inspector;
pub mod keymap;
pub mod keycmds;
pub mod junction;
mod keyaliases;
pub mod keyextra;
pub mod prefs;
pub mod projsettings;
mod limview;
mod live;
mod playsurface;
mod transportx;
mod afsearch;
mod trackimport;
mod brfocus;
mod cdburn;
mod fcpxml;
mod aafui;
mod h2import;
mod auxtracks;
mod openfile;
mod windowimage;
mod autosave;
mod paadd;
mod bwf;
pub mod midifunc;
pub mod midifx;
pub mod arppat;
pub mod scripter_ui;
mod midiwin;
mod maassist;
pub mod liveloops;
pub mod llearn;
pub mod llzoom;
pub mod cycledrag;
pub mod cyclefile;
pub mod llpaste;
pub mod touchbar;
pub mod globals;
pub mod look;
pub mod tempomode;
pub mod stdefaults;
pub mod stauto;
pub mod recsettings;
pub mod hmt;
pub mod markers;
mod marqfade;
pub mod sigchange;
pub mod loopchords;
pub mod pitchsrc;
pub mod beatguide;
pub mod scenemk;
pub mod menus;
pub mod menuscroll;
mod mixer;
mod mixercmd;
mod nav;
pub mod palette;
pub mod mixsel;
pub mod mixplus;
pub mod outstrips;
pub mod autotouch;
pub mod takeplus;
pub mod surfkeys;
pub mod scmain;
pub mod autoregion;
pub mod mixstate;
pub mod mixengine;
pub mod mixext;
pub mod mixmulti;
pub mod multiout;
pub mod mixwin;
pub mod tm;
pub mod buildefacts;
pub mod trackhdr;
pub mod trackops;
pub mod trackbasics;
pub mod catchmode;
pub mod notesfmt;
pub mod zoomanchor;
pub mod rulerzoom;
pub mod midiopen;
pub mod freeze;
pub mod patchfx;
pub mod surround;
pub mod surround_ui;
pub mod stripfmt;
pub mod instfmt;
pub mod surwinsets;
pub mod score11;
pub mod mmpane;
pub mod splitimport;
pub mod surrind;
pub mod surround_import;
pub mod envsur_facts;
pub mod atmosloud;
pub mod surround_inst;
pub mod midiparam;
pub mod ubsample;
pub mod ubzoom;
mod pianoroll;
mod preview;
mod projaudio;
pub mod projfile;
pub mod recording;
mod regionops;
pub mod regiondrop;
pub mod regionparams;
pub mod rollextras;
mod snap;
mod newtrack;
mod ngview;
mod pluginwin;
pub mod plughead;
mod eqview;
mod meqview;
pub mod plugbrowser;
mod instwin;
pub mod intmidi;
pub mod intmidiui;
mod samplerwin;
mod samplerproj;
mod samplerlabels;
mod samplersel;
mod dmdstack;
mod dmdwin;
mod quickwin;
mod drumsynthwin;
mod legacywin;
mod dkdwin;
mod alchemyadd;
mod alchfxdisp;
mod alchglobal;
mod alchemyspec;
mod alchemywarp;
mod alchpresets;
mod alchimport;
mod alchemyedit;
mod alchemyrack;
mod alchemywin;
mod alchperform;
mod keyswin;
mod b3win;
mod epwin;
mod clavwin;
mod mellotronwin;
mod utilwin;
mod convsampler;
mod studiowin;
mod synthui;
mod sidechain;
mod synthwin;
mod es1win;
mod evocwin;
mod retrowin;
mod salchwin;
mod sculptspread;
mod sculptwin;
mod ubimport;
mod ubwin;
mod esewin;
mod esmwin;
mod espwin;
mod monkwin;
mod meowwin;
mod efm1win;
mod es2win;
mod fxviews;
mod spacebar;
mod userpat;
mod stepfxview;
mod bbpat;
mod fxdisp;
mod scalekb;
mod fxformat;
mod compview;
mod meterview;
mod qrsview;
mod autosampler;
mod pbrouter;
mod pbdrop;
mod pedalface;
mod pedalspec;
mod ampview;
mod fwview;
mod ddview;
mod ddsurround;
mod delayview;
mod evocview;
mod ringview;
mod fxauto;
mod phatview;
mod cvview;
mod stemsplit;
mod players;
mod spedit;
mod artic;
pub mod envinst;
pub mod envstrip;
mod sbp;
mod spdrum;
mod rightpane;
mod screensets;
mod score;
mod scoredrums;
mod scorerest;
mod scoreset;
mod scorefile;
mod scoreinsp;
mod scorexml;
mod scorestyle;
mod scoretuplet;
mod scorepdf;
mod scoretools;
mod scorelevel;
mod scorechord;
mod scorefont;
mod surfcfg;
mod ctrlmeter;
mod scoreattr;
mod scorebreak;
mod scorestylecarry;
mod scoresetwin;
mod scoreglobal;
mod scoregrid;
mod assetcopy;
mod clickstrip;
mod scoreext;
mod scorevel;
mod scoreslur;
mod midiproj;
mod projext;
mod syncaudio;
mod tuntables;
mod scorelayout;
mod scoremeaning;
mod stepseq;
mod stepicons;
mod noterepeat;
pub mod sthints;
mod stepinsp;
mod stpitch;
mod cellinsp;
mod cellloops;
mod hdrdrop;
mod cellgain;
mod celltakes;
mod rolllink;
mod rollmulti;
mod celldefaults;
mod celledit;
mod cellauto;
mod cellparts;
mod trackswin;
mod cellkinds;
mod pattrec;
mod spswitch;
mod pattparam;
mod multimic;
mod dmdsep;
mod pattaudio;
mod pattconv;
mod patloops;
mod cellbounce;
mod scorecmd;
mod stepinput;
mod smptelock;
mod stepedit;
mod steplane;
mod eventedit;
mod evfloat;
mod rollauto;
mod transformsets;
mod afepreview;
mod evlist;
mod evsysex;
pub mod mpe;
mod groovecmd;
mod quantize;
mod joinaudio;
mod demix;
mod regsolo;
mod stretch;
mod flexedit;
mod flextool;
mod qlock;
mod patfolders;
mod spattern;
mod flexsave;
mod brdrop;
mod helpwin;
mod quitask;
mod winfront;
mod varispeed;
mod cbextra;
mod rollsnap;
pub mod settings;
pub mod settings8;
pub mod settings9;
pub mod settings11;
pub mod arrange6;
pub mod dropzones;
pub mod share;
pub mod smarttempo;
pub mod takes;
pub mod smartcontrols;
pub mod sceq;
pub mod scart;
pub mod scpanel;
pub mod sclayouts;
pub mod scskins;
pub mod scknob;
pub mod counts;
pub mod floatpos;
pub mod scarp;
pub mod devctl;
pub mod gesture;
pub mod mixwins;
pub mod scmaster;
pub mod autotrim;
mod scgraph;
pub mod soundlib;
mod stopbutton;
mod projend;
mod lcdcustom;
mod prevplayer;
mod brpreview;
mod trackarea;
mod barfit;
mod edpane;
mod cbicons;
mod listwin;
mod toolbar;
mod cbsheet;
mod tracks;
mod tracksview;
pub mod tscroll;
pub mod nudgetime;
pub mod oscsurf;
pub mod aliasdlg;
pub mod aloops;
pub mod bloops;
pub mod soundimport;
pub mod soundpacks;
pub mod substitution;
pub mod tview;
pub mod chordid;
pub mod chords8;
pub mod roll8;
pub mod audio8;
pub mod spoterase;
pub mod lanedrag;
pub mod scrub;
mod mididisp;
mod recentplug;
mod timeruler;
mod scorecolors;
mod focus;
mod regiontrim;
mod regionclip;
mod rolltools;
mod hosting;
pub mod units;
pub mod wavecache;
mod widgets;
pub mod finescroll;
pub mod launchkeys;
mod helptags;
mod viewprefs;
mod windows;
mod dynload;
mod tracksel;
mod ioview;
mod midirec;
mod sliprot;
mod takeedit;
pub mod takeregions;
pub mod midictrlout;
pub mod altrows;
pub mod edwindow;
pub mod multirec;
mod snapzoom;

/// Set when this run uses its own config folder (a test or scripted run): nothing of the
/// user's (recent list, settings, autosaves) is read or written.
pub static ISOLATED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Test hooks (LG_SNAP, LG_SCRIPT, LG_CMDS …) or LG_CONFIG_DIR: the run gets its own config
/// folder, so automated runs never touch the user's recent projects or autosaves.
fn isolate_config() {
    let vars: Vec<(String, String)> = std::env::vars().collect();
    let temp = std::env::temp_dir().join(format!("bramble-studio-test-{}", std::process::id()));
    let Some(dir) = lg_core::session::isolated_config(&vars, &temp) else { return };
    // (a harness that already gave its own XDG_CONFIG_HOME, as smoke_check.py does, keeps it)
    let real = std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"));
    let given = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from);
    let keep = std::env::var_os("LG_CONFIG_DIR").is_none() && given.as_ref().is_some_and(|g| Some(g) != real.as_ref());
    if !keep {
        let _ = std::fs::create_dir_all(&dir);
        // (start of main, before any thread)
        unsafe { std::env::set_var("XDG_CONFIG_HOME", &dir) };
    }
    ISOLATED.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// In the Flatpak: settings, the sound library, templates and recordings in the same folders as
/// the AppImage's and the .deb's (~/.config/bramble-studio, ~/.local/share/bramble-studio, which the
/// sandbox is given), not the sandbox's own, so switching keeps everything and the 2.1 GB library
/// isn't downloaded twice.
fn flatpak_folders() {
    if std::env::var_os("FLATPAK_ID").is_none() {
        return;
    }
    let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else { return };
    let host = |name: &str, dflt: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| home.join(dflt));
    let (config, data) = (host("HOST_XDG_CONFIG_HOME", ".config"), host("HOST_XDG_DATA_HOME", ".local/share"));
    // (start of main, before any thread)
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", config);
        std::env::set_var("XDG_DATA_HOME", data);
    }
}

pub fn run() -> eframe::Result {
    flatpak_folders();
    isolate_config();
    kn_ui::windows_folders();
    // (update checks: the app's own pre-releases on GitHub; never from a test run: LG_SNAP,
    // LG_SCRIPT, LG_CMDS… isolate the run, and it stays off the network)
    if ISOLATED.load(std::sync::atomic::Ordering::Relaxed) {
        kn_ui::update::set_offline();
    }
    kn_ui::update::init(kn_ui::update::AppInfo {
        name: "Echoes Pro Studio",
        version: env!("CARGO_PKG_VERSION"),
        bin: "bramble-studio",
        appimage: "Echoes-Pro-Studio-x86_64.AppImage",
        mac_bundle: "Echoes Pro Studio.app",
        repo: "bramble-apps/echoes-pro-studio",
        prereleases: true,
        archive: "Echoes-Pro-Studio",
        archive_dir: "echoes-pro-studio",
    });
    let path = kn_ui::args().into_iter().nth(1).filter(|a| !a.starts_with("--")).map(std::path::PathBuf::from);
    use_desktop_cursor_theme();
    let look = look::Look::load();
    let system_title_bar = look.system_title_bar && !cfg!(target_os = "windows");
    let _ = kn_ui::winframe::SYSTEM_TITLE_BAR.set(system_title_bar);
    let snapping = std::env::var_os("LG_SNAP").is_some();
    if !system_title_bar && !snapping {
        kn_ui::winframe::request_margin();
    }
    let size = std::env::var("LG_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?)))).unwrap_or((1400.0, 900.0));
    let m = if system_title_bar || snapping { 0.0 } else { kn_ui::winframe::SHADOW_MARGIN as f32 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(system_title_bar)
            .with_transparent(!system_title_bar || cfg!(target_os = "linux"))
            .with_title(APP_NAME)
            .with_app_id(std::env::var("FLATPAK_ID").unwrap_or_else(|_| "bramble-studio".into()))
            .with_inner_size([size.0 + 2.0 * m, size.1 + 2.0 * m])
            // (small enough for GNOME to tile the window to half of a 1280-point-wide screen:
            // it won't snap a window to an edge whose minimum is wider than that; issue 8)
            .with_min_inner_size([620.0 + 2.0 * m, 420.0 + 2.0 * m])
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../data/icons/studio-256.png")).unwrap_or_default())
            .with_drag_and_drop(true),
        ..Default::default()
    };
    kn_ui::gpu::retry_other_backend(eframe::run_native("Studio", options, Box::new(move |cc| Ok(Box::new(snap::Snap::new(app::App::new(cc, path)))))))
}

/// The desktop's cursor theme and size for the window (Wayland apps must ask, as GTK does).
fn use_desktop_cursor_theme() {
    let get = |key: &str| {
        std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", key])
            .stdin(std::process::Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().trim_matches('\'').to_string())
            .filter(|v| !v.is_empty())
    };
    if std::env::var_os("XCURSOR_THEME").is_none() {
        if let Some(theme) = get("cursor-theme") {
            // SAFETY: called at startup before any other thread exists
            unsafe { std::env::set_var("XCURSOR_THEME", theme) };
        }
    }
    if std::env::var_os("XCURSOR_SIZE").is_none() {
        if let Some(size) = get("cursor-size").filter(|s| s.parse::<u32>().is_ok()) {
            unsafe { std::env::set_var("XCURSOR_SIZE", size) };
        }
    }
}
mod leadkey;
mod transportfloat;
mod scorewin;
mod scorefonts;
mod projects;
mod sampleacc;
mod folders2;
mod assetextra;
mod markerbounce;
mod fbmerge;
mod tempostretch;
mod iosurr;
mod inputsx;
mod surroundhint;
