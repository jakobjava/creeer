//! Load-boundary validation for a folio (see `Folio::from_ron`).

use crate::draft::{
    Folio, Guide, MAX_COORD, MAX_GUIDES_PER_SHEET, MAX_MEMBER_LENGTH, MAX_MEMBERS_PER_SHEET,
    MAX_NAME_LEN, MAX_OUTLINES_PER_SHEET, MAX_SECTION, MAX_SHEETS, finite_in, positive_in,
};

impl Folio {
    /// Checks every sheet/member/guide value is finite and in a sane metric range
    /// (coordinates and offsets within ±500 m of the sheet origin, lengths within
    /// 1000 m, sections positive and within 2 m): the ranges a hand drawing on
    /// paper can mean, wide enough for any building, narrow enough that a corrupt
    /// file cannot stake infinite geometry.
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.sheets.len() > MAX_SHEETS {
            return Err(format!(
                "folio has {} sheets (most {MAX_SHEETS}): not a hand drawing",
                self.sheets.len()
            ));
        }
        for sheet in &self.sheets {
            if sheet.name.len() > MAX_NAME_LEN {
                return Err(format!(
                    "a sheet name is {} bytes (most {MAX_NAME_LEN})",
                    sheet.name.len()
                ));
            }
            if sheet.outlines.len() > MAX_OUTLINES_PER_SHEET {
                return Err(format!(
                    "sheet {:?} has {} outlines (most {MAX_OUTLINES_PER_SHEET})",
                    sheet.name,
                    sheet.outlines.len()
                ));
            }
            if sheet.members.len() > MAX_MEMBERS_PER_SHEET {
                return Err(format!(
                    "sheet {:?} has {} members (most {MAX_MEMBERS_PER_SHEET})",
                    sheet.name,
                    sheet.members.len()
                ));
            }
            if sheet.guides.len() > MAX_GUIDES_PER_SHEET {
                return Err(format!(
                    "sheet {:?} has {} guides (most {MAX_GUIDES_PER_SHEET})",
                    sheet.name,
                    sheet.guides.len()
                ));
            }
            if !finite_in(sheet.offset, MAX_COORD) {
                return Err(format!(
                    "sheet {:?} offset {} m is not a finite site offset",
                    sheet.name, sheet.offset
                ));
            }
            for m in &sheet.members {
                if let Some(name) = &m.part_name
                    && name.len() > MAX_NAME_LEN
                {
                    return Err(format!(
                        "sheet {:?} has a member name of {} bytes (most {MAX_NAME_LEN})",
                        sheet.name,
                        name.len()
                    ));
                }
                if !m
                    .start
                    .iter()
                    .chain(&m.end)
                    .all(|&v| finite_in(v, MAX_COORD))
                {
                    return Err(format!(
                        "sheet {:?} has a member off the paper (non-finite or > {MAX_COORD} m)",
                        sheet.name
                    ));
                }
                if !positive_in(m.width, MAX_SECTION) || !positive_in(m.thickness, MAX_SECTION) {
                    return Err(format!(
                        "sheet {:?} has a member of width {} m / thickness {} m (sections are positive, at most {MAX_SECTION} m)",
                        sheet.name, m.width, m.thickness
                    ));
                }
                if m.length() > MAX_MEMBER_LENGTH {
                    return Err(format!(
                        "sheet {:?} has a {} m member (longest drawn member {MAX_MEMBER_LENGTH} m)",
                        sheet.name,
                        m.length()
                    ));
                }
            }
            for g in &sheet.guides {
                let ok = match *g {
                    Guide::Line { a, b } => a.iter().chain(&b).all(|&v| finite_in(v, MAX_COORD)),
                    Guide::Circle { centre, radius } => {
                        centre.iter().all(|&v| finite_in(v, MAX_COORD))
                            && positive_in(radius, MAX_COORD)
                    }
                };
                if !ok {
                    return Err(format!(
                        "sheet {:?} has a guide off the paper (non-finite or out of range)",
                        sheet.name
                    ));
                }
            }
        }
        Ok(())
    }
}
