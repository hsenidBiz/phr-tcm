//! Every task of a person on an Area board: how many ids are asked for, how
//! many cards are read, the assignee clause, and the list of people.

use v2_lib::ado::AdoClient;
use v2_lib::work_board::{BoardAssignee, BoardData};
use wiremock::matchers::{method, path_regex, query_param};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// Answers a batch read with one task per id asked for, in reverse order so
/// that the order of the result is the WIQL's and not the read's.
/// `who` names each id's assignee as (display name, unique name).
struct Items {
    who: fn(i32) -> Option<(&'static str, &'static str)>,
}

impl Respond for Items {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let ids = request
            .url
            .query_pairs()
            .find(|(k, _)| k == "ids")
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default();
        let value: Vec<_> = ids
            .split(',')
            .rev()
            .filter_map(|id| id.parse::<i32>().ok())
            .map(|id| {
                let mut fields = serde_json::json!({
                    "System.Title": format!("Item {id}"),
                    "System.WorkItemType": "Task",
                    "System.State": "Active",
                    "System.TeamProject": "proj",
                });
                if let Some((display, unique)) = (self.who)(id) {
                    fields["System.AssignedTo"] =
                        serde_json::json!({ "displayName": display, "uniqueName": unique });
                }
                serde_json::json!({ "id": id, "fields": fields })
            })
            .collect();
        ResponseTemplate::new(200).set_body_json(serde_json::json!({ "value": value }))
    }
}

fn nobody(_: i32) -> Option<(&'static str, &'static str)> {
    None
}

/// A server whose every WIQL answers `ids`, and whose items are `who`'s.
async fn server_with(ids: std::ops::RangeInclusive<i32>, items: Items) -> MockServer {
    let server = MockServer::start().await;
    let found: Vec<_> = ids.map(|i| serde_json::json!({ "id": i })).collect();
    Mock::given(method("POST"))
        .and(path_regex(r"/_apis/wit/wiql$"))
        .and(query_param("$top", "19999"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "workItems": found })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"/_apis/wit/workitems$"))
        .respond_with(items)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"/workitemtypes/Task/states$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "value": [] })))
        .mount(&server)
        .await;
    server
}

fn client(server: &MockServer) -> AdoClient {
    AdoClient::with_base_urls("tok".into(), server.uri(), server.uri())
}

async fn queries(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.method.as_str() == "POST")
        .map(|r| {
            let body: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            body["query"].as_str().unwrap().to_string()
        })
        .collect()
}

const AREA: Option<&str> = Some("HRM\\Gamma Guardians");

/// The per-project board and the every-project one, for the same scope.
async fn both(
    client: &AdoClient,
    area: Option<&str>,
    pbi: Option<i32>,
    assignees: &[&str],
) -> [BoardData; 2] {
    let names: Vec<String> = assignees.iter().map(|s| s.to_string()).collect();
    [
        client.fetch_board("org", "proj", area, pbi, false, names.clone()).await.unwrap(),
        client.fetch_board_all("org", area, pbi, false, names).await.unwrap(),
    ]
}

fn ids(board: &BoardData) -> Vec<i32> {
    board.items.iter().map(|i| i.id).collect()
}

#[tokio::test]
async fn an_area_with_nobody_chosen_reads_the_first_500_and_counts_them_all() {
    let server = server_with(1..=1200, Items { who: nobody }).await;
    for board in both(&client(&server), AREA, None, &[]).await {
        assert_eq!(ids(&board), (1..=500).collect::<Vec<_>>(), "WIQL order, first 500");
        assert_eq!(board.total, 1200);
        assert!(!board.total_capped);
    }
    assert!(queries(&server).await.iter().all(|q| !q.contains("[System.AssignedTo]")));
}

#[tokio::test]
async fn an_area_with_an_assignee_chosen_reads_all_of_theirs() {
    let server = server_with(1..=1200, Items { who: nobody }).await;
    for board in both(&client(&server), AREA, None, &["ada@x.com"]).await {
        assert_eq!(ids(&board), (1..=1200).collect::<Vec<_>>());
        assert_eq!(board.total, 1200);
    }
}

#[tokio::test]
async fn the_assignee_clause_is_one_or_group_with_names_quoted() {
    let server = server_with(1..=1, Items { who: nobody }).await;
    let c = client(&server);
    both(&c, AREA, None, &["ada@x.com"]).await;
    both(&c, AREA, None, &["ada@x.com", "o'neil@x.com", ""]).await;
    let asked = queries(&server).await;
    assert_eq!(asked.len(), 4);
    for q in &asked[..2] {
        assert!(q.contains(" AND ([System.AssignedTo] = 'ada@x.com') ORDER BY"), "{q}");
    }
    for q in &asked[2..] {
        assert!(
            q.contains(
                " AND ([System.AssignedTo] = 'ada@x.com' OR [System.AssignedTo] = 'o''neil@x.com' \
                 OR [System.AssignedTo] = '') ORDER BY"
            ),
            "{q}"
        );
    }
}

#[tokio::test]
async fn assignees_do_not_narrow_my_work_or_a_pbi_and_both_read_everything() {
    let server = server_with(1..=600, Items { who: nobody }).await;
    let c = client(&server);
    for board in both(&c, None, None, &["ada@x.com"]).await {
        assert_eq!(board.items.len(), 600, "My work reads all");
        assert_eq!(board.total, 600);
    }
    for board in both(&c, AREA, Some(9), &["ada@x.com"]).await {
        assert_eq!(board.items.len(), 600, "a PBI reads all");
    }
    assert!(queries(&server).await.iter().all(|q| !q.contains("'ada@x.com'")));
}

#[tokio::test]
async fn a_query_that_fills_the_limit_is_reported_as_capped() {
    let server = server_with(1..=19_999, Items { who: nobody }).await;
    for board in both(&client(&server), AREA, None, &[]).await {
        assert_eq!(board.total, 19_999);
        assert!(board.total_capped);
        assert_eq!(board.items.len(), 500);
    }
}

fn crowd(id: i32) -> Option<(&'static str, &'static str)> {
    match id {
        1 => Some(("zoe", "zoe@x.com")),
        2 | 3 => Some(("Ada", "ada@x.com")),
        4 => None,
        5 => Some(("Bob", "")),
        // Only on the last batch of 200.
        450 => Some(("Lee Gone", "lee@x.com")),
        _ => Some(("Ada", "ada@x.com")),
    }
}

fn person(display: &str, unique: &str) -> BoardAssignee {
    BoardAssignee { display_name: display.into(), unique_name: unique.into() }
}

#[tokio::test]
async fn the_people_of_an_area_are_read_from_every_item() {
    let server = server_with(1..=450, Items { who: crowd }).await;
    let c = client(&server);
    let expected = vec![
        person("", ""),
        person("Ada", "ada@x.com"),
        person("Bob", "Bob"),
        person("Lee Gone", "lee@x.com"),
        person("zoe", "zoe@x.com"),
    ];
    let one = c.board_assignees("org", Some("proj"), "HRM\\Gamma Guardians", false).await.unwrap();
    assert_eq!(one, expected);
    let all = c.board_assignees("org", None, "HRM\\Gamma Guardians", false).await.unwrap();
    assert_eq!(all, expected);

    let requests = server.received_requests().await.unwrap();
    let reads: Vec<_> = requests
        .iter()
        .filter(|r| r.url.path().ends_with("/_apis/wit/workitems"))
        .collect();
    assert_eq!(reads.len(), 6, "three batches each");
    for r in &reads {
        assert!(r.url.query().unwrap().contains("fields=System.AssignedTo&"), "{}", r.url);
    }
    assert_eq!(reads.iter().filter(|r| r.url.path() == "/org/proj/_apis/wit/workitems").count(), 3);
    assert_eq!(reads.iter().filter(|r| r.url.path() == "/org/_apis/wit/workitems").count(), 3);
}

#[tokio::test]
async fn a_failed_batch_fails_the_people_list_instead_of_shortening_it() {
    let server = MockServer::start().await;
    let found: Vec<_> = (1..=450).map(|i| serde_json::json!({ "id": i })).collect();
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "workItems": found })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(wiremock::matchers::query_param_contains("ids", "450"))
        .respond_with(ResponseTemplate::new(403))
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"/_apis/wit/workitems$"))
        .respond_with(Items { who: crowd })
        .mount(&server)
        .await;
    let c = client(&server);
    assert!(c.board_assignees("org", Some("proj"), "HRM\\G", false).await.is_err());
    assert!(c.board_assignees("org", None, "HRM\\G", false).await.is_err());
}
