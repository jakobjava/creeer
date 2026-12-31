//! A sheet of instructions at a staged place (ADR-0169): what is there and what can be made of it,
//! step by step, with the player's own keys. `F1` folds it up. It says what a person who showed
//! them round would say; nothing in it follows the work or marks a thing (LAWS 8).

use crate::bindings::{Action, Bindings};
use creeer_ui::egui;
use creeer_ui::paint::{self, Row};
use creeer_ui::theme::{BODY, SMALL, TEXT, TEXT_DIM};

/// A sheet: its title, and its lines, `{…}` in them the key of that action.
#[derive(Clone, Copy, Debug)]
pub struct Sheet {
    pub title: &'static str,
    pub lines: &'static [&'static str],
}

const KEYS: [(&str, Action); 4] = [
    ("{take}", Action::Take),
    ("{put in}", Action::PutIn),
    ("{pour}", Action::Pour),
    ("{use}", Action::Use),
];

/// `line` with the player's keys in it.
fn keyed(line: &str, keys: &Bindings) -> String {
    (KEYS.iter()).fold(line.to_owned(), |line, (mark, action)| {
        line.replace(mark, &keys.name(*action))
    })
}

/// Draws it at the top left, or, folded up, its title alone.
pub fn draw(ctx: &egui::Context, sheet: &Sheet, keys: &Bindings) {
    let id = egui::Id::new("work sheet folded");
    let mut folded = ctx.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
    if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
        folded = !folded;
        ctx.data_mut(|d| d.insert_temp(id, folded));
    }
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, id));
    let lines: Vec<String> = (sheet.lines.iter()).map(|l| keyed(l, keys)).collect();
    let row = |text, colour, size| Row {
        key: None,
        text,
        colour,
        size,
    };
    let mut rows = vec![row(sheet.title, TEXT, BODY)];
    if !folded {
        rows.extend(lines.iter().map(|l| row(l.as_str(), TEXT, SMALL)));
    }
    rows.push(Row {
        key: Some("F1"),
        ..row(if folded { "Unfold" } else { "Fold up" }, TEXT_DIM, SMALL)
    });
    paint::plate(&painter, egui::pos2(16.0, 72.0), &rows);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_lines_name_the_players_keys() {
        let keys = Bindings::default();
        assert_eq!(keyed("Take it ({take}).", &keys), "Take it (G).");
        for line in crate::forge_site::SHEET.lines {
            let line = keyed(line, &keys);
            assert!(!line.contains('{') && line.len() <= 78, "{line}");
        }
    }
}
