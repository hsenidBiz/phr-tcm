//! Who has work items in an area: read from the items themselves, not from the
//! project's teams, which miss people who have left.

use std::collections::HashMap;

use super::BoardAssignee;
use crate::ado::{AdoClient, AdoError};

impl AdoClient {
    /// Everyone assigned to an item of the area scope, sorted by name without
    /// regard to case. Unassigned items give one entry with both names empty.
    /// `project` None means every project. A batch that cannot be read fails
    /// the whole read: a shortened list would look complete. Read only.
    pub async fn board_assignees(
        &self,
        org: &str,
        project: Option<&str>,
        area: &str,
        current_sprint: bool,
    ) -> Result<Vec<BoardAssignee>, AdoError> {
        let ids = self
            .board_scope_ids(org, project, Some(area), None, current_sprint, &[])
            .await?;
        let route = match project {
            Some(project) => format!("{org}/{project}"),
            None => org.to_string(),
        };
        let urls: Vec<String> = ids
            .chunks(Self::WORKITEM_BATCH_SIZE)
            .map(|chunk| {
                let ids_csv = chunk.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
                format!(
                    "{}/{}/_apis/wit/workitems?ids={}&fields=System.AssignedTo&api-version=7.1",
                    self.base_url, route, ids_csv
                )
            })
            .collect();
        let mut by_unique: HashMap<String, String> = HashMap::new();
        for data in self.get_json_all(urls).await? {
            for w in data["value"].as_array().into_iter().flatten() {
                let who = &w["fields"]["System.AssignedTo"];
                let display = who["displayName"].as_str().unwrap_or_default();
                let unique = who["uniqueName"].as_str().filter(|u| !u.is_empty()).unwrap_or(display);
                by_unique.insert(unique.to_string(), display.to_string());
            }
        }
        let mut people: Vec<BoardAssignee> = by_unique
            .into_iter()
            .map(|(unique_name, display_name)| BoardAssignee { display_name, unique_name })
            .collect();
        people.sort_by(|a, b| {
            a.display_name
                .to_lowercase()
                .cmp(&b.display_name.to_lowercase())
                .then_with(|| a.unique_name.cmp(&b.unique_name))
        });
        Ok(people)
    }
}
