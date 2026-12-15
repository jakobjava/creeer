//! A script's `memory` table as a save keeps it: its data (booleans, numbers, strings and
//! tables of them, keyed by numbers, strings or booleans), in the order `pairs` visits it.
//! The format is a tree, so a graph it cannot keep is refused at write instead of being
//! silently unfolded or dropped (m2, ADR-00XX-logic-minors): the same table reached twice
//! (aliased, or a cycle through an ancestor), a function/coroutine/userdata value or key, a
//! table with a metatable (its defaults and metamethods would vanish), a table nested past
//! [`DEPTH`], and a `memory` that is not a table at all. The flat subset above — acyclic,
//! unaliased, metatable-free tables within the depth cap — writes byte-identical bytes to
//! the writer this replaced.

use creeer_math::codec::{Reader, Writer};
use mlua::{Function, Lua, Table, Value};
use std::ffi::c_void;

/// How deep tables nest in a save.
const DEPTH: usize = 32;

/// `memory` as bytes, or why it cannot be kept: the error names the refused feature.
/// `lua` is for Lua's own `getmetatable` (mlua has no table-metatable getter): a table
/// with a metatable answers non-nil there, a plain table nil.
pub(crate) fn write(lua: &Lua, memory: &Value) -> Result<Vec<u8>, String> {
    let Value::Table(t) = memory else {
        return Err(format!(
            "memory: memory is a {}, not a table; only a table can be kept in a save",
            type_name(memory)
        ));
    };
    let getmetatable: Function = lua
        .globals()
        .get("getmetatable")
        .map_err(|e| format!("memory: cannot look up getmetatable ({e})"))?;
    let mut w = Writer::new();
    let mut seen = vec![t.to_pointer()];
    let mut ancestors = vec![t.to_pointer()];
    table(&getmetatable, t, &mut w, 0, &mut seen, &mut ancestors)?;
    Ok(w.finish())
}

pub(crate) fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Nil => "nil",
        Value::Boolean(_) => "boolean",
        Value::Integer(_) | Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Table(_) => "table",
        Value::Function(_) => "function",
        Value::Thread(_) => "thread",
        _ => "userdata",
    }
}

fn table(
    getmetatable: &Function,
    t: &Table,
    w: &mut Writer,
    depth: usize,
    seen: &mut Vec<*const c_void>,
    ancestors: &mut Vec<*const c_void>,
) -> Result<(), String> {
    let metatable = getmetatable
        .call::<Value>(Value::Table(t.clone()))
        .map_err(|e| format!("memory: cannot check a table's metatable ({e})"))?;
    if !matches!(metatable, Value::Nil) {
        return Err(
            "memory: a table has a metatable, which a save cannot keep (metatables are not data)"
                .to_owned(),
        );
    }
    // `pairs` here is the sandbox's: it refuses table/function keys with an error naming
    // the key's type, which propagates as this table's refusal (never a silently dropped
    // entry). A metatable's `__pairs` cannot hijack the walk: it was refused just above.
    let entries: Vec<(Value, Value)> = t
        .pairs::<Value, Value>()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("memory: cannot read a table's entries ({e})"))?;
    w.varint(entries.len() as u64);
    for (k, v) in &entries {
        value(getmetatable, k, w, depth, seen, ancestors, true)?;
        value(getmetatable, v, w, depth, seen, ancestors, false)?;
    }
    Ok(())
}

fn value(
    getmetatable: &Function,
    v: &Value,
    w: &mut Writer,
    depth: usize,
    seen: &mut Vec<*const c_void>,
    ancestors: &mut Vec<*const c_void>,
    is_key: bool,
) -> Result<(), String> {
    match v {
        Value::Boolean(b) => w.u8(u8::from(*b)),
        Value::Integer(i) => {
            w.u8(2);
            w.signed(*i);
        }
        Value::Number(x) => {
            w.u8(3);
            w.f64(*x);
        }
        Value::String(s) => {
            w.u8(4);
            w.bytes_with_length(&s.as_bytes());
        }
        Value::Table(t) => {
            if is_key {
                return Err(
                    "memory: a table is keyed by a table, which a save cannot keep".to_owned(),
                );
            }
            if depth + 1 >= DEPTH {
                return Err(
                    "memory: a table is nested too deep for a save (past the depth cap)".to_owned(),
                );
            }
            let ptr = t.to_pointer();
            if ancestors.contains(&ptr) {
                return Err(
                    "memory: a table holds itself (a cycle), which a save cannot keep".to_owned(),
                );
            }
            if seen.contains(&ptr) {
                return Err(
                    "memory: the same table is aliased (reached twice), which a save cannot keep"
                        .to_owned(),
                );
            }
            seen.push(ptr);
            ancestors.push(ptr);
            w.u8(5);
            let written = table(getmetatable, t, w, depth + 1, seen, ancestors);
            ancestors.pop();
            written?;
        }
        other => {
            return Err(format!(
                "memory: a {} cannot be kept in a save ({} are not data)",
                type_name(other),
                type_name(other)
            ));
        }
    }
    Ok(())
}

/// The `memory` table from bytes written by [`write`] (an empty one from none). Tables nested
/// deeper than [`DEPTH`] are an error: the writer never emits them, so a save that holds them
/// is corrupt, and refusing it here keeps a crafted blob from recursing without bound (the
/// depth check fires before descending, so the recursion itself stays shallow).
pub(crate) fn read(lua: &Lua, bytes: &[u8]) -> mlua::Result<Table> {
    check(bytes).map_err(|e| mlua::Error::runtime(format!("memory: {e}")))?;
    if bytes.is_empty() {
        return lua.create_table();
    }
    let mut r = Reader::new(bytes);
    let bad = |e: creeer_math::codec::DecodeError| mlua::Error::runtime(format!("memory: {e}"));
    let t = read_table(lua, &mut r, 0).map_err(bad)?;
    r.end().map_err(bad)?;
    Ok(t)
}

/// Whether `bytes` are `memory` as [`write`] could have written them (in particular nested at
/// most [`DEPTH`] deep), without building any Lua value. A save loader runs this before
/// constructing anything, so a hostile blob is refused before it can spend memory or time.
pub(crate) fn check(bytes: &[u8]) -> Result<(), creeer_math::codec::DecodeError> {
    if bytes.is_empty() {
        return Ok(());
    }
    let mut r = Reader::new(bytes);
    skip_table(&mut r, 0)?;
    r.end()
}

fn skip_table(r: &mut Reader<'_>, depth: usize) -> Result<(), creeer_math::codec::DecodeError> {
    if depth > DEPTH {
        return Err(r.error("memory nested too deep"));
    }
    for _ in 0..r.count(2)? {
        skip_value(r, depth)?;
        skip_value(r, depth)?;
    }
    Ok(())
}

fn skip_value(r: &mut Reader<'_>, depth: usize) -> Result<(), creeer_math::codec::DecodeError> {
    match r.u8()? {
        0 | 1 => Ok(()),
        2 => {
            r.signed()?;
            Ok(())
        }
        3 => {
            r.f64()?;
            Ok(())
        }
        4 => {
            r.bytes_with_length()?;
            Ok(())
        }
        5 => skip_table(r, depth + 1),
        _ => Err(r.error("not a value")),
    }
}

fn read_table(
    lua: &Lua,
    r: &mut Reader<'_>,
    depth: usize,
) -> Result<Table, creeer_math::codec::DecodeError> {
    // `check` has already bounded the depth; this keeps the recursion bounded on its own too.
    if depth > DEPTH {
        return Err(r.error("memory nested too deep"));
    }
    let t = lua
        .create_table()
        .map_err(|_| r.error("no memory for a table"))?;
    for _ in 0..r.count(2)? {
        let k = read_value(lua, r, depth)?;
        let v = read_value(lua, r, depth)?;
        t.raw_set(k, v).map_err(|_| r.error("not a key"))?;
    }
    Ok(t)
}

fn read_value(
    lua: &Lua,
    r: &mut Reader<'_>,
    depth: usize,
) -> Result<Value, creeer_math::codec::DecodeError> {
    Ok(match r.u8()? {
        0 => Value::Boolean(false),
        1 => Value::Boolean(true),
        2 => Value::Integer(r.signed()?),
        3 => Value::Number(r.f64()?),
        4 => {
            let bytes = r.bytes_with_length()?;
            Value::String(lua.create_string(bytes).map_err(|_| r.error("no memory"))?)
        }
        5 => Value::Table(read_table(lua, r, depth + 1)?),
        _ => return Err(r.error("not a value")),
    })
}
