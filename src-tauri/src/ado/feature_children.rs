//! A work item with its child links, and a batch of work items by id, for
//! finding the PBI under a Feature. GET only.

use super::endpoints::percent_encode_segment;
use super::work_item_brief::WorkItemBrief;
use super::{AdoClient, AdoError};

const CHILD_LINK: &str = "System.LinkTypes.Hierarchy-Forward";
const FIELDS: &str = "System.Title,System.WorkItemType,System.TeamProject,System.State";

/// One work item as the PBI search needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkItemNode {
    pub brief: WorkItemBrief,
    pub state: String,
    /// The ids of its child links (empty for a batch read).
    pub children: Vec<i32>,
}

fn node_of(body: &serde_json::Value, fallback_id: i32) -> Option<WorkItemNode> {
    let field = |name: &str| body["fields"][name].as_str().unwrap_or_default().to_string();
    let id = match body["id"].as_i64() {
        Some(n) => i32::try_from(n).ok()?,
        None => fallback_id,
    };
    let children = body["relations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["rel"].as_str().is_some_and(|rel| rel.eq_ignore_ascii_case(CHILD_LINK)))
        .filter_map(|r| r["url"].as_str()?.rsplit('/').next()?.parse().ok())
        .collect();
    Some(WorkItemNode {
        brief: WorkItemBrief {
            id,
            title: field("System.Title"),
            work_item_type: field("System.WorkItemType"),
            project: field("System.TeamProject"),
        },
        state: field("System.State"),
        children,
    })
}

impl AdoClient {
    /// One work item with its relations: its type, state and child links. Read only.
    pub async fn work_item_with_children(&self, org: &str, id: i32) -> Result<WorkItemNode, AdoError> {
        if !super::wiki_read::segment_ok(org) {
            return Err(AdoError::NotFound);
        }
        let url = format!(
            "{}/{}/_apis/wit/workitems/{}?$expand=relations&api-version=7.1",
            self.base_url,
            percent_encode_segment(org),
            id
        );
        let body = self.get_json(url).await?;
        node_of(&body, id).ok_or(AdoError::NotFound)
    }

    /// The title, type, state and project of these work items, in id order. One
    /// batch read per 200; an id the server omits is absent. Read only.
    pub async fn work_items_nodes(&self, org: &str, ids: &[i32]) -> Result<Vec<WorkItemNode>, AdoError> {
        if !super::wiki_read::segment_ok(org) {
            return Err(AdoError::NotFound);
        }
        let urls: Vec<String> = ids
            .chunks(Self::WORKITEM_BATCH_SIZE)
            .map(|chunk| {
                let csv = chunk.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
                format!(
                    "{}/{}/_apis/wit/workitems?ids={}&fields={}&errorPolicy=omit&api-version=7.1",
                    self.base_url,
                    percent_encode_segment(org),
                    csv,
                    FIELDS
                )
            })
            .collect();
        let mut out: Vec<WorkItemNode> = Vec::new();
        for page in self.get_json_all(urls).await? {
            out.extend(page["value"].as_array().into_iter().flatten().filter_map(|w| node_of(w, 0)));
        }
        out.sort_by_key(|n| n.brief.id);
        Ok(out)
    }
}
