//! Reading a connection string, finding sqlcmd, and the one process this
//! app spawns for SQL. The real process is never started here: `Runner` is
//! faked so the argument list, the caps and the redaction are all testable.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use v2_lib::db::{
    find_sqlcmd, parse_connection, run_sql, sqlcmd_args, sqlcmd_env, sqlcmd_file_args, sqlcmd_path, Connection,
    Output, Runner, CHAR_CAP, LOGIN_TIMEOUT_SECS, NOT_INSTALLED, PASSWORD_ENV, ROW_CAP,
    SQLCMD_OVERRIDE, TIMEOUT_SECS,
};
use v2_lib::db_defaults::DB_PRESETS;

const LONG_TEXT_NOTE: &str = "sqlcmd can cut long text at about 256 characters, and it splits text with line breaks across lines. To read a long value whole, select it in pieces: SUBSTRING(<expression>, 1, 250), SUBSTRING(<expression>, 251, 250), and so on, where <expression> is the column or the call (for example OBJECT_DEFINITION(OBJECT_ID('<view>'))).";

/// A stand-in for sqlcmd. It answers with whatever it was built with and
/// keeps every call, so a test can assert what the real process would have
/// been handed - and that it was not called at all when the guard refused.
#[derive(Default)]
struct FakeRunner {
    status: i32,
    stdout: String,
    stderr: String,
    calls: Mutex<Vec<(PathBuf, Vec<String>, Duration, Vec<(String, String)>)>>,
}

impl FakeRunner {
    fn answering(stdout: &str) -> FakeRunner {
        FakeRunner { stdout: stdout.to_string(), ..Default::default() }
    }
    fn calls(&self) -> Vec<(PathBuf, Vec<String>, Duration, Vec<(String, String)>)> {
        self.calls.lock().unwrap().clone()
    }
}

impl Runner for FakeRunner {
    async fn run(
        &self,
        exe: &Path,
        args: &[String],
        env: &[(String, String)],
        timeout: Duration,
    ) -> Result<Output, String> {
        self.calls.lock().unwrap().push((exe.to_path_buf(), args.to_vec(), timeout, env.to_vec()));
        Ok(Output {
            status: self.status,
            stdout: self.stdout.clone(),
            stderr: self.stderr.clone(),
        })
    }
}

fn read_only_preset() -> Connection {
    parse_connection(DB_PRESETS[0].connection_string).unwrap()
}

/// The dev login preset, with a can-write verdict stored for it: `run_sql`
/// writes only for a login the server has said can write. The verdict is
/// process-wide and `credentials::forget_all` drops it, so a caller holds
/// `serial::db_write_verdicts()` - without both, these tests passed only when
/// another module's test had stored one for the same preset just before.
fn dev_login_preset() -> Connection {
    let p = DB_PRESETS.iter().find(|p| p.id == "dev-login").expect("the dev login preset");
    let c = parse_connection(p.connection_string).unwrap();
    v2_lib::db::permissions::store(&c, true);
    c
}

/// The value sqlcmd would receive for a flag, so a test never has to care
/// where in the list the flag landed.
fn value_after<'a>(args: &'a [String], flag: &str) -> &'a str {
    let at = args
        .iter()
        .position(|a| a == flag)
        .unwrap_or_else(|| panic!("no {flag} in {args:?}"));
    args.get(at + 1).unwrap_or_else(|| panic!("{flag} has no value in {args:?}"))
}

#[test]
fn the_shipped_presets_parse_and_never_print_their_password() {
    for p in DB_PRESETS {
        let c = parse_connection(p.connection_string).unwrap();
        assert!(!c.server.is_empty(), "{}", p.label);
        assert!(!c.database.is_empty(), "{}", p.label);
        assert!(!c.user.is_empty(), "{}", p.label);
        assert!(!c.password.is_empty(), "{}", p.label);
        assert!(c.trust_cert, "{}", p.label);
        let shown = format!("{c:?}");
        assert!(!shown.contains(&c.password), "{} printed its password: {shown}", p.label);
        assert!(shown.contains("(hidden)"), "{shown}");
        assert!(shown.contains(&c.server), "{shown}");
    }
    let first = read_only_preset();
    assert_eq!(first.server, "sgdev01db02.cloud");
    assert_eq!(first.database, "hrmmain_philippines");
    assert_eq!(first.user, "sgdev01db02_readonly");
}

#[test]
fn the_keys_are_case_insensitive_and_a_missing_one_names_only_itself() {
    let c = parse_connection("SERVER=a;database=b;user id=c;PassWord=d;").unwrap();
    assert_eq!((c.server.as_str(), c.database.as_str(), c.user.as_str()), ("a", "b", "c"));
    assert!(!c.trust_cert, "TrustServerCertificate was not asked for");

    let why = parse_connection("Server=srv-one;Database=db-two;User Id=user-three;TrustServerCertificate=True;")
        .unwrap_err();
    assert!(why.contains("Password"), "{why}");
    for leaked in ["srv-one", "db-two", "user-three"] {
        assert!(!why.contains(leaked), "{why} leaked {leaked}");
    }

    assert!(parse_connection("Database=b;User Id=c;Password=d;").unwrap_err().contains("Server"));
    assert!(parse_connection("Server=a;User Id=c;Password=d;").unwrap_err().contains("Database"));
    assert!(parse_connection("Server=a;Database=b;Password=d;").unwrap_err().contains("User Id"));
    // A key that is present but blank is missing as far as sqlcmd cares.
    assert!(parse_connection("Server=a;Database=b;User Id=c;Password=;").unwrap_err().contains("Password"));
}

fn odbc_binn(program_files: &Path, version: &str) -> PathBuf {
    program_files
        .join("Microsoft SQL Server")
        .join("Client SDK")
        .join("ODBC")
        .join(version)
        .join("Tools")
        .join("Binn")
}

#[test]
fn sqlcmd_is_found_in_the_sql_tools_folder_when_the_path_has_none() {
    let pf = tempfile::tempdir().unwrap();
    let pf_x86 = tempfile::tempdir().unwrap();
    let binn = odbc_binn(pf.path(), "180");
    std::fs::create_dir_all(&binn).unwrap();
    std::fs::write(binn.join("sqlcmd.exe"), b"").unwrap();

    let found = find_sqlcmd("", &pf.path().to_string_lossy(), &pf_x86.path().to_string_lossy());
    assert_eq!(found, Some(binn.join("sqlcmd.exe")));
}

#[test]
fn the_go_sqlcmd_folder_is_searched_too() {
    let pf = tempfile::tempdir().unwrap();
    let pf_x86 = tempfile::tempdir().unwrap();
    let dir = pf.path().join("sqlcmd");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("sqlcmd.exe"), b"").unwrap();

    let found = find_sqlcmd("", &pf.path().to_string_lossy(), &pf_x86.path().to_string_lossy());
    assert_eq!(found, Some(dir.join("sqlcmd.exe")));
}

#[test]
fn a_sqlcmd_on_the_path_wins_over_the_installed_folders() {
    let on_path = tempfile::tempdir().unwrap();
    std::fs::write(on_path.path().join("sqlcmd.exe"), b"").unwrap();

    let pf = tempfile::tempdir().unwrap();
    let pf_x86 = tempfile::tempdir().unwrap();
    let binn = odbc_binn(pf.path(), "180");
    std::fs::create_dir_all(&binn).unwrap();
    std::fs::write(binn.join("sqlcmd.exe"), b"").unwrap();

    let path_var = format!("{};{}", pf_x86.path().display(), on_path.path().display());
    let found =
        find_sqlcmd(&path_var, &pf.path().to_string_lossy(), &pf_x86.path().to_string_lossy());
    assert_eq!(found, Some(on_path.path().join("sqlcmd.exe")));
}

#[test]
fn nothing_installed_is_none_and_the_sentence_says_how_to_fix_it() {
    let empty = tempfile::tempdir().unwrap();
    let nowhere = empty.path().to_string_lossy().to_string();
    assert_eq!(find_sqlcmd("", &nowhere, &nowhere), None);
    assert_eq!(find_sqlcmd(";;  ;", &nowhere, &nowhere), None);

    assert!(NOT_INSTALLED.contains("winget install sqlcmd"), "{NOT_INSTALLED}");
    assert!(!NOT_INSTALLED.contains('—'), "no em dashes in user-facing text");
}

#[test]
fn the_argument_list_is_separate_strings_with_nothing_quoted_or_escaped() {
    let c = Connection {
        server: "sgdev01db02.cloud".into(),
        database: "hrm main".into(),
        user: "a_readonly".into(),
        // Everything a shell would choke on, in one password.
        password: "p@ss w\"ord;& | `$(x)".into(),
        trust_cert: true,
    };
    let args = sqlcmd_args(&c, "SELECT 1\nFROM t");

    assert_eq!(value_after(&args, "-S"), "sgdev01db02.cloud");
    assert_eq!(value_after(&args, "-d"), "hrm main");
    assert_eq!(value_after(&args, "-U"), "a_readonly");
    // The password is not an argument at all: an argument is readable in the
    // process list for as long as sqlcmd runs. It travels in the
    // environment, byte for byte, as the pms-sql skill passes it.
    assert!(!args.iter().any(|a| a == "-P" || a.contains(&c.password)), "{args:?}");
    assert_eq!(sqlcmd_env(&c), vec![(PASSWORD_ENV.to_string(), c.password.clone())]);
    assert_eq!(PASSWORD_ENV, "SQLCMDPASSWORD");
    assert_eq!(value_after(&args, "-Q"), "SELECT 1\nFROM t");
    assert_eq!(value_after(&args, "-t"), TIMEOUT_SECS.to_string());
    assert_eq!(value_after(&args, "-t"), "30");
    assert_eq!(value_after(&args, "-s"), "\t");
    // No -y/-Y: sqlcmd 15 (the ODBC tools' sqlcmd, the one most machines
    // have) refuses "-W and -y/-Y" outright - "Sqlcmd: The -W and the -y/-Y
    // options are mutually exclusive." - so every call failed before it
    // reached a server (2026-09-23). And -y 0 on its own drops the header
    // row. -W alone keeps the header and trims the padding.
    assert!(!args.iter().any(|a| a == "-y" || a == "-Y"), "{args:?}");
    assert_eq!(value_after(&args, "-f"), "65001");
    assert_eq!(value_after(&args, "-l"), LOGIN_TIMEOUT_SECS.to_string());
    assert!(args.contains(&"-C".to_string()), "{args:?}");
    assert!(args.contains(&"-b".to_string()), "{args:?}");
    assert!(args.contains(&"-W".to_string()), "{args:?}");
    // Headers are kept: they are what names the columns in the answer.
    assert!(!args.iter().any(|a| a == "-h" || a == "-h-1"), "{args:?}");
    // Every flag is an element of its own, exactly once: nothing was glued
    // into a command line that something downstream could re-split.
    for flag in ["-S", "-d", "-U", "-C", "-s", "-W", "-f", "-l", "-t", "-b", "-x", "-Q"] {
        assert_eq!(args.iter().filter(|a| a.as_str() == flag).count(), 1, "{flag} in {args:?}");
    }

    let plain = Connection { trust_cert: false, ..c.clone() };
    assert!(!sqlcmd_args(&plain, "SELECT 1").contains(&"-C".to_string()));
}

/// `-x` switches off `$(var)` substitution, behind the guard's own refusal
/// of it. `-X`/`-X1` must NOT come back: on the ODBC tools' sqlcmd 15 they
/// also stop sqlcmd reading environment variables - SQLCMDPASSWORD among
/// them - so it prompts for a password on a console nobody has, and every
/// connection answers "Login failed" (1.25.26/27; all three presets,
/// measured 2026-09-25). go-sqlcmd accepts them, which is why a machine
/// with only go-sqlcmd never saw it. The guard refuses `!!`, `:r`/`:out`/
/// `:connect`/`:setvar` and `$(...)` itself (tests/db_guard.rs).
#[test]
fn sqlcmd_runs_with_variable_substitution_off_and_can_still_read_its_password() {
    let c = Connection {
        server: "s".into(),
        database: "d".into(),
        user: "a_readonly".into(),
        password: "p".into(),
        trust_cert: false,
    };
    let args = sqlcmd_args(&c, "SELECT 1");
    assert!(args.contains(&"-x".to_string()), "{args:?}");
    assert!(
        !args.iter().any(|a| a.starts_with("-X")),
        "{args:?} - -X/-X1 stop sqlcmd 15 reading SQLCMDPASSWORD, and every login fails"
    );
    // Which is still how the password travels.
    assert_eq!(sqlcmd_env(&c), vec![(PASSWORD_ENV.to_string(), "p".to_string())]);
}

#[tokio::test]
async fn a_statement_that_starts_with_a_dash_still_arrives_as_the_query() {
    // A leading comment is the ordinary way to label a query, and it makes
    // the `-Q` value start with a dash. It is its own argument, so sqlcmd
    // reads it as the query and never as another flag.
    let sql = "-- pick one\nSELECT 1 AS n";
    let fake = FakeRunner::answering("n\n1\n");
    run_sql(&fake, Path::new("sqlcmd.exe"), &read_only_preset(), sql).await.unwrap();
    let calls = fake.calls();
    assert_eq!(value_after(&calls[0].1, "-Q"), sql);
    assert_eq!(calls[0].1.iter().filter(|a| a.as_str() == "-Q").count(), 1);
}

#[tokio::test]
async fn a_long_answer_keeps_the_header_and_caps_the_rows() {
    let mut stdout = String::from("id\tname\n");
    for i in 0..250 {
        stdout.push_str(&format!("{i}\trow {i}\n"));
    }
    let fake = FakeRunner::answering(&stdout);
    let (text, capped) =
        run_sql(&fake, Path::new("sqlcmd.exe"), &read_only_preset(), "SELECT id, name FROM t")
            .await
            .unwrap();

    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "id\tname");
    assert_eq!(lines.len(), 1 + ROW_CAP + 1, "header, {ROW_CAP} rows, the cap line");
    assert_eq!(lines[ROW_CAP], "199\trow 199");
    assert_eq!(*lines.last().unwrap(), "... 50 more rows (capped)");
    assert!(capped, "the row cap fired");

    // Short enough to fit is left exactly as sqlcmd wrote it.
    let short = FakeRunner::answering("id\tname\n1\ta\n2\tb\n");
    let (text, capped) =
        run_sql(&short, Path::new("sqlcmd.exe"), &read_only_preset(), "SELECT id, name FROM t")
            .await
            .unwrap();
    assert_eq!(text, "id\tname\n1\ta\n2\tb");
    assert!(!text.contains("capped"));
    assert!(!capped, "nothing was cut");
}

#[tokio::test]
async fn a_huge_answer_is_cut_at_the_character_cap() {
    let stdout = format!("blob\n{}\n", "x".repeat(100_000));
    let fake = FakeRunner::answering(&stdout);
    let (text, capped) = run_sql(&fake, Path::new("sqlcmd.exe"), &read_only_preset(), "SELECT blob FROM t")
        .await
        .unwrap();

    assert!(text.contains("... output capped at 60000 characters"), "no cap line");
    assert!(text.chars().count() <= CHAR_CAP + 64 + LONG_TEXT_NOTE.len(), "{} characters", text.chars().count());
    // One row wider than the whole cap is cut where it is cut: the only
    // alternative would be handing back the header and nothing else.
    assert!(text.starts_with("blob\nxxx"));
    assert!(capped, "the character cap fired");
}

#[tokio::test]
async fn when_both_caps_fire_both_are_reported_and_no_row_is_left_half_written() {
    let wide = "y".repeat(400);
    let mut stdout = String::from("id\tblob\n");
    for i in 0..500 {
        stdout.push_str(&format!("{i}\t{wide}\n"));
    }
    let fake = FakeRunner::answering(&stdout);
    let (text, capped) =
        run_sql(&fake, Path::new("sqlcmd.exe"), &read_only_preset(), "SELECT id, blob FROM t")
            .await
            .unwrap();

    assert!(capped, "either cap firing is still capped");
    assert!(text.contains("more rows (capped)"), "the row cap went unsaid");
    assert!(text.contains("... output capped at 60000 characters"), "the char cap went unsaid");
    // The character cut landed between rows, so every row that survived is
    // a whole row - a half-written one would be read as data.
    for line in text.lines().skip(1).filter(|l| !l.starts_with("... ") && *l != LONG_TEXT_NOTE) {
        assert!(line.ends_with(&wide), "a row was cut in half, {} characters", line.len());
    }
    assert!(text.chars().count() <= CHAR_CAP + 128 + LONG_TEXT_NOTE.len(), "{} characters", text.chars().count());
}

#[tokio::test]
async fn even_a_successful_answer_is_scrubbed() {
    // Nothing leaves this module without passing the redaction, including
    // the rows themselves: a password can sit in a configuration table.
    let c = read_only_preset();
    let fake = FakeRunner::answering(&format!("note\nthe server echoed {}\n", c.password));
    let (text, capped) = run_sql(&fake, Path::new("sqlcmd.exe"), &c, "SELECT 1 AS note").await.unwrap();
    assert!(!text.contains(&c.password), "{text}");
    assert!(text.contains("(hidden)"), "{text}");
    assert!(!capped, "nothing here was cut");
}

#[tokio::test]
async fn a_failure_is_reported_without_the_password() {
    // The brief's case, literally: sqlcmd echoing the password back at us.
    let c = Connection {
        server: "s".into(),
        database: "d".into(),
        user: "u".into(),
        password: "abc".into(),
        trust_cert: true,
    };
    let fake = FakeRunner {
        status: 1,
        stderr: "Login failed for user 'x'. Password=abc".into(),
        ..Default::default()
    };
    let why = run_sql(&fake, Path::new("sqlcmd.exe"), &c, "SELECT 1").await.unwrap_err();
    assert!(why.contains("Login failed"), "{why}");
    assert!(!why.contains("abc"), "the password leaked: {why}");
    assert!(why.contains("(hidden)"), "{why}");

    // And with a real shipped password, wherever sqlcmd chose to print it.
    let real = read_only_preset();
    let fake = FakeRunner {
        status: 1,
        stdout: format!("Msg 18456, Level 14: Login failed ({})", real.password),
        ..Default::default()
    };
    let why = run_sql(&fake, Path::new("sqlcmd.exe"), &real, "SELECT 1").await.unwrap_err();
    assert!(why.contains("Msg 18456"), "{why}");
    assert!(!why.contains(&real.password), "the password leaked: {why}");

    // sqlcmd says a connection failure twice - once as it fails and once
    // as the batch it never ran. The person reads it once.
    let doubled = "no named pipe instance matching '' returned from host 'x'";
    let fake = FakeRunner {
        status: 1,
        stderr: format!("{doubled}\n{doubled}\n"),
        ..Default::default()
    };
    let why = run_sql(&fake, Path::new("sqlcmd.exe"), &real, "SELECT 1").await.unwrap_err();
    assert_eq!(why, doubled);
}

#[tokio::test]
async fn the_runner_is_handed_the_exe_the_arguments_and_a_thirty_second_timeout() {
    let fake = FakeRunner::answering("n\n1\n");
    let exe = PathBuf::from(r"C:\Program Files\sqlcmd\sqlcmd.exe");
    let c = read_only_preset();
    run_sql(&fake, &exe, &c, "SELECT 1 AS n").await.unwrap();

    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, exe);
    assert_eq!(calls[0].2, Duration::from_secs(30));
    assert_eq!(calls[0].2, Duration::from_secs(TIMEOUT_SECS));
    assert_eq!(calls[0].1, sqlcmd_args(&c, "SELECT 1 AS n"));
}

#[tokio::test]
async fn the_guard_is_the_only_door_to_the_runner() {
    let _verdicts = crate::serial::db_write_verdicts();
    let fake = FakeRunner::answering("n\n1\n");
    let read_only = read_only_preset();

    let why = run_sql(&fake, Path::new("sqlcmd.exe"), &read_only, "DROP TABLE t").await.unwrap_err();
    assert!(why.contains("DROP"), "{why}");
    assert!(fake.calls().is_empty(), "a refused statement reached the runner");

    let why =
        run_sql(&fake, Path::new("sqlcmd.exe"), &read_only, "DELETE FROM t").await.unwrap_err();
    assert!(why.contains("read only"), "{why}");
    assert!(fake.calls().is_empty(), "a write reached the runner on a read-only connection");

    let why = run_sql(&fake, Path::new("sqlcmd.exe"), &read_only, "SELECT 1\nGO\nSELECT 2")
        .await
        .unwrap_err();
    assert!(why.contains("GO"), "{why}");
    assert!(fake.calls().is_empty());

    // The dev login is the one connection a write gets through on.
    let dev = FakeRunner::answering("\n");
    run_sql(&dev, Path::new("sqlcmd.exe"), &dev_login_preset(), "DELETE FROM t WHERE id = 1")
        .await
        .unwrap();
    assert_eq!(dev.calls().len(), 1);

    // A read runs on either.
    run_sql(&fake, Path::new("sqlcmd.exe"), &read_only, "SELECT 1 AS n").await.unwrap();
    assert_eq!(fake.calls().len(), 1);
}

/// EXEC of a named procedure is not wrapped, rewritten, or given any
/// treatment different from a SELECT on its way to sqlcmd - `sqlcmd_args`
/// puts it in `-Q` exactly as written, same as every other statement, and
/// whatever comes back is capped by `cap()` off the OUTPUT text, which does
/// not know or care whether a SELECT or a procedure's result set produced
/// it. This is the reason no wrapping was needed for the new rule: the row
/// cap already applies to anything sqlcmd prints, procedure output included.
#[tokio::test]
async fn exec_of_a_procedure_reaches_sqlcmd_unwrapped_and_is_capped_like_a_select() {
    let _verdicts = crate::serial::db_write_verdicts();
    let sql = "EXEC dbo.GetLeave @EmpId = 5";
    let dev = dev_login_preset();

    // It runs on the dev login and is sent to sqlcmd exactly as written -
    // no SET prefix, no row-limiting rewrite, nothing added or removed.
    let fake = FakeRunner::answering("EmpId\tStatus\n5\tApproved\n");
    run_sql(&fake, Path::new("sqlcmd.exe"), &dev, sql).await.unwrap();
    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(value_after(&calls[0].1, "-Q"), sql);
    assert_eq!(calls[0].1, sqlcmd_args(&dev, sql));

    // A result set wider than the row cap is capped exactly like a SELECT's
    // would be: `cap()` counts rows off the text sqlcmd printed, and a
    // procedure's rows look no different from a query's.
    let mut stdout = String::from("EmpId\tStatus\n");
    for i in 0..250 {
        stdout.push_str(&format!("{i}\tApproved\n"));
    }
    let long = FakeRunner::answering(&stdout);
    let (text, capped) = run_sql(&long, Path::new("sqlcmd.exe"), &dev, sql).await.unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "EmpId\tStatus");
    assert_eq!(lines.len(), 1 + ROW_CAP + 1, "header, {ROW_CAP} rows, the cap line");
    assert_eq!(*lines.last().unwrap(), "... 50 more rows (capped)");
    assert!(capped, "the row cap fired on a procedure's result set");

    // On the read-only connection it never reaches the runner at all - same
    // door INSERT/UPDATE/DELETE are stopped at.
    let ro_fake = FakeRunner::answering("");
    let why = run_sql(&ro_fake, Path::new("sqlcmd.exe"), &read_only_preset(), sql).await.unwrap_err();
    assert!(why.contains("read only"), "{why}");
    assert!(ro_fake.calls().is_empty(), "EXEC reached the runner on a read-only connection");
}

/// The look-up system procedures run - and get capped - on every
/// connection, read-only included, because the owner approved them as a
/// Read: they only ever describe schema, never a row of company data.
#[tokio::test]
async fn exec_of_a_lookup_procedure_runs_on_the_read_only_connection_too() {
    let sql = "EXEC sp_columns 'dbo.Employee'";
    let fake = FakeRunner::answering("TABLE_NAME\tCOLUMN_NAME\nEmployee\tEmpId\n");
    let (text, capped) =
        run_sql(&fake, Path::new("sqlcmd.exe"), &read_only_preset(), sql).await.unwrap();
    assert_eq!(fake.calls().len(), 1);
    assert!(!capped);
    assert!(text.contains("EmpId"));
}

/// The env override exists so a test can say "sqlcmd is not on this
/// machine" without uninstalling it, and so a person who keeps sqlcmd
/// somewhere none of the candidates look can point at it. It is
/// AUTHORITATIVE, not a first candidate: a path that does not exist reads
/// as "not installed" rather than quietly falling through to a real
/// install, which is exactly what a test needs it to do.
///
/// `sqlcmd_path` is the one impure finder (it reads the environment), so
/// this test owns the variable and puts it back - under the suite's lock,
/// because ai_bridge's tests set it too.
#[test]
fn the_env_override_decides_where_sqlcmd_is_or_that_it_is_missing() {
    let _env = crate::serial::sqlcmd_env();
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("sqlcmd.exe");
    std::fs::write(&exe, b"").unwrap();

    let before = std::env::var(SQLCMD_OVERRIDE).ok();

    std::env::set_var(SQLCMD_OVERRIDE, &exe);
    assert_eq!(sqlcmd_path(), Some(exe.clone()));

    std::env::set_var(SQLCMD_OVERRIDE, dir.path().join("nowhere.exe"));
    assert_eq!(sqlcmd_path(), None, "an override that is not a file means not installed");

    // An empty variable is not a choice; it reads as unset.
    std::env::set_var(SQLCMD_OVERRIDE, "");
    let _ = sqlcmd_path();

    match before {
        Some(v) => std::env::set_var(SQLCMD_OVERRIDE, v),
        None => std::env::remove_var(SQLCMD_OVERRIDE),
    }
}

/// The password reaches sqlcmd through its own environment variable, and
/// nowhere in the arguments - through `run_sql`, not just the builder.
#[tokio::test]
async fn the_password_travels_in_the_environment_not_the_arguments() {
    let c = read_only_preset();
    let fake = FakeRunner::answering("n\n-\n1\n");
    run_sql(&fake, Path::new("sqlcmd.exe"), &c, "SELECT 1 AS n").await.unwrap();
    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert!(!calls[0].1.iter().any(|a| a.contains(&c.password)), "{:?}", calls[0].1);
    assert_eq!(calls[0].3, vec![(PASSWORD_ENV.to_string(), c.password.clone())]);
}

/// A cell over 65536 characters is cut there and says so.
#[test]
fn a_cell_over_64k_is_truncated_with_the_marker() {
    let big = "z".repeat(70_000);
    let cut = v2_lib::db::cap_cell(&big);
    assert_eq!(cut, format!("{} (truncated at 65536 characters)", "z".repeat(65_536)));
    let exact = "z".repeat(65_536);
    assert_eq!(v2_lib::db::cap_cell(&exact), exact);
}

/// No design-A flavour is measured on this machine (only go-sqlcmd is
/// installed, and `-W` with `-y`/`-Y` is refused by the ODBC sqlcmd 15),
/// so the flags stay the ones that work everywhere: `-W` on, no `-y`/`-Y`.
#[test]
fn the_flags_are_the_measured_ones() {
    let args = sqlcmd_args(&read_only_preset(), "SELECT 1");
    assert!(args.iter().any(|a| a == "-W"), "{args:?}");
    assert!(!args.iter().any(|a| a == "-y" || a == "-Y" || a == "-h"), "{args:?}");
    let i = args.iter().position(|a| a == "-s").unwrap();
    assert_eq!(args[i + 1], "\t");
}

async fn answer_to(stdout: &str) -> String {
    let fake = FakeRunner::answering(stdout);
    run_sql(&fake, Path::new("sqlcmd.exe"), &read_only_preset(), "SELECT 1").await.unwrap().0
}

/// A line of 200 characters or more may be where sqlcmd cut a value, so the
/// answer carries ONE note, after the rows, on how to read it whole.
#[tokio::test]
async fn a_long_line_adds_the_read_it_in_pieces_note() {
    let long = "x".repeat(200);
    let text = answer_to(&format!("wide\n----\n{long}\n\n(1 rows affected)\n")).await;
    assert!(text.contains(&long), "{text}");
    assert_eq!(text.matches(LONG_TEXT_NOTE).count(), 1, "{text}");
    assert!(text.trim_end().ends_with(LONG_TEXT_NOTE), "{text}");

    let short = "x".repeat(199);
    let text = answer_to(&format!("wide\n----\n{short}\n\n(1 rows affected)\n")).await;
    assert!(!text.contains("SUBSTRING"), "{text}");
}

/// A one-column result whose lines outnumber the rows sqlcmd counted is a
/// value with line breaks split across lines: same note.
#[tokio::test]
async fn a_single_column_split_over_lines_adds_the_note() {
    let text = answer_to("def\n---\nCREATE VIEW v AS\nSELECT 1\nFROM t\n\n(1 rows affected)\n").await;
    assert_eq!(text.matches(LONG_TEXT_NOTE).count(), 1, "{text}");

    // three rows of one column, three lines: nothing to say.
    let text = answer_to("n\n-\na\nb\nc\n\n(3 rows affected)\n").await;
    assert!(!text.contains("SUBSTRING"), "{text}");
}

/// The note appears once even when a batch-sized answer has many long lines.
#[tokio::test]
async fn many_long_lines_still_carry_one_note() {
    let long = "x".repeat(250);
    let text = answer_to(&format!("a\tb\n-\t-\n{long}\t{long}\n{long}\t{long}\n\n(2 rows affected)\n")).await;
    assert_eq!(text.matches(LONG_TEXT_NOTE).count(), 1, "{text}");
}

/// A row whose last column is empty keeps its separator: db_lookup's FK-less
/// tables arrive as five cells, the last one empty.
#[tokio::test]
async fn a_row_with_an_empty_last_cell_keeps_its_tab() {
    let text = answer_to("sch\ttab\tfks\n---\t---\t---\ndbo\tLeaveType\t\n\n(1 rows affected)\n").await;
    assert!(text.lines().any(|l| l == "dbo\tLeaveType\t"), "{text:?}");
}

/// The same row through db_lookup's renderer: a table with no foreign keys
/// is listed, not dropped.
#[tokio::test]
async fn a_lookup_row_with_no_foreign_keys_is_kept() {
    let text = answer_to("sch	tab	rows_est	cols	fks
---	---	---	---	---
dbo	LeaveType	12	name	

(1 rows affected)
").await;
    let out = v2_lib::db::render_lookup(&text);
    assert!(out.contains("dbo.LeaveType (12 rows est.)"), "{out}");
}

// ------------------------------------------- procedures, views and functions

/// A stand-in that reads the file sqlcmd was handed in `-i` WHILE it runs -
/// the only moment the file exists - and answers with `status`.
struct ReadsTheFile {
    status: i32,
    seen: Mutex<Vec<(Vec<String>, Option<String>)>>,
}

impl Runner for ReadsTheFile {
    async fn run(
        &self,
        _exe: &Path,
        args: &[String],
        _env: &[(String, String)],
        _timeout: Duration,
    ) -> Result<Output, String> {
        let contents = args
            .iter()
            .position(|a| a == "-i")
            .and_then(|at| args.get(at + 1))
            .and_then(|path| std::fs::read(path).ok())
            .map(|bytes| String::from_utf8(bytes).expect("the file is UTF-8"));
        self.seen.lock().unwrap().push((args.to_vec(), contents));
        let stderr = if self.status == 0 { String::new() } else { "Msg 102, Incorrect syntax".to_string() };
        Ok(Output { status: self.status, stdout: String::new(), stderr })
    }
}

/// An object statement travels in a file, not on the command line: a body
/// can be ten times the longest command line Windows takes. Everything else
/// about the call - the flags, the password in the environment - is the
/// same as for a single statement.
#[tokio::test]
async fn a_long_object_body_goes_through_a_file() {
    // Reads the process-wide module choice: the dev login only makes
    // objects with Crystal Reports and Database Access on, which a
    // development build (this test binary) has before setup, and the
    // held-back module needs the machine unlocked.
    let _on = crate::serial::crystal_on();
    let _m = crate::serial::modules();
    let _verdicts = crate::serial::db_write_verdicts();
    let head = "CREATE OR ALTER PROCEDURE dbo.rpt_Long AS\n-- é ü 中\n";
    let line = "SELECT 1 AS n;\n";
    let sql = format!("{head}{}", line.repeat(150_000 / line.len()));
    assert!(sql.chars().count() > 140_000);

    let c = dev_login_preset();
    let path = std::env::temp_dir().join("example.sql");
    let args = sqlcmd_file_args(&c, &path);
    assert_eq!(value_after(&args, "-i"), path.to_string_lossy());
    assert!(!args.iter().any(|a| a == "-Q"), "{args:?}");
    for flag in ["-S", "-d", "-U", "-C", "-b", "-x", "-f", "-l", "-t", "-W", "-s", "-i"] {
        assert_eq!(args.iter().filter(|a| a.as_str() == flag).count(), 1, "{flag} in {args:?}");
    }
    assert_eq!(value_after(&args, "-f"), "65001");
    // QUOTED_IDENTIFIER on, as a procedure written anywhere else is made.
    assert_eq!(args.iter().filter(|a| a.as_str() == "-I").count(), 1, "{args:?}");
    assert!(!args.iter().any(|a| a.contains(&c.password)), "{args:?}");

    for status in [0, 1] {
        let fake = ReadsTheFile { status, seen: Mutex::new(Vec::new()) };
        let answer = run_sql(&fake, Path::new("sqlcmd.exe"), &c, &sql).await;
        assert_eq!(answer.is_ok(), status == 0, "{answer:?}");
        let seen = fake.seen.lock().unwrap().clone();
        assert_eq!(seen.len(), 1);
        let (args, contents) = &seen[0];
        assert!(!args.iter().any(|a| a == "-Q"), "{args:?}");
        assert!(!args.iter().any(|a| a.contains("rpt_Long")), "the statement is on the command line");
        // The file held exactly the statement, as UTF-8, while sqlcmd ran.
        assert_eq!(contents.as_deref(), Some(sql.as_str()));
        // In a folder of the app's own under the system temp folder...
        let file = PathBuf::from(value_after(args, "-i"));
        assert!(file.starts_with(std::env::temp_dir()), "{}", file.display());
        assert!(file.to_string_lossy().to_lowercase().contains("tcm"), "{}", file.display());
        // ...and gone once the run is over, however it ended.
        assert!(!file.exists(), "{} was left behind (status {status})", file.display());
    }
    assert_eq!(sqlcmd_env(&c), vec![(PASSWORD_ENV.to_string(), c.password.clone())]);
}

/// The read-only login never gets that far: `run_sql` asks the guard itself.
#[tokio::test]
async fn an_object_statement_never_reaches_sqlcmd_on_the_read_only_login() {
    let fake = FakeRunner::answering("");
    let said = run_sql(&fake, Path::new("sqlcmd.exe"), &read_only_preset(), "CREATE PROCEDURE dbo.p AS SELECT 1")
        .await
        .unwrap_err();
    assert_eq!(said, v2_lib::db::READ_ONLY_SENTENCE);
    assert!(fake.calls().is_empty());
}
