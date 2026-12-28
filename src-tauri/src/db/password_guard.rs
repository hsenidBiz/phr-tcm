//! SQL an assistant writes never reads or changes the column that holds the
//! test accounts' passwords.
//!
//! Asked only where assistant SQL enters the bridge. The app's own lookups
//! (`autorun::account_lookup`, Sync Database, the login tools) read that
//! column on purpose, so this is NOT part of `guard`, `query` or the runners.
//!
//! It reads the statement's text, so it stops the ordinary ways and no more: a
//! view, a stored procedure or a synonym that hides the column is not seen,
//! nor is an `INSERT` that lists no columns.

use super::guard::skip_quoted;
use crate::autorun::account_lookup::{password_candidates, AccountLookup};
use std::path::Path;

/// Said for a statement that names the password column.
pub const PASSWORD_COLUMN_REFUSED: &str = "TCM does not let an assistant read or change the column that holds the test accounts' passwords - use sync_account_passwords, search_database_logins or add_database_logins, which keep the password inside TCM";

/// Said for a `*` in a statement that names the account table.
pub const NAME_THE_COLUMNS: &str =
    "name the columns you need from the account table - selecting everything would include its passwords";

/// Said while the environments cannot be read.
pub const ENVIRONMENTS_UNREADABLE_FOR_SQL: &str = "TCM could not read the environments, so it cannot tell which columns hold the test accounts' passwords and will not run or keep this SQL - see Settings, Logs";

/// Said where an environment's username column would answer passwords.
pub fn username_is_a_password(column: &str) -> String {
    format!(
        "the username column {column} looks like a password column, so TCM will not read logins from it for an assistant - the person can set the account lookup in Edit environments and add accounts there"
    )
}

/// The functions whose string argument is SQL the server runs.
const SENDS_A_STRING: &[&str] = &["openquery", "openrowset", "opendatasource"];

/// One account table and its password column (`None`: detected, so any column
/// the detection could pick).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Protected {
    pub table: String,
    pub password_column: Option<String>,
}

impl From<AccountLookup> for Protected {
    fn from(lookup: AccountLookup) -> Self {
        let column = lookup.password_column.trim();
        Protected { password_column: (!column.is_empty()).then(|| column.to_string()), table: lookup.table }
    }
}

/// The lookup the app ships with: protected whatever the environments say.
pub fn shipped() -> Protected {
    AccountLookup::default().into()
}

/// The shipped lookup plus every environment's. An `Err` when the environments
/// file cannot be read, so the caller refuses rather than guess.
pub fn protected_in(root: &Path) -> Result<Vec<Protected>, String> {
    let mut out = vec![shipped()];
    for lookup in crate::environments::read_lookups(root)? {
        let one = Protected::from(lookup);
        if !out.contains(&one) {
            out.push(one);
        }
    }
    Ok(out)
}

enum Token {
    /// A word, or a bracketed or double-quoted name, folded by `fold`.
    Name(String),
    /// The inside of a string literal.
    Literal(String),
    Punct(char),
    /// A word cut into too many parts by invisible characters to be read.
    Unreadable,
}

/// The form two names are compared in, the way the server's usual collation
/// would: no case, no width (`ＰＷＤ` is `PWD`), `ß` as `ss`, no trailing
/// spaces.
fn fold(name: &str) -> String {
    let seen: String = name.chars().filter(|c| !weightless(*c)).collect();
    seen.trim_end()
        .chars()
        .map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            other => other,
        })
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .replace('ß', "ss")
        .replace('ſ', "s")
}

fn zero_width(c: char) -> bool {
    matches!(
        c,
        '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
    )
}

/// A character the server's comparison gives no weight inside a name: a
/// control or a zero-width one.
fn weightless(c: char) -> bool {
    (c.is_control() && !c.is_whitespace()) || zero_width(c)
}

/// Controls are not in: outside brackets and quotes they are white space.
/// The full-width marks are: `fold` reads them as the plain ones.
fn name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '@' | '#' | '$' | '＿' | '＠' | '＃' | '＄') || zero_width(c)
}

/// The most parts of one word that are read every way.
const MOST_PARTS: usize = 32;

/// A bare word. Whether the server joins it across a zero-width character or
/// splits it there is not certain, so every run of its parts is a name: each
/// part, the whole, and what lies between. The last is the last part alone,
/// which is what stands before a `(`.
fn push_word(word: &str, out: &mut Vec<Token>) {
    let parts: Vec<&str> = word.split(zero_width).filter(|p| !p.is_empty()).collect();
    if parts.len() > MOST_PARTS {
        out.push(Token::Unreadable);
        return;
    }
    for end in 1..=parts.len() {
        for start in 0..end {
            out.push(Token::Name(fold(&parts[start..end].concat())));
        }
    }
}

/// Whether the word `name` is `target`, or `target` with a number glued in
/// front: T-SQL ends a number at the first letter, so `TOP 5USRACC_PASSWORD`
/// names the column.
fn is(name: &str, target: &str) -> bool {
    name == target
        || (!target.is_empty() && name.starts_with(|c: char| c.is_ascii_digit() || c == '$') && name.ends_with(target))
}

/// A name as written in a lookup, ready to compare.
fn bare(name: &str) -> String {
    fold(name.trim().trim_matches(['[', ']', '"']))
}

fn detected(name: &str) -> bool {
    !password_candidates(&[(name.to_string(), "varchar".to_string())]).is_empty()
}

/// Whether `name` is a password column: any protected one, whatever its
/// table, or a name the detection would pick.
pub fn is_password_column(name: &str, protected: &[Protected]) -> bool {
    let name = bare(name);
    detected(&name) || protected.iter().filter_map(|p| p.password_column.as_deref()).any(|c| bare(c) == name)
}

/// Why an assistant may not use `lookup`: its username column would answer
/// passwords as logins.
pub fn username_refusal(lookup: &AccountLookup, protected: &[Protected]) -> Option<String> {
    let user = &lookup.username_column;
    (is_password_column(user, protected) || bare(user) == bare(&lookup.password_column))
        .then(|| username_is_a_password(user.trim().trim_matches(['[', ']'])))
}

/// The statement as names, literals and punctuation. Comments are dropped;
/// they, names and strings end where `guard` ends them.
fn tokens(sql: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '-' if chars.peek() == Some(&'-') => {
                chars.by_ref().find(|c| matches!(c, '\n' | '\r'));
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let (mut depth, mut prev) = (1usize, '\0');
                for c in chars.by_ref() {
                    if prev == '/' && c == '*' {
                        depth += 1;
                        prev = '\0';
                    } else if prev == '*' && c == '/' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                        prev = '\0';
                    } else {
                        prev = c;
                    }
                }
            }
            '\'' | '[' | '"' => {
                let close = if c == '[' { ']' } else { c };
                let mut inside = String::new();
                skip_quoted(&mut chars, close, |c| inside.push(c));
                // A doubled closing character is one of it; a single one at
                // the end closed the text.
                let pair = String::from_iter([close, close]);
                let trailing = inside.chars().rev().take_while(|c| *c == close).count();
                if trailing % 2 == 1 {
                    inside.pop();
                }
                let inside = inside.replace(&pair, &close.to_string());
                out.push(if c == '\'' { Token::Literal(inside) } else { Token::Name(fold(&inside)) });
            }
            c if name_char(c) => {
                let mut word = String::from(c);
                while let Some(next) = chars.next_if(|c| name_char(*c)) {
                    word.push(next);
                }
                push_word(&word, &mut out);
            }
            c if c.is_whitespace() || c.is_control() => {}
            other => out.push(Token::Punct(other)),
        }
    }
    out
}

/// Whether the `*` at `at` is the whole argument of `COUNT` or `COUNT_BIG`.
fn counts(tokens: &[Token], at: usize) -> bool {
    at >= 2
        && matches!(&tokens[at - 2], Token::Name(n) if is(n, "count") || is(n, "count_big"))
        && matches!(tokens[at - 1], Token::Punct('('))
        && matches!(tokens.get(at + 1), Some(Token::Punct(')')))
}

/// Refuses `sql` when it names a protected password column, or selects
/// everything in a statement that names a protected table.
pub fn check(sql: &str, protected: &[Protected]) -> Result<(), String> {
    let tokens = tokens(sql);
    if tokens.iter().any(|t| matches!(t, Token::Unreadable)) {
        return Err(PASSWORD_COLUMN_REFUSED.to_string());
    }
    let names = || tokens.iter().filter_map(|t| if let Token::Name(n) = t { Some(n.as_str()) } else { None });
    let everything = tokens
        .iter()
        .enumerate()
        .any(|(at, t)| matches!(t, Token::Punct('*')) && !counts(&tokens, at));
    for one in protected {
        let table = one.table.rsplit('.').next().unwrap_or_default();
        let table = bare(table);
        let on_table = names().any(|n| is(n, &table));
        let column_named = match &one.password_column {
            Some(column) => {
                let column = bare(column);
                names().any(|n| is(n, &column))
            }
            None => on_table && names().any(detected),
        };
        if column_named {
            return Err(PASSWORD_COLUMN_REFUSED.to_string());
        }
        if on_table && everything {
            return Err(NAME_THE_COLUMNS.to_string());
        }
    }
    if names().any(|n| SENDS_A_STRING.iter().any(|f| is(n, f))) {
        for token in &tokens {
            if let Token::Literal(inner) = token {
                check(inner, protected)?;
            }
        }
    }
    Ok(())
}
