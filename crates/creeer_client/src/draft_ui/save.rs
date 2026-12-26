//! Saving folios to `drawings/` (split from the pad module for the file-length limit).

use super::tools::DraftTool;
use super::{DRAWINGS_DIR, DraftPad};
use creeer_building::draft::Folio;
use std::path::{Path, PathBuf};

impl DraftPad {
    /// An empty page with the pen for parts in hand: what a drawing is begun on at a bench.
    pub(crate) fn turn_to_part(&mut self) {
        self.folio = Folio::blank("Parts");
        self.folio.sheets[0].name = "Page 1".to_owned();
        self.select_sheet(0);
        self.select_tool(DraftTool::Carve);
        self.revision = self.revision.wrapping_add(1);
    }

    pub(super) fn save_folio(&mut self) {
        match self.save_folio_to(Path::new(DRAWINGS_DIR)) {
            Ok(path) => {
                self.status = Some(format!("Saved {}", path.display()));
                self.refresh_saved();
            }
            Err(e) => self.status = Some(format!("Save failed: {e}")),
        }
    }

    /// Saves the Folio as `{sanitised name}.ron` under `dir`, returning the path.
    /// Two protections a hand-written drawings folder needs: a different folio
    /// whose name sanitises to the same file ("Bridge!" / "Bridge?") is refused
    /// rather than silently overwritten — its only copy would be gone — and the
    /// write is atomic (temp file in the same directory, renamed over the
    /// target), so a crash mid-save truncates the temp file, never the drawing.
    /// Re-saving the same folio (same stored name) overwrites as normal.
    ///
    /// # Errors
    /// If the name is empty, the target holds a different (or unreadable) folio,
    /// or the write/rename fails.
    pub(super) fn save_folio_to(&mut self, dir: &Path) -> Result<PathBuf, String> {
        let safe = sanitise_name(&self.folio.name);
        if safe.is_empty() {
            return Err("Give the Folio a name first".into());
        }
        let path: PathBuf = dir.join(format!("{safe}.ron"));
        if path.exists() {
            let existing = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|text| Folio::from_ron(&text));
            match existing {
                Ok(existing) if existing.name != self.folio.name => {
                    return Err(format!(
                        "a different folio {:?} already saves as {}; give this one another name instead of overwriting it",
                        existing.name,
                        path.display()
                    ));
                }
                Ok(_) => {}
                Err(e) => {
                    return Err(format!(
                        "{} exists but could not be read ({e}); not overwritten",
                        path.display()
                    ));
                }
            }
        }
        let text = self.folio.to_ron()?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp: PathBuf = dir.join(format!("{safe}.ron.tmp"));
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        if let Err(e) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        Ok(path)
    }
}

fn sanitise_name(name: &str) -> String {
    name.trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
