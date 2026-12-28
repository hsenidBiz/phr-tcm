//! Which work items a board scope means: the WHERE clauses, the sprint, and
//! the context the query runs in. One helper for the per-project board, the
//! board across projects and the read of an area's people.

use super::{wiql_str, EXCLUDED_TYPES, QUERY_TOP};
use crate::ado::{AdoClient, AdoError};

/// The assignee restriction of an area board: one parenthesised OR group,
/// `""` meaning unassigned. None for an empty list.
fn assignee_clause(assignees: &[String]) -> Option<String> {
    if assignees.is_empty() {
        return None;
    }
    let group = assignees
        .iter()
        .map(|a| format!("[System.AssignedTo] = {}", wiql_str(a)))
        .collect::<Vec<_>>()
        .join(" OR ");
    Some(format!("({group})"))
}

impl AdoClient {
    /// The ids a scope matches, most recently changed first. `project` None is
    /// every project: the query is asked of the organization, so its WHERE
    /// clause names no project. The scope is "me" (AssignedTo = @Me), an area
    /// (everything UNDER that path, whoever it is assigned to) or a PBI (its
    /// children and itself; a PBI wins when both arrive). `assignees` narrows
    /// an area only. Test artifacts are excluded in every scope. Read only.
    pub(super) async fn board_scope_ids(
        &self,
        org: &str,
        project: Option<&str>,
        area: Option<&str>,
        pbi_id: Option<i32>,
        current_sprint: bool,
        assignees: &[String],
    ) -> Result<Vec<i32>, AdoError> {
        let excluded = EXCLUDED_TYPES
            .iter()
            .map(|t| format!("'{t}'"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut where_clauses = Vec::new();
        if project.is_some() {
            where_clauses.push("[System.TeamProject] = @project".to_string());
        }
        where_clauses.push(format!("[System.WorkItemType] NOT IN ({excluded})"));
        match (pbi_id, area) {
            (Some(id), _) => {
                // Parent links only catch properly-parented items - the UI
                // shows the resulting count so a sparse board is visibly
                // "few children", not silently broken.
                where_clauses.push(format!("([System.Parent] = {id} OR [System.Id] = {id})"));
            }
            (None, Some(area)) => {
                // UNDER includes the area's whole subtree; the path comes
                // from the project's own classification list, quoted via
                // wiql_str like every interpolated string.
                where_clauses.push(format!("[System.AreaPath] UNDER {}", wiql_str(area)));
                where_clauses.extend(assignee_clause(assignees));
            }
            (None, None) => where_clauses.push("[System.AssignedTo] = @Me".to_string()),
        }

        // The (project, team) the query must run in for @CurrentIteration;
        // None when the sprint is an explicit path (or there is no sprint).
        let mut macro_ctx: Option<(String, String)> = None;
        if current_sprint {
            // Area boards resolve the sprint from THAT team's iterations
            // (teams here have their own sprints; the default team's
            // @CurrentIteration matches none of them). The team is the
            // area's last segment - this org's convention. Anything that
            // can't resolve falls back to the default-team clause.
            let sprint_of: Option<(&str, Option<&str>)> = match project {
                Some(project) => {
                    let team = if pbi_id.is_none() {
                        area.and_then(|a| a.rsplit('\\').next()).filter(|s| !s.is_empty())
                    } else {
                        None
                    };
                    Some((project, team))
                }
                // Across projects a sprint applies to an area board only,
                // and the area's first segment is the project it lives in.
                None => match (pbi_id, area) {
                    (None, Some(area)) => {
                        let root = area.split('\\').next().unwrap_or_default();
                        let team = area.rsplit('\\').next().unwrap_or_default();
                        (!root.is_empty() && !team.is_empty()).then_some((root, Some(team)))
                    }
                    _ => None,
                },
            };
            if let Some((sprint_project, team)) = sprint_of {
                let path = match team {
                    Some(team) => self.team_sprint_path(org, sprint_project, team).await?,
                    None => None,
                };
                match path {
                    Some(path) => where_clauses
                        .push(format!("[System.IterationPath] UNDER {}", wiql_str(&path))),
                    None => {
                        where_clauses.push("[System.IterationPath] = @CurrentIteration".to_string());
                        macro_ctx = Some((
                            sprint_project.to_string(),
                            self.default_team(org, sprint_project).await?,
                        ));
                    }
                }
            }
        }

        let wiql = format!(
            "SELECT [System.Id] FROM workitems WHERE {} ORDER BY [System.ChangedDate] DESC",
            where_clauses.join(" AND ")
        );
        match (&macro_ctx, project) {
            (Some((sprint_project, team)), _) => {
                self.query_work_items_ctx(org, sprint_project, Some(team), &wiql, QUERY_TOP)
                    .await
            }
            (None, Some(project)) => self.query_work_items(org, project, &wiql, QUERY_TOP).await,
            (None, None) => self.query_work_items_org(org, &wiql, QUERY_TOP).await,
        }
    }
}
