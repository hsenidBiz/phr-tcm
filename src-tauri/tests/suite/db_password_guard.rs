//! The guard that keeps the test accounts' password column out of SQL an
//! assistant writes (`db::password_guard`), and the bridge doors it stands at.

use v2_lib::ai_bridge::{route, BridgeContext};
use v2_lib::autorun::account_lookup::AccountLookup;
use v2_lib::db::password_guard::{
    check, protected_in, Protected, ENVIRONMENTS_UNREADABLE_FOR_SQL, NAME_THE_COLUMNS, PASSWORD_COLUMN_REFUSED,
};

fn shipped() -> Vec<Protected> {
    vec![Protected { table: "PeoplesHR.HS_SM_USER_ACCOUNT".into(), password_column: Some("USRACC_PASSWORD".into()) }]
}

fn refused(sql: &str, why: &str) {
    assert_eq!(check(sql, &shipped()), Err(why.to_string()), "{sql}");
}

fn allowed(sql: &str) {
    assert_eq!(check(sql, &shipped()), Ok(()), "{sql}");
}

#[test]
fn the_password_column_is_refused_however_it_is_written() {
    for sql in [
        "SELECT USRACC_PASSWORD FROM PeoplesHR.HS_SM_USER_ACCOUNT",
        "SELECT [usracc_password] FROM PeoplesHR.HS_SM_USER_ACCOUNT",
        "SELECT \"USRACC_PASSWORD\" FROM PeoplesHR.HS_SM_USER_ACCOUNT",
        "SELECT u.USRACC_PASSWORD FROM PeoplesHR.HS_SM_USER_ACCOUNT u",
        "SELECT u./* a */[USRACC_PASSWORD ] FROM HS_SM_USER_ACCOUNT u",
        "UPDATE PeoplesHR.HS_SM_USER_ACCOUNT SET USRACC_PASSWORD = 'x'",
        "SELECT USRACC_USER_ID FROM HS_SM_USER_ACCOUNT WHERE USRACC_PASSWORD LIKE 'a%'",
        "WITH a AS (SELECT 1 AS n), b AS (SELECT USRACC_PASSWORD FROM HS_SM_USER_ACCOUNT) SELECT n FROM a, b",
        "SELECT ＵＳＲＡＣＣ_ＰＡＳＳＷＯＲＤ FROM HS_SM_USER_ACCOUNT",
        "SELECT USRACC＿PASSWORD FROM HS_SM_USER_ACCOUNT",
        "SELECT USRACC_PAßWORD FROM HS_SM_USER_ACCOUNT",
        "SELECT [usracc_paẞword] FROM HS_SM_USER_ACCOUNT",
        "SELECT [USRACC_\u{202a}PASS\u{fe0f}WORD] FROM HS_SM_USER_ACCOUNT",
    ] {
        refused(sql, PASSWORD_COLUMN_REFUSED);
    }
}

#[test]
fn everything_from_the_account_table_is_refused() {
    for sql in [
        "SELECT * FROM HS_SM_USER_ACCOUNT",
        "SELECT u.* FROM [PeoplesHR].[HS_SM_USER_ACCOUNT] u",
        "SELECT TOP (5) /* x */ * FROM PeoplesHR.HS_SM_USER_ACCOUNT",
        "SELECT a.*, b.USRACC_USER_ID FROM Other a JOIN HS_SM_USER_ACCOUNT b ON a.id = b.USRACC_USER_ID",
        "SELECT * FROM HRMDB..\"hs_sm_user_account\"",
        "SELECT COUNT(*), * FROM HS_SM_USER_ACCOUNT",
        "SELECT CHECKSUM(*) FROM HS_SM_USER_ACCOUNT",
    ] {
        refused(sql, NAME_THE_COLUMNS);
    }
}

#[test]
fn a_string_is_read_only_when_the_statement_sends_it_on() {
    for sql in [
        "SELECT a FROM OPENQUERY(srv, 'SELECT USRACC_PASSWORD FROM x')",
        "SELECT a FROM OPENROWSET('p', 'c', 'SELECT [USRACC_PASSWORD] FROM x')",
        "SELECT a FROM OPENDATASOURCE('p', 'USRACC_PASSWORD').d.s.t",
    ] {
        refused(sql, PASSWORD_COLUMN_REFUSED);
    }
    refused("SELECT a FROM OPENQUERY(srv, 'SELECT * FROM PeoplesHR.HS_SM_USER_ACCOUNT')", NAME_THE_COLUMNS);
}

#[test]
fn normal_work_passes() {
    for sql in [
        "SELECT USRACC_USER_ID FROM HS_SM_USER_ACCOUNT",
        "SELECT COUNT(*) FROM HS_SM_USER_ACCOUNT",
        "SELECT count_big ( * ) FROM HS_SM_USER_ACCOUNT",
        "SELECT * FROM dbo.LeaveRequest",
        "SELECT COLUMN_NAME FROM INFORMATION_SCHEMA.COLUMNS WHERE COLUMN_NAME = 'USRACC_PASSWORD'",
        "SELECT 1 -- USRACC_PASSWORD\nFROM HS_SM_USER_ACCOUNT /* USRACC_PASSWORD, * */",
        "SELECT * FROM dbo.Notes WHERE body = N'it''s in HS_SM_USER_ACCOUNT'",
        "SELECT USRACC_PWD_ACTIVATE_DATE FROM HS_SM_USER_ACCOUNT",
    ] {
        allowed(sql);
    }
}

#[test]
fn a_detected_password_column_is_any_candidate_on_that_table() {
    let detected = vec![Protected { table: "[dbo].[Logins]".into(), password_column: None }];
    for sql in ["SELECT UserPwd FROM dbo.Logins", "SELECT [pass_word] FROM logins"] {
        assert_eq!(check(sql, &detected), Err(PASSWORD_COLUMN_REFUSED.to_string()), "{sql}");
    }
    assert_eq!(check("SELECT * FROM dbo.Logins", &detected), Err(NAME_THE_COLUMNS.to_string()));
    for sql in ["SELECT PASSPORT_NO FROM dbo.Employee", "SELECT PwdChangeDate, UserName FROM dbo.Logins"] {
        assert_eq!(check(sql, &detected), Ok(()), "{sql}");
    }
}

#[test]
fn a_changed_lookup_keeps_the_shipped_one_protected() {
    let dir = tempfile::tempdir().unwrap();
    let file = v2_lib::environments::load_or_init(dir.path(), None).unwrap();
    let own = AccountLookup { table: "dbo.Users".into(), username_column: "Login".into(), password_column: "Secret".into() };
    v2_lib::environments::set_account_lookup(dir.path(), &file.active, own).unwrap();
    let protected = protected_in(dir.path()).unwrap();
    for sql in ["SELECT Secret FROM dbo.Users", "SELECT USRACC_PASSWORD FROM HS_SM_USER_ACCOUNT"] {
        assert_eq!(check(sql, &protected), Err(PASSWORD_COLUMN_REFUSED.to_string()), "{sql}");
    }
    assert_eq!(check("SELECT * FROM HS_SM_USER_ACCOUNT", &protected), Err(NAME_THE_COLUMNS.to_string()));
}

#[test]
fn no_environments_file_protects_the_shipped_lookup() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(protected_in(dir.path()), Ok(shipped()));
}

#[test]
fn an_unreadable_environments_file_is_not_read_as_no_lookups() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("environments.json"), "not json").unwrap();
    assert!(protected_in(dir.path()).is_err());
}

/// Which columns hold the passwords cannot be told, so the SQL is refused.
/// In its own process: the root is process-wide, and `db_query` tests in other
/// modules must not meet an unreadable one.
#[test]
fn sql_is_refused_while_the_environments_file_cannot_be_read() {
    const IN_CHILD: &str = "TCM_TEST_UNREADABLE_ENVIRONMENTS_CHILD";
    const NAME: &str = "db_password_guard::sql_is_refused_while_the_environments_file_cannot_be_read";
    if std::env::var_os(IN_CHILD).is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([NAME, "--exact", "--test-threads=1", "--nocapture"])
            .env(IN_CHILD, "1")
            .output()
            .expect("start a copy of the test binary");
        let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "the check failed in its own process:\n{said}");
        // A renamed test would filter to nothing and "pass" having run nothing.
        assert!(said.contains("1 passed"), "the child ran no test:\n{said}");
        return;
    }
    tokio::runtime::Runtime::new().unwrap().block_on(refused_while_unreadable());
}

async fn refused_while_unreadable() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("environments.json"), "not json").unwrap();
    v2_lib::autorun::store::set_root(dir.path().to_path_buf());
    let refused = (409, ENVIRONMENTS_UNREADABLE_FOR_SQL.to_string());
    assert_eq!(post("/db-query", &json!({ "sql": "SELECT 1" })).await, refused);
    let check_step = json!({ "kind": "expect_database", "sql": "SELECT 1", "exists": true });
    assert_eq!(post("/autorun-try", &json!({ "action": check_step })).await, refused);
    assert_eq!(post("/api-template-flow-save", &json!({ "flow": { "stages": [{ "check": "SELECT 1" }] } })).await, refused);
    // A body holding no SQL is not this rule's to refuse.
    let (_, said) = post("/autorun-try", &json!({ "action": { "kind": "check_text", "value": "x" } })).await;
    assert_ne!(said, ENVIRONMENTS_UNREADABLE_FOR_SQL);
}

#[test]
fn a_number_glued_to_a_name_does_not_hide_it() {
    for sql in [
        "SELECT TOP 5USRACC_PASSWORD FROM PeoplesHR.HS_SM_USER_ACCOUNT",
        "SELECT 0x5USRACC_PASSWORD FROM HS_SM_USER_ACCOUNT",
        "SELECT 1e5USRACC_PASSWORD FROM HS_SM_USER_ACCOUNT",
        "SELECT $1USRACC_PASSWORD FROM HS_SM_USER_ACCOUNT",
    ] {
        refused(sql, PASSWORD_COLUMN_REFUSED);
    }
    refused("SELECT TOP 5* FROM HS_SM_USER_ACCOUNT", NAME_THE_COLUMNS);
    refused("SELECT * FROM(SELECT TOP 5USRACC_USER_ID FROM x)a, PeoplesHR.HS_SM_USER_ACCOUNT", NAME_THE_COLUMNS);
    refused("SELECT TOP 1*FROM(SELECT 1 a)b WHERE 1=1UNION SELECT*FROM HS_SM_USER_ACCOUNT", NAME_THE_COLUMNS);
}

/// Invisible characters carry no weight in the server's comparison.
#[test]
fn zero_width_and_control_characters_do_not_split_a_name() {
    for sql in [
        "SELECT [USRACC_\u{200b}PASSWORD] FROM HS_SM_USER_ACCOUNT",
        "SELECT USRACC\u{200d}_PASS\u{feff}WORD FROM HS_SM_USER_ACCOUNT",
        "SELECT [USRACC_\u{1}PASSWORD\u{ad}] FROM HS_SM_USER_ACCOUNT",
    ] {
        refused(sql, PASSWORD_COLUMN_REFUSED);
    }
}

/// The server reads a control character between words as white space, and a
/// zero-width one there may or may not be: both readings are checked.
#[test]
fn invisible_characters_between_words_do_not_join_them() {
    for gap in ["\u{1}", "\u{1f}", "\u{200b}", "\u{feff}"] {
        for sql in [
            "SELECT_USRACC_PASSWORD_FROM_PeoplesHR.HS_SM_USER_ACCOUNT",
            "SELECT_USRACC_PASSWORD_FROM HS_SM_USER_ACCOUNT",
        ] {
            refused(&sql.replace("T_U", &format!("T{gap}U")).replace("D_F", &format!("D{gap}F")).replace("M_P", &format!("M{gap}P")).replace("M_H", &format!("M{gap}H")), PASSWORD_COLUMN_REFUSED);
        }
        refused(&format!("SELECT{gap}*{gap}FROM{gap}HS_SM_USER_ACCOUNT"), NAME_THE_COLUMNS);
        allowed(&format!("SELECT COUNT({gap}*{gap}) FROM HS_SM_USER_ACCOUNT"));
    }
    // A zero-width character both between the words and inside the name.
    refused("SELECT\u{200b}USRACC\u{200b}_PASS\u{200b}WORD\u{200b}FROM HS_SM_USER_ACCOUNT", PASSWORD_COLUMN_REFUSED);
    refused(&format!("SELECT {}x FROM HS_SM_USER_ACCOUNT", "a\u{200b}".repeat(40)), PASSWORD_COLUMN_REFUSED);
}

#[test]
fn the_lexer_holds_at_its_corners() {
    // Doubled closers, a nested comment, DISTINCT * and a multiplication.
    allowed("SELECT [a]]b] FROM HS_SM_USER_ACCOUNT");
    allowed("SELECT 1 /* a /* b */ USRACC_PASSWORD * */ FROM HS_SM_USER_ACCOUNT");
    refused("SELECT DISTINCT * FROM HS_SM_USER_ACCOUNT", NAME_THE_COLUMNS);
    refused("SELECT USRACC_USER_ID, 2 * 3 FROM HS_SM_USER_ACCOUNT", NAME_THE_COLUMNS);
}

/// Only the flow save reads `check` as SQL: a product's own request body may
/// have a `check` or an `sql` of its own.
#[tokio::test]
async fn a_product_body_on_a_template_route_is_not_read_as_sql() {
    use serde_json::json;
    let _root = empty_root();
    let body = json!({ "body": { "check": "SELECT * FROM HS_SM_USER_ACCOUNT", "sql": "USRACC_PASSWORD" } });
    for path in ["/api-template-send", "/api-template-prove", "/api-template-run", "/api-template-flow-progress"] {
        let (_, said) = post(path, &body).await;
        assert!(said != PASSWORD_COLUMN_REFUSED && said != NAME_THE_COLUMNS, "{path}: {said}");
    }
}

/// The bridge reads the lookups under the process-wide root: hold the lock and
/// give it an empty one.
fn empty_root() -> (impl Drop, tempfile::TempDir) {
    let held = crate::serial::autorun();
    let dir = tempfile::tempdir().unwrap();
    v2_lib::autorun::store::set_root(dir.path().to_path_buf());
    (held, dir)
}

async fn post(path: &str, body: &serde_json::Value) -> (u16, String) {
    route(&BridgeContext::default(), None, "POST", path, &body.to_string(), "1.0.0").await
}

/// No database is chosen, so anything that got as far as looking for a
/// connection would answer 409.
#[tokio::test]
async fn db_query_refuses_before_any_connection_is_looked_up() {
    use serde_json::json;
    let _root = empty_root();
    let bad = "SELECT USRACC_PASSWORD FROM HS_SM_USER_ACCOUNT";
    for body in [
        json!({ "sql": bad }),
        json!({ "sql": bad, "dry_run": true }),
        json!({ "statements": [{ "sql": "SELECT 1" }, { "sql": bad }] }),
        json!({ "statements": ["SELECT 1", bad] }),
    ] {
        assert_eq!(post("/db-query", &body).await, (400, PASSWORD_COLUMN_REFUSED.to_string()), "{body}");
    }
    let (status, said) = post("/db-query", &json!({ "sql": "SELECT 1" })).await;
    assert_eq!(status, 409, "{said}");
}

#[tokio::test]
async fn the_other_sql_an_assistant_writes_is_held_to_the_same_rule() {
    use serde_json::json;
    let _root = empty_root();
    let column = "SELECT USRACC_PASSWORD FROM HS_SM_USER_ACCOUNT WHERE USRACC_USER_ID = 'a'";
    let star = "SELECT * FROM HS_SM_USER_ACCOUNT";
    let check_step = json!({ "kind": "expect_database", "sql": column, "exists": true });
    // A try's action, a saved script, a component, a setup's find rule, and a
    // flow's stage check.
    let cases = [
        ("/autorun-try", json!({ "case_id": 1, "action": check_step }), PASSWORD_COLUMN_REFUSED),
        ("/autorun-discover-actions", json!({ "actions": [check_step] }), PASSWORD_COLUMN_REFUSED),
        ("/autorun-script", json!({ "scripts": [{ "steps": [{ "actions": [check_step] }] }] }), PASSWORD_COLUMN_REFUSED),
        ("/autorun-component-save", json!({ "component": json!({ "actions": [check_step] }).to_string() }), PASSWORD_COLUMN_REFUSED),
        ("/autorun-setup-save", json!({ "find": { "database": { "sql": star, "id_column": "a", "name_column": "b" } } }), NAME_THE_COLUMNS),
        ("/api-template-flow-save", json!({ "flow": { "stages": [{ "check": star }] } }), NAME_THE_COLUMNS),
    ];
    for (path, body, why) in cases {
        assert_eq!(post(path, &body).await, (400, why.to_string()), "{path}");
    }
}

#[tokio::test]
async fn a_body_that_is_not_about_the_accounts_is_not_refused_by_this_rule() {
    use serde_json::json;
    let _root = empty_root();
    for (path, body) in [
        ("/autorun-try", json!({ "action": { "kind": "fill", "value": "SELECT USRACC_PASSWORD *" } })),
        ("/api-template-flow-save", json!({ "flow": { "stages": [{ "check": "SELECT 1 FROM dbo.Cycle" }] } })),
    ] {
        let (_, said) = post(path, &body).await;
        assert!(said != PASSWORD_COLUMN_REFUSED && said != NAME_THE_COLUMNS, "{path}: {said}");
    }
}
