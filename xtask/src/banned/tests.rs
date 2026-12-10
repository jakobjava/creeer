use super::scan::scan_source;
use super::*;

fn hits(src: &str) -> Vec<String> {
    scan_source(src)
        .into_iter()
        .filter(|(_, banned)| *banned)
        .map(|(ident, _)| ident)
        .collect()
}

#[test]
fn word_parts_split_on_snake_camel_and_digits() {
    assert_eq!(split_parts("fell_tree"), ["fell", "tree"]);
    assert_eq!(split_parts("FellingTree"), ["felling", "tree"]);
    assert_eq!(
        split_parts("try_limb_or_buck_crowned"),
        ["try", "limb", "or", "buck", "crowned"]
    );
    assert_eq!(split_parts("URLValue2Bow"), ["url", "value", "bow"]);
    assert_eq!(split_parts("a_felled_trunk"), ["a", "felled", "trunk"]);
}

#[test]
fn inflections_are_banned_and_innocent_lookalikes_are_not() {
    for w in [
        "fell",
        "felling",
        "felled",
        "fells",
        "feller",
        "fellers",
        "limb",
        "limbing",
        "limbed",
        "limbs",
        "buck",
        "bucks",
        "bucking",
        "knap",
        "knapping",
        "knapped",
        "lumber",
        "lumberjack",
        "lumberjacks",
        "carve",
        "carving",
        "carved",
        "carver",
        "carves",
        "chop",
        "chopping",
        "chopped",
        "chopper",
        "rive",
        "riving",
        "riven",
        "quarry",
        "quarries",
        "quarried",
        "debark",
        "debarking",
        "debarked",
    ] {
        assert!(word_is_banned(w), "{w} should be banned");
    }
    for w in [
        "fellow", "bucket", "river", "rivers", "driver", "driven", "fallen", "chopin", "glass",
        "fallback", "carpet", "knapsack",
    ] {
        assert!(!word_is_banned(w), "{w} should be allowed");
    }
}

#[test]
fn comments_strings_and_chars_are_not_identifiers() {
    let src = r##"
        // a fell_tree in a line comment
        /* a chop /* nested knap */ still comment */
        let quoted = "a bucking saw, in a string";
        let raw = r#"carve this"#;
        let raw2 = r"debark and lumber";
        let byte = b"quarry";
        let c = 'x';
        let esc = '\'';
        let uni = '\u{1f600}';
        fn clean_name() {}
    "##;
    assert!(hits(src).is_empty(), "{:?}", hits(src));
}

#[test]
fn lifetimes_do_not_swallow_the_following_code() {
    let src = "fn f<'a>(x: &'a str) -> &'a str { let fell_x = 1; x }";
    assert_eq!(hits(src), ["fell_x"]);
    let src = "let a = 'z'; let mut bucked = 0;";
    assert_eq!(hits(src), ["bucked"]);
}

#[test]
fn declarations_and_uses_are_found() {
    let src = "struct Felling; fn fell_tree() { let _ = KNAP; }";
    assert_eq!(hits(src), ["Felling", "fell_tree", "KNAP"]);
}

#[test]
fn the_allowlist_parses_and_rejects_junk() {
    let ok = parse_allowlist("# debt\n\ncrates/a/b.rs:Felling\ncrates/c.rs:fell_tree\n");
    assert_eq!(ok.unwrap().len(), 2);
    let bad = parse_allowlist("no colon here\ncrates/a.rs:\ncrates/a.rs:x\ncrates/a.rs:x\n");
    assert_eq!(bad.unwrap_err().len(), 3);
}
