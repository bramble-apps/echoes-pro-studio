//! The cycle area (Logic's cycle locators, the yellow strip in the ruler) and whether Cycle is on,
//! kept with the project (issue 4). The Logic file reader doesn't know where Logic keeps them, so
//! they go in Echoes' own folder inside the package (hosting::OWN_DIR/cycle/settings.txt), as
//! the effects the Logic file can't take do; Logic ignores the folder. Save and autosave write
//! it (projfile::write_extras); opening, Revert and an autosave used read it back.

use crate::app::App;

fn path(app: &App) -> Option<std::path::PathBuf> {
    let side = crate::hosting::sidecar_path(&app.file.as_ref()?.0)?;
    Some(side.parent()?.parent()?.join("cycle").join(side.file_name()?))
}

/// "cycle\t<left locator>\t<right locator>\t<on: 1 or 0>" (ticks).
pub fn to_text(cycle: (u32, u32), on: bool) -> String {
    format!("# Echoes Pro Studio: the cycle locators\ncycle\t{}\t{}\t{}\n", cycle.0, cycle.1, on as u8)
}

pub fn from_text(t: &str) -> Option<((u32, u32), bool)> {
    t.lines().find_map(|l| {
        let mut f = l.strip_prefix("cycle\t")?.split('\t');
        let a: u32 = f.next()?.trim().parse().ok()?;
        let b: u32 = f.next()?.trim().parse().ok()?;
        let on = f.next().map(str::trim) == Some("1");
        (b > a).then_some(((a, b), on))
    })
}

pub fn save_sidecar(app: &App) {
    let Some(path) = path(app) else { return };
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(path, to_text(app.cycle, app.cycle_on()));
}

pub fn after_open(app: &mut App) {
    let Some(path) = path(app) else { return };
    let Some((c, on)) = std::fs::read_to_string(path).ok().as_deref().and_then(from_text) else { return };
    app.set_cycle(c);
    app.set_cycle_on(on);
}

#[cfg(test)]
mod tests {
    #[test]
    fn text_round_trip() {
        assert_eq!(super::from_text(&super::to_text((3840, 11520), true)), Some(((3840, 11520), true)));
        assert_eq!(super::from_text(&super::to_text((0, 960), false)), Some(((0, 960), false)));
        assert_eq!(super::from_text("cycle\t5\t5\t1\n"), None, "an empty cycle is no cycle");
        assert_eq!(super::from_text("# nothing\n"), None);
    }
}
