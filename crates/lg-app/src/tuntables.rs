//! Tuning tables: Project Settings ▸ Tuning exports the scale in use as a tuning table file and
//! imports one; the files live in ~/Music/Audio Music Apps/Tuning Tables (the same folder on
//! Linux) and appear in the Type pop-up's User section, where a chosen one tunes the software
//! instruments.
//!
//! A table is a text file: a first comment line, then twelve lines `C=0.0` … `B=-3.9`, the
//! cents each degree of the scale (counted from the root key) lies from equal temperament.

use crate::app::App;
use std::path::PathBuf;

pub const KEY_TYPE: &str = "Tuning /  / Type:";
pub const KEY_TABLE: &str = "Tuning /  / Software Instrument Tuning Table";
const NAMES: [&str; 12] = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"];
pub const EXT: &str = "tun";

/// The folder of the user's tuning tables.
pub fn dir() -> PathBuf {
    std::env::var_os("LG_TUNING_TABLES").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Music/Audio Music Apps/Tuning Tables"))
}

/// A table's text.
pub fn format(scale: &[f32; 12]) -> String {
    let mut s = String::from("# Bramble Studio tuning table: cents from equal temperament per scale degree\n");
    for (n, c) in NAMES.iter().zip(scale) {
        s += &format!("{n}={c:.2}\n");
    }
    s
}

/// A table's cents, None when it isn't twelve numbers.
pub fn parse(text: &str) -> Option<[f32; 12]> {
    let mut out = [0.0f32; 12];
    let mut seen = 0;
    for l in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
        let (n, v) = l.split_once('=')?;
        let k = NAMES.iter().position(|x| *x == n.trim())?;
        out[k] = v.trim().parse().ok()?;
        seen |= 1 << k;
    }
    (seen == 0xFFF).then_some(out)
}

/// The names of the user's tables (files in the folder), sorted.
pub fn names() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == EXT)).filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

/// A user table's cents (the name as the Type pop-up shows it: "name").
pub fn read(name: &str) -> Option<[f32; 12]> {
    std::fs::read_to_string(dir().join(format!("{name}.{EXT}"))).ok().and_then(|t| parse(&t))
}

fn clean(name: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_alphanumeric() || " -_#()".contains(c) { c } else { '_' }).collect();
    let n = n.trim().to_string();
    if n.is_empty() { "Tuning".into() } else { n }
}

/// Exports `scale` as a table called `name` into the folder.
pub fn export(name: &str, scale: &[f32; 12]) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir())?;
    let path = dir().join(format!("{}.{EXT}", clean(name)));
    std::fs::write(&path, format(scale))?;
    Ok(path)
}

/// Imports a table file into the folder; its name.
pub fn import(file: &std::path::Path) -> Result<String, String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let scale = parse(&text).ok_or("not a tuning table (twelve lines like C=0.0)")?;
    let name = clean(&file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    export(&name, &scale).map_err(|e| e.to_string())?;
    Ok(name)
}

/// The Tuning pane's Export / Import buttons.
pub fn pane(app: &mut App, ui: &mut egui::Ui, name: &mut String) {
    ui.separator();
    ui.label(egui::RichText::new("Tuning tables").strong());
    ui.horizontal(|ui| {
        ui.label("Name:");
        ui.add(egui::TextEdit::singleline(name).desired_width(160.0));
        if ui.button("Export…").on_hover_text("Saves the scale in use into ~/Music/Audio Music Apps/Tuning Tables; it then shows in the Type pop-up's User section").clicked() {
            let scale = crate::projsettings::scale_of(&app.proj);
            match export(name, &scale) {
                Ok(p) => {
                    let n = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    crate::projsettings::set(&mut app.proj, KEY_TABLE, "Fixed");
                    crate::projsettings::set(&mut app.proj, KEY_TYPE, &n);
                    app.tell(format!("Exported tuning table “{n}”"));
                }
                Err(e) => app.tell(format!("Couldn't export the tuning table: {e}")),
            }
        }
        if ui.button("Import…").clicked() && !app.automated {
            if let Some(f) = kn_ui::files::FileDialog::new().set_title("Import a tuning table").add_filter("Tuning table", &[EXT, "txt"]).pick_file() {
                match import(&f) {
                    Ok(n) => {
                        crate::projsettings::set(&mut app.proj, KEY_TABLE, "Fixed");
                        crate::projsettings::set(&mut app.proj, KEY_TYPE, &n);
                        app.tell(format!("Imported tuning table “{n}”"));
                    }
                    Err(e) => app.tell(format!("Couldn't import: {e}")),
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_import_round_trip_through_the_folder() {
        let d = std::env::temp_dir().join(format!("lg-tun-{}", std::process::id()));
        // SAFETY: only this test touches the variable
        unsafe { std::env::set_var("LG_TUNING_TABLES", &d) };
        let scale = [0.0, -9.8, -7.8, -5.9, -9.8, -2.0, -11.7, -3.9, -7.8, -11.7, -3.9, -7.8];
        let p = export("My Werck/1", &scale).unwrap();
        assert!(p.starts_with(&d) && names().contains(&"My Werck_1".to_string()));
        let back = read("My Werck_1").unwrap();
        assert!(back.iter().zip(&scale).all(|(a, b)| (a - b).abs() < 0.006));
        // a user table is the Type pop-up's scale
        let mut v = crate::projsettings::Values::default();
        crate::projsettings::set(&mut v, KEY_TABLE, "Fixed");
        crate::projsettings::set(&mut v, KEY_TYPE, "My Werck_1");
        let t = crate::projsettings::tuning_table(&v);
        assert!((t[1] + 9.8).abs() < 0.01 && t[0].abs() < 1e-6);
        assert!(parse("C=0.0\nD=1").is_none());
        let f = d.join("in.txt");
        std::fs::write(&f, format(&scale)).unwrap();
        assert_eq!(import(&f).unwrap(), "in");
        let _ = std::fs::remove_dir_all(&d);
        unsafe { std::env::remove_var("LG_TUNING_TABLES") };
    }
}
