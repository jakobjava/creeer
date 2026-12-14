//! Bulk C-library work charged to the instruction budget (`script.rs`): the VM hook only
//! counts VM instructions, so one C call could otherwise loop over a billion entries or
//! backtrack through a pattern while the hook never fires. These wrappers replace the library
//! entries and charge each call's operand size, before delegating, against the hook's own
//! counters — repeated finite calls add up the same way, and running out stops the script in
//! the same uncatchable way. Charges are operand sizes in hook units (conservative for C
//! loops): elements, bytes, sort comparisons, and for patterns a branching estimate,
//! `(subject+1)` to the quantifier count, because backtracking is exponential in that.

use mlua::{Function, Lua, Table, Value, Variadic};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The script's instruction counters, shared with the VM hook.
#[derive(Clone)]
pub(crate) struct Budget {
    pub(crate) used: Arc<AtomicU64>,
    pub(crate) budget: Arc<AtomicU64>,
    pub(crate) stopped: Arc<AtomicBool>,
}

impl Budget {
    /// Adds `n` units; over budget stops the script for good, exactly like the hook.
    pub(crate) fn charge(&self, n: u128) -> mlua::Result<()> {
        let n = u64::try_from(n).unwrap_or(u64::MAX);
        // Saturating: a charge past u64::MAX must stay over budget, never wrap under it.
        let now = self.used.fetch_add(n, Ordering::Relaxed).saturating_add(n);
        if now > self.budget.load(Ordering::Relaxed) {
            self.stopped.store(true, Ordering::Relaxed);
            return Err(mlua::Error::runtime("out of its instruction budget"));
        }
        Ok(())
    }
}

/// An integer argument as Lua's C checks read it: integers, integral floats, and numeric
/// strings all count (a string must not smuggle a huge range past the charge).
fn int_arg(v: Option<&Value>) -> Option<i128> {
    match v? {
        Value::Integer(i) => Some(i128::from(*i)),
        Value::Number(x) => integral_value(*x),
        Value::String(s) => {
            let text = String::from_utf8_lossy(&s.as_bytes()).trim().to_owned();
            text.parse::<i128>()
                .ok()
                .or_else(|| text.parse::<f64>().ok().and_then(integral_value))
        }
        _ => None,
    }
}

/// An integral float as an integer (saturating far outside the ranges Lua arguments use).
fn integral_value(x: f64) -> Option<i128> {
    if x.is_finite() && x.fract() == 0.0 {
        #[allow(clippy::cast_possible_truncation)] // integral, and saturating is the safe side
        Some(x as i128)
    } else {
        None
    }
}

/// The length of a text argument in bytes (numbers convert to at most ~24 bytes of text).
fn text_len(v: Option<&Value>) -> Option<usize> {
    match v? {
        Value::String(s) => Some(s.as_bytes().len()),
        Value::Integer(_) => Some(20),
        Value::Number(_) => Some(24),
        _ => None,
    }
}

/// A table's length, or 1 (the charge for anything the C side will reject at once).
fn table_len(v: Option<&Value>) -> i128 {
    match v {
        Some(Value::Table(t)) => i128::try_from(t.raw_len()).unwrap_or(1),
        _ => 1,
    }
}

fn clamp_count(range: i128) -> u128 {
    u128::try_from(range.max(0)).unwrap_or(0)
}

/// Replaces `lib[name]` with a wrapper that charges `work(args)` then calls the original.
fn replace(
    lua: &Lua,
    lib: &Table,
    name: &str,
    budget: &Budget,
    work: impl Fn(&[Value]) -> u128 + Send + Sync + 'static,
) -> mlua::Result<()> {
    let original: Function = lib.get(name)?;
    let charged = budget.clone();
    let wrapper = lua.create_function(move |_, args: Variadic<Value>| {
        charged.charge(work(&args))?;
        original.call::<Variadic<Value>>(args)
    })?;
    lib.set(name, wrapper)
}

fn ceil_log2(n: i128) -> u128 {
    if n <= 1 {
        1
    } else {
        let bits = 64 - u64::try_from(n).unwrap_or(u64::MAX).leading_zeros();
        u128::from(bits)
    }
}

/// The subject length a search starting at the third argument actually scans.
fn searched_len(args: &[Value]) -> u128 {
    let len = i128::try_from(text_len(args.first()).unwrap_or(0)).unwrap_or(0);
    let init = int_arg(args.get(2)).unwrap_or(1);
    let start = if init < 0 { len + init + 1 } else { init }.clamp(1, len + 1);
    u128::try_from((len - start + 1).max(0)).unwrap_or(0)
}

/// Pattern-matching work over a subject: each quantifier (`* + - ?` outside a class and not
/// escaped) can branch over every subject position, and a search (`find`, `match`, `gmatch`
/// all retry at every start position) multiplies by the attempts. `anchored` prices one
/// attempt only (the per-match term `gsub` multiplies by its match cap). Balanced-match
/// `%b` adds another pass over the subject per try.
fn pattern_work(subject: u128, pattern: &[u8], anchored: bool) -> u128 {
    let (mut quantifiers, mut in_class, mut balanced) = (0u32, false, false);
    let mut i = 0;
    while i < pattern.len() {
        let c = pattern[i];
        if c == b'%' && i + 1 < pattern.len() {
            balanced |= pattern[i + 1] == b'b';
            i += 2;
            continue;
        }
        if in_class {
            in_class = c != b']';
            i += 1;
            continue;
        }
        match c {
            b'[' => in_class = true,
            b'*' | b'+' | b'-' | b'?' => quantifiers += 1,
            _ => {}
        }
        i += 1;
    }
    let base = subject + 1;
    let mut ways: u128 = 1;
    for _ in 0..quantifiers {
        ways = ways.saturating_mul(base);
    }
    let mut work = ways;
    if !anchored || balanced {
        work = work.saturating_mul(base);
    }
    if balanced {
        work = work.saturating_mul(base);
    }
    work.saturating_add(subject.saturating_mul(u128::try_from(pattern.len()).unwrap_or(0)))
}

fn find_work() -> impl Fn(&[Value]) -> u128 {
    move |args: &[Value]| {
        let subject = searched_len(args);
        match args.get(1) {
            Some(Value::String(p)) => pattern_work(subject, &p.as_bytes(), false),
            _ => subject.saturating_mul(24),
        }
    }
}

/// Format work: the format's own length, every string argument's length, and every field
/// width or precision the format asks for (a width of a billion pads a billion bytes).
fn format_work(args: &[Value]) -> u128 {
    let Some(Value::String(f)) = args.first() else {
        return 1;
    };
    let fmt = f.as_bytes();
    let mut total: u128 = u128::try_from(fmt.len()).unwrap_or(0);
    let mut argi = 1usize;
    let mut i = 0usize;
    let field = |args: &[Value], argi: &mut usize| -> u128 {
        let v = int_arg(args.get(*argi)).filter(|&n| n > 0);
        *argi += 1;
        v.map_or(0, |n| u128::try_from(n).unwrap_or(0))
    };
    while i < fmt.len() {
        if fmt[i] != b'%' {
            i += 1;
            continue;
        }
        i += 1;
        while i < fmt.len() && matches!(fmt[i], b'-' | b'+' | b' ' | b'#' | b'0') {
            i += 1;
        }
        for _ in 0..2 {
            if i < fmt.len() && fmt[i] == b'*' {
                total = total.saturating_add(field(args, &mut argi));
                i += 1;
            } else {
                let mut value: u128 = 0;
                let mut any = false;
                while i < fmt.len() && fmt[i].is_ascii_digit() {
                    any = true;
                    value = value
                        .saturating_mul(10)
                        .saturating_add(u128::from(fmt[i] - b'0'));
                    i += 1;
                }
                if any {
                    total = total.saturating_add(value);
                }
            }
            if i < fmt.len() && fmt[i] == b'.' {
                i += 1;
            } else {
                break;
            }
        }
        i += 1; // the conversion (or the second '%')
    }
    for v in &args[1..] {
        total = total.saturating_add(u128::try_from(text_len(Some(v)).unwrap_or(24)).unwrap_or(0));
    }
    total.saturating_add(24)
}

/// Wraps `table.concat`: charged per element visited plus per byte copied (measured after the
/// per-element charge passes, so the measuring loop itself is already bounded).
fn install_concat(lua: &Lua, table: &Table, budget: &Budget) -> mlua::Result<()> {
    let original: Function = table.get("concat")?;
    let charged = budget.clone();
    let wrapper = lua.create_function(move |_, args: Variadic<Value>| {
        let len = table_len(args.first());
        let sep = u128::try_from(text_len(args.get(1)).unwrap_or(0)).unwrap_or(0);
        let from = int_arg(args.get(2)).unwrap_or(1);
        let to = int_arg(args.get(3)).unwrap_or(len);
        charged.charge(clamp_count(to - from + 1).saturating_mul(sep + 9))?;
        if let Some(Value::Table(t)) = args.first() {
            let mut bytes: u128 = 0;
            let mut k = from;
            while k <= to && k <= len {
                #[allow(clippy::cast_possible_truncation)]
                match t.raw_get::<Value>(k as i64) {
                    Ok(v) => match text_len(Some(&v)) {
                        Some(n) => bytes = bytes.saturating_add(u128::try_from(n).unwrap_or(0)),
                        None => break,
                    },
                    Err(_) => break,
                }
                k += 1;
            }
            charged.charge(bytes)?;
        }
        original.call::<Variadic<Value>>(args)
    })?;
    table.set("concat", wrapper)
}

/// Installs every wrapper. Runs after the sandbox prelude, whose captured locals keep the
/// originals for the sandbox's own small internal uses.
pub(crate) fn install(lua: &Lua, budget: &Budget) -> mlua::Result<()> {
    let table: Table = lua.globals().get("table")?;
    let string: Table = lua.globals().get("string")?;
    let utf8: Table = lua.globals().get("utf8")?;

    replace(lua, &table, "move", budget, |a| {
        match (int_arg(a.get(1)), int_arg(a.get(2))) {
            (Some(f), Some(e)) => clamp_count(e - f + 1),
            _ => 1,
        }
    })?;
    install_concat(lua, &table, budget)?;
    replace(lua, &table, "insert", budget, |a| {
        u128::try_from(table_len(a.first()) + 1).unwrap_or(1)
    })?;
    replace(lua, &table, "remove", budget, |a| {
        u128::try_from(table_len(a.first())).unwrap_or(1)
    })?;
    replace(lua, &table, "unpack", budget, |a| {
        let from = int_arg(a.get(1)).unwrap_or(1);
        let to = int_arg(a.get(2)).unwrap_or_else(|| table_len(a.first()));
        clamp_count(to - from + 1).max(1)
    })?;
    replace(lua, &table, "sort", budget, |a| {
        let n = table_len(a.first());
        u128::try_from(n.max(0))
            .unwrap_or(0)
            .saturating_mul(ceil_log2(n))
    })?;
    replace(lua, &table, "pack", budget, |a| {
        u128::try_from(a.len()).unwrap_or(0).saturating_mul(4)
    })?;

    replace(lua, &string, "rep", budget, |a| {
        let each = u128::try_from(text_len(a.first()).unwrap_or(1)).unwrap_or(1);
        let sep = u128::try_from(text_len(a.get(2)).unwrap_or(0)).unwrap_or(0);
        let n = int_arg(a.get(1)).unwrap_or(0);
        if n <= 0 {
            1
        } else {
            let n = u128::try_from(n).unwrap_or(u128::MAX);
            each.saturating_mul(n)
                .saturating_add(sep.saturating_mul(n - 1))
        }
    })?;
    for name in ["sub", "upper", "lower", "reverse"] {
        replace(lua, &string, name, budget, |a| {
            u128::try_from(text_len(a.first()).unwrap_or(1)).unwrap_or(1)
        })?;
    }
    replace(lua, &string, "byte", budget, |a| {
        let from = int_arg(a.get(1)).unwrap_or(1);
        let to = int_arg(a.get(2)).unwrap_or(from);
        clamp_count(to - from + 1).max(1)
    })?;
    replace(lua, &string, "char", budget, |a| {
        u128::try_from(a.len()).unwrap_or(0).saturating_mul(4)
    })?;
    replace(lua, &string, "find", budget, |a| {
        if matches!(a.get(3), Some(Value::Boolean(true))) {
            // Plain search is memchr+memcmp per candidate position: subject x pattern.
            searched_len(a)
                .saturating_mul(u128::try_from(text_len(a.get(1)).unwrap_or(0)).unwrap_or(0))
        } else {
            find_work()(a)
        }
    })?;
    // `match` retries at every start position exactly like `find` (its `^` anchor is the
    // pattern's own business), so it charges as a search, never as one anchored attempt.
    replace(lua, &string, "match", budget, find_work())?;
    replace(lua, &string, "gmatch", budget, find_work())?;
    replace(lua, &string, "gsub", budget, |a| {
        let subject = u128::try_from(text_len(a.first()).unwrap_or(0)).unwrap_or(0);
        let cap = match int_arg(a.get(3)) {
            Some(n) if n > 0 => u128::try_from(n).unwrap_or(0).min(subject + 1),
            _ => subject + 1,
        };
        let per_match = match a.get(1) {
            Some(Value::String(p)) => pattern_work(subject, &p.as_bytes(), true),
            _ => subject.saturating_mul(24),
        };
        let repl = u128::try_from(text_len(a.get(2)).unwrap_or(0)).unwrap_or(0);
        cap.saturating_mul(per_match)
            .saturating_add(cap.saturating_mul(repl))
            .saturating_add(subject)
            .max(1)
    })?;
    replace(lua, &string, "format", budget, format_work)?;

    replace(lua, &utf8, "len", budget, |a| {
        u128::try_from(text_len(a.first()).unwrap_or(1)).unwrap_or(1)
    })?;
    replace(lua, &utf8, "offset", budget, |a| {
        u128::try_from(text_len(a.first()).unwrap_or(1)).unwrap_or(1)
    })?;
    replace(lua, &utf8, "codepoint", budget, |a| {
        let from = int_arg(a.get(1)).unwrap_or(1);
        let to = int_arg(a.get(2)).unwrap_or(from);
        let len = i128::try_from(text_len(a.first()).unwrap_or(0)).unwrap_or(0);
        clamp_count(to - from + 1)
            .min(u128::try_from(len + 1).unwrap_or(0))
            .max(1)
    })?;
    replace(lua, &utf8, "char", budget, |a| {
        u128::try_from(a.len()).unwrap_or(0).saturating_mul(4)
    })?;
    replace(lua, &utf8, "codes", budget, |a| {
        u128::try_from(text_len(a.first()).unwrap_or(1)).unwrap_or(1)
    })?;

    // `tonumber` scans its whole string argument.
    let tonumber: Function = lua.globals().get("tonumber")?;
    let charged = budget.clone();
    let wrapper = lua.create_function(move |_, args: Variadic<Value>| {
        charged.charge(u128::try_from(text_len(args.first()).unwrap_or(1)).unwrap_or(1))?;
        tonumber.call::<Variadic<Value>>(args)
    })?;
    lua.globals().set("tonumber", wrapper)?;
    Ok(())
}
