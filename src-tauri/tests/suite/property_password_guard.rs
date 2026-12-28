//! The password guard's rule on generated SQL: however the column is written
//! and whatever stands around it, the statement is refused. The examples are
//! in `db_password_guard`.

use crate::property::config;
use proptest::prelude::*;
use proptest::sample::select;
use v2_lib::db::password_guard::{check, Protected, NAME_THE_COLUMNS, PASSWORD_COLUMN_REFUSED};

const COLUMN: &str = "USRACC_PASSWORD";
const TABLE: &str = "HS_SM_USER_ACCOUNT";

fn protected() -> Vec<Protected> {
    vec![Protected { table: format!("PeoplesHR.{TABLE}"), password_column: Some(COLUMN.into()) }]
}

/// Each letter as it is, in lower case, or full width in either case; a
/// double S may be a sharp one.
fn spelled(name: &'static str) -> impl Strategy<Value = Vec<char>> {
    (proptest::collection::vec(0..6u8, name.len()), 0..4u8).prop_map(move |(how, sharp)| {
        let mut chars: Vec<char> = name
            .chars()
            .zip(how)
            .map(|(c, how)| {
                let wide = |c: char| char::from_u32(c as u32 + 0xfee0).unwrap();
                match how {
                    0 | 1 => c,
                    2 | 3 => c.to_ascii_lowercase(),
                    4 => wide(c),
                    _ => wide(c.to_ascii_lowercase()),
                }
            })
            .collect();
        if let (0, Some(at)) = (sharp, name.find("SS")) {
            chars.splice(at..at + 2, ['ß']);
        }
        chars
    })
}

/// `name` with up to five characters nobody sees put inside it.
fn hiding(name: &'static str, unseen: &'static [char]) -> impl Strategy<Value = String> {
    let cuts = proptest::collection::vec((1..name.len(), select(unseen)), 0..=5);
    (spelled(name), cuts).prop_map(|(mut chars, cuts)| {
        for (at, c) in cuts {
            chars.insert(at, c);
        }
        chars.into_iter().collect()
    })
}

const ZERO_WIDTH: &[char] = &['\u{ad}', '\u{200b}', '\u{200d}', '\u{202a}', '\u{2060}', '\u{2069}', '\u{fe0f}', '\u{feff}'];
/// Inside brackets or quotes a control character is part of the name too.
const UNSEEN_IN_QUOTES: &[char] = &['\u{1}', '\u{1f}', '\u{7f}', '\u{ad}', '\u{200b}', '\u{feff}'];

/// A name the way T-SQL lets it be written: bare, in brackets, in quotes,
/// with trailing spaces inside them, or with a number glued in front.
fn written(name: &'static str) -> impl Strategy<Value = String> {
    prop_oneof![
        3 => hiding(name, ZERO_WIDTH),
        2 => (hiding(name, UNSEEN_IN_QUOTES), " {0,2}").prop_map(|(n, s)| format!("[{n}{s}]")),
        2 => (hiding(name, UNSEEN_IN_QUOTES), " {0,2}").prop_map(|(n, s)| format!("\"{n}{s}\"")),
        1 => (select(&["5", "0x5", "1e5", "$1", "1.5"][..]), hiding(name, ZERO_WIDTH)).prop_map(|(n, w)| format!("{n}{w}")),
    ]
}

/// What may stand between two words. Never empty.
fn gap() -> impl Strategy<Value = String> {
    let one = prop_oneof![
        4 => select(&[" ", "\n", "\t", "\r\n", "\u{a0}", "\u{1}"][..]).prop_map(str::to_string),
        1 => "[a-z*'\\[\" ]{0,8}".prop_map(|c| format!("/*{c}*/")),
        1 => "[a-z*'\\[\" ]{0,8}".prop_map(|c| format!("/* {c} /* {c} */ ' */")),
        1 => "[a-z*'\\[\"/ ]{0,8}".prop_map(|c| format!("--{c}\n")),
    ];
    proptest::collection::vec(one, 1..=3).prop_map(|v| v.concat())
}

/// A whole select-list entry that has nothing to do with the accounts, built
/// to upset a reader that loses its place: quotes, brackets, comment marks.
fn harmless() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-z*\\[\\]\"/ -]{0,8}".prop_map(|s| format!("'{s}'")),
        "[a-z ]{0,4}".prop_map(|s| format!("N'{s}''{s}'")),
        "[a-z'\"*/ -]{1,6}".prop_map(|s| format!("[{s}]")),
        "[a-z ]{1,3}".prop_map(|s| format!("[{s}]]{s}]")),
        "[a-z'\\[*/ -]{1,6}".prop_map(|s| format!("\"{s}\"")),
        "[a-z]{1,3}".prop_map(|s| format!("\"{s}\"\"{s}\"")),
        "[a-z]{1,6}".prop_map(|s| format!("t.{s}x")),
        Just("COUNT(*)".to_string()),
        Just("''".to_string()),
        Just("1.5".to_string()),
    ]
}

fn list() -> impl Strategy<Value = String> {
    proptest::collection::vec(harmless(), 0..4).prop_map(|v| v.iter().map(|e| format!("{e},")).collect())
}

/// A statement that reads or changes `column`, in one of the usual shapes.
fn uses(column: impl Strategy<Value = String>) -> impl Strategy<Value = String> {
    (column, written(TABLE), list(), gap(), gap(), 0..7u8).prop_map(|(col, table, before, g, h, shape)| match shape {
        0 => format!("SELECT{g}{before}{col}{h}FROM{g}PeoplesHR.{table}"),
        1 => format!("SELECT{g}{before}u.{col}{h}AS{g}n{h}FROM{g}{table}{h}u"),
        2 => format!("SELECT{g}1{h}FROM{g}{table}{h}WHERE{g}{col}{h}LIKE{g}'a%'"),
        3 => format!("UPDATE{g}{table}{h}SET{g}{col}{h}={g}'x'"),
        4 => format!("WITH{g}a{h}AS{g}(SELECT{g}{before}{col}{h}n{g}FROM{h}{table}){g}SELECT{h}n{g}FROM{h}a"),
        5 => format!("SELECT{g}LEN({col}){h}FROM{g}{table}"),
        _ => format!("SELECT{g}{before}1{h}FROM{g}{table}{h}ORDER{g}BY{h}{col};"),
    })
}

/// `sql` as the text of an OPENQUERY.
fn sent_on(sql: &str) -> String {
    format!("SELECT a FROM OPENQUERY(srv, '{}')", sql.replace('\'', "''"))
}

proptest! {
    #![proptest_config(config(2000))]

    #[test]
    fn a_statement_that_uses_the_password_column_is_refused(sql in uses(written(COLUMN))) {
        prop_assert_eq!(check(&sql, &protected()), Err(PASSWORD_COLUMN_REFUSED.to_string()));
    }

    #[test]
    fn it_is_refused_when_sent_on_as_a_string_too(sql in uses(written(COLUMN)), twice: bool) {
        let mut sent = sent_on(&sql);
        if twice {
            sent = sent_on(&sent);
        }
        prop_assert_eq!(check(&sent, &protected()), Err(PASSWORD_COLUMN_REFUSED.to_string()));
    }

    #[test]
    fn everything_from_the_account_table_is_refused(
        table in written(TABLE), before in list(), g in gap(), h in gap(),
        star in select(&["*", "u.*", "DISTINCT *", "TOP 5*", "TOP (5) *"][..]),
    ) {
        let sql = format!("SELECT{g}{before}{star}{h}FROM{g}PeoplesHR.{table}{h}u");
        prop_assert_eq!(check(&sql, &protected()), Err(NAME_THE_COLUMNS.to_string()));
    }

    /// The other half of the rule: ordinary work on the table goes through,
    /// the column's name in a comment or a string included.
    #[test]
    fn a_statement_that_does_not_use_it_passes(
        table in written(TABLE), before in list(), g in gap(), h in gap(), name in hiding(COLUMN, ZERO_WIDTH),
    ) {
        let sql = format!(
            "SELECT{g}{before}USRACC_USER_ID{h}FROM{g}{table}{h}/* {name}, * */{g}WHERE{h}n{g}<>{h}'{name}' -- {name}, *"
        );
        prop_assert_eq!(check(&sql, &protected()), Ok(()));
    }

    #[test]
    fn no_text_at_all_breaks_the_reader(sql in any::<String>()) {
        let _ = check(&sql, &protected());
    }
}
