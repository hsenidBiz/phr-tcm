//! A work item's title, type and project, for the skill setup and publish steps.

use super::endpoints::percent_encode_segment;
use super::{AdoClient, AdoError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkItemBrief {
    pub id: i32,
    pub title: String,
    pub work_item_type: String,
    pub project: String,
}

impl AdoClient {
    /// One work item's title, type and project, read at the organization level
    /// so the caller needs no project. Read only.
    pub async fn work_item_brief(&self, org: &str, id: i32) -> Result<WorkItemBrief, AdoError> {
        // The organization is one URL segment: nothing that could move the route.
        if !super::wiki_read::segment_ok(org) {
            return Err(AdoError::NotFound);
        }
        let url = format!(
            "{}/{}/_apis/wit/workitems/{}?fields=System.Title,System.WorkItemType,System.TeamProject&api-version=7.1",
            self.base_url,
            percent_encode_segment(org),
            id
        );
        let body = self.get_json(url).await?;
        let field = |name: &str| body["fields"][name].as_str().unwrap_or_default().to_string();
        Ok(WorkItemBrief {
            id: match body["id"].as_i64() {
                Some(n) => i32::try_from(n).map_err(|_| AdoError::NotFound)?,
                None => id,
            },
            title: field("System.Title"),
            work_item_type: field("System.WorkItemType"),
            project: field("System.TeamProject"),
        })
    }
}
