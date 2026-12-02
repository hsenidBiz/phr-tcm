//! The PMS seeder HTTP client against a mock server.

use v2_lib::seeder::client::{HttpSeeder, SeederApi};
use v2_lib::seeder::errors::SeederError;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn client(server: &MockServer) -> HttpSeeder {
    HttpSeeder::new(server.uri(), "a=b".into(), "k".into())
}

fn problem(status: u16, title: &str, detail: Option<&str>) -> ResponseTemplate {
    let mut body = serde_json::json!({ "title": title, "status": status });
    if let Some(d) = detail {
        body["detail"] = serde_json::json!(d);
    }
    ResponseTemplate::new(status).set_body_raw(body.to_string(), "application/problem+json")
}

#[tokio::test]
async fn health_parses_and_sends_key_and_cookie() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .and(header("X-Seeder-Key", "k"))
        .and(header("Cookie", "a=b"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"status":"ok","version":"1","namePrefix":"QA-AUTO "}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let h = client(&server).health().await.unwrap();
    assert_eq!(h.name_prefix, "QA-AUTO ");
    assert_eq!(h.status, "ok");
}

#[tokio::test]
async fn redirect_is_the_session_sentence() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(302).insert_header("Location", "/hr/security/login"))
        .mount(&server)
        .await;
    assert!(matches!(client(&server).health().await, Err(SeederError::Session)));
}

#[tokio::test]
async fn key_401_versus_session_401() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(problem(401, "Missing or wrong X-Seeder-Key.", None))
        .mount(&server)
        .await;
    assert!(matches!(client(&server).health().await, Err(SeederError::Key)));

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(401).set_body_string("Unauthorized"))
        .mount(&server)
        .await;
    assert!(matches!(client(&server).health().await, Err(SeederError::Session)));
}

#[tokio::test]
async fn health_404_is_not_switched_on() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    assert!(matches!(client(&server).health().await, Err(SeederError::NotSwitchedOn)));
}

#[tokio::test]
async fn html_200_is_not_switched_on() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200).set_body_raw("<html>", "text/html"))
        .mount(&server)
        .await;
    assert!(matches!(client(&server).health().await, Err(SeederError::NotSwitchedOn)));
}

#[tokio::test]
async fn list_sends_encoded_prefix() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/cycles"))
        .and(query_param("namePrefix", "QA-AUTO TCM "))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"namePrefix":"QA-AUTO TCM ","cycles":[{"id":41,"name":"QA-AUTO TCM Cycle abc123","status":"inactive"}]}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let c = client(&server).list_cycles("QA-AUTO TCM ").await.unwrap();
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].id, 41);
    assert_eq!(c[0].status, "inactive");
}

#[tokio::test]
async fn delete_posts_with_dry_run_and_parses_report() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/cycles/41/delete"))
        .and(query_param("dryRun", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"cycleId":41,"name":"n","status":"inactive","dryRun":true,"totalRows":312,"deleted":[{"table":"perf_key_result","rows":12}],"detached":[{"table":"perf_performance_cycle","column":"source_cycle_id","rows":1}]}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let r = client(&server).delete_cycle(41, true).await.unwrap();
    assert_eq!(r.total_rows, 312);
    assert!(r.dry_run);
    assert_eq!(r.deleted[0].table, "perf_key_result");
    assert_eq!(r.detached[0].column, "source_cycle_id");
}

#[tokio::test]
async fn delete_404_is_not_found_and_409_carries_detail() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/cycles/1/delete"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/cycles/2/delete"))
        .respond_with(problem(409, "Conflict", Some("Cycle is active.\nsecond line")))
        .mount(&server)
        .await;
    let c = client(&server);
    assert!(matches!(c.delete_cycle(1, false).await, Err(SeederError::NotFound)));
    match c.delete_cycle(2, false).await {
        Err(e @ SeederError::Refused(_)) => assert_eq!(e.sentence(), "Cycle is active."),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn unreachable_host_is_a_network_sentence_without_a_url() {
    let c = HttpSeeder::new("http://127.0.0.1:1".into(), "a=b".into(), "k".into());
    let e = c.health().await.unwrap_err();
    assert!(matches!(e, SeederError::Network(_)));
    assert!(!e.sentence().contains("http") && !e.sentence().contains("127.0.0.1") && !e.sentence().contains("Azure"));
}

#[test]
fn debug_hides_cookie_and_key() {
    assert!(!format!(
        "{:?}",
        HttpSeeder::new("x".into(), "SECRETCOOKIE".into(), "SECRETKEY".into())
    )
    .contains("SECRET"));
}

#[test]
fn sentences_name_no_url() {
    for e in [
        SeederError::Session,
        SeederError::Key,
        SeederError::NotSwitchedOn,
        SeederError::NotFound,
    ] {
        assert!(!e.sentence().contains("http"));
    }
}

#[test]
fn refused_sentence_is_first_line_capped() {
    let long = format!("{}\nmore", "x".repeat(400));
    assert_eq!(SeederError::Refused(long).sentence().chars().count(), 300);
}

#[tokio::test]
async fn every_redirect_is_the_session_sentence() {
    for code in [303u16, 307, 301] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/health"))
            .respond_with(ResponseTemplate::new(code).insert_header("Location", "/login"))
            .mount(&server)
            .await;
        assert!(matches!(client(&server).health().await, Err(SeederError::Session)), "{code}");
    }
}

#[tokio::test]
async fn unparseable_json_200_is_not_switched_on() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200).set_body_raw("{\"x\":1}", "application/json"))
        .mount(&server)
        .await;
    assert!(matches!(client(&server).health().await, Err(SeederError::NotSwitchedOn)));
}

#[tokio::test]
async fn refused_falls_back_to_the_title() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/cycles/3/delete"))
        .respond_with(problem(403, "Forbidden by policy.", None))
        .mount(&server)
        .await;
    match client(&server).delete_cycle(3, false).await {
        Err(e @ SeederError::Refused(_)) => assert_eq!(e.sentence(), "Forbidden by policy."),
        other => panic!("{other:?}"),
    }
}

#[test]
fn network_sentences_are_pms_worded_and_name_no_url() {
    use v2_lib::seeder::errors::{NET_OTHER, NET_TIMEOUT, NET_UNREACHABLE};
    for s in [NET_TIMEOUT, NET_UNREACHABLE, NET_OTHER] {
        assert!(s.contains("PMS") && !s.contains("Azure") && !s.contains("http"));
    }
}
