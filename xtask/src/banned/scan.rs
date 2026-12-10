//! The scanner: blank comments and literals out of Rust source, then read the identifiers.
//! Split out of `banned.rs` to keep every file under the 400-line rule.

use super::{split_parts, word_is_banned};

/// The identifiers of one source file that use a banned word part: `(identifier, true)` for
/// each hit (kept as a pair so `--list` and tests share one scan).
pub(super) fn scan_source(src: &str) -> Vec<(String, bool)> {
    identifiers(&strip_literals(src))
        .into_iter()
        .map(|ident| {
            let banned = split_parts(&ident).iter().any(|p| word_is_banned(p));
            (ident, banned)
        })
        .collect()
}

/// Blanks out comments, string literals (plain, byte, C and raw) and char literals, so only
/// code tokens remain. Lifetimes (`'a`) are not char literals and stay.
fn strip_literals(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let glued = i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
        if is_ident_char(c) && !glued {
            // A literal prefix (`b"`, `r#"`, `br"`, `c"`, `cr#"`) glued to its quote.
            if let Some(end) = literal_end(&chars, i) {
                out.push(' ');
                i = end;
                continue;
            }
        }
        if c == '"' {
            i = string_end(&chars, i + 1, 0);
            out.push(' ');
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            out.push(' ');
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            i = block_comment_end(&chars, i + 2);
            out.push(' ');
            continue;
        }
        if c == '\''
            && let Some(end) = char_literal_end(&chars, i)
        {
            out.push(' ');
            i = end;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

/// If a prefixed literal starts at `i`, the index just past it. Prefixes: `b`, `c`, `r`,
/// `br`, `cr`, each raw form followed by `#`s then `"`.
fn literal_end(chars: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    if chars[j] == 'b' || chars[j] == 'c' {
        j += 1;
    }
    let raw = if chars.get(j) == Some(&'r') {
        j += 1;
        let mut hashes = 0;
        while chars.get(j) == Some(&'#') {
            hashes += 1;
            j += 1;
        }
        Some(hashes)
    } else {
        None
    };
    if chars.get(j) != Some(&'"') {
        return None;
    }
    match raw {
        Some(hashes) => Some(string_end(chars, j + 1, hashes)),
        None => Some(string_end(chars, j + 1, 0)),
    }
}

/// Index just past a string body starting at `i` (after the opening quote). With `hashes > 0`
/// it is a raw string: it ends at `"` followed by that many `#`, with no escapes.
fn string_end(chars: &[char], mut i: usize, hashes: usize) -> usize {
    if hashes > 0 {
        while i < chars.len() {
            if chars[i] == '"' && (1..=hashes).all(|k| chars.get(i + k) == Some(&'#')) {
                return i + hashes + 1;
            }
            i += 1;
        }
        return i;
    }
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            '"' => return i + 1,
            _ => i += 1,
        }
    }
    i
}

fn block_comment_end(chars: &[char], mut i: usize) -> usize {
    let mut depth = 1;
    while i < chars.len() && depth > 0 {
        if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
            depth += 1;
            i += 2;
        } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    i
}

/// If a char literal starts at `i` (the `'`), the index just past its closing `'`.
/// A lifetime (`'a` not closed) returns `None`.
fn char_literal_end(chars: &[char], i: usize) -> Option<usize> {
    let mut j = i + 1;
    match chars.get(j)? {
        '\\' => {
            j += 1;
            match chars.get(j) {
                Some('u') => {
                    j += 1;
                    if chars.get(j) == Some(&'{') {
                        while j < chars.len() && chars[j] != '}' {
                            j += 1;
                        }
                        j += 1;
                    }
                }
                Some('x') => j += 3, // \xNN
                _ => j += 1,
            }
        }
        '\'' => return None,
        _ => j += 1, // one (possibly multi-byte) char, already a `char` here
    }
    if chars.get(j) == Some(&'\'') {
        Some(j + 1)
    } else {
        None
    }
}

/// Every identifier token in stripped code, raw identifiers (`r#fn`) without the `r#`.
fn identifiers(code: &str) -> Vec<String> {
    let chars: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if !(c.is_alphabetic() || c == '_') {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        if word == "r" && chars.get(i) == Some(&'#') {
            let s = i + 1;
            let mut e = s;
            while e < chars.len() && (chars[e].is_alphanumeric() || chars[e] == '_') {
                e += 1;
            }
            if e > s {
                out.push(chars[s..e].iter().collect());
                i = e;
                continue;
            }
        }
        out.push(word);
    }
    out
}
