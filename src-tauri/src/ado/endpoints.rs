//! Work-item-tracking endpoints (orgs, projects, PBIs, test cases, bugs,
//! tags, classification). Every method rides the `transport` helpers; the
//! writes are POST/PATCH create-or-update only - no DELETE in THIS file,
//! nor in any other except `recycle.rs`, which is the single audited
//! exception and is held to a tighter rule than this one. See its header.

use super::{
    tc_ids_i32, AdoClient, AdoError, BlankPolicy, BugTypeInfo, CaseText, FieldRef, Org, PbiHit, Project,
    TestCaseFull, TestCaseSummary, WikiHit, WikiPage,
};

impl AdoClient {
    /// Two-hop org discovery, ported from v1 get_organizations():
    /// profile id first, then the accounts list. Sorted case-insensitively.
    pub async fn list_orgs(&self) -> Result<Vec<Org>, AdoError> {
        let me = self
            .get_json(format!(
                "{}/_apis/profile/profiles/me?api-version=6.0",
                self.vssps_base_url
            ))
            .await?;
        let member_id = me["id"].as_str().unwrap_or_default().to_string();
        let accounts = self
            .get_json(format!(
                "{}/_apis/accounts?memberId={}&api-version=6.0",
                self.vssps_base_url, member_id
            ))
            .await?;
        let mut orgs: Vec<Org> = accounts["value"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|a| {
                Some(Org {
                    name: a["accountName"].as_str()?.to_string(),
                    url: a["accountUri"].as_str().unwrap_or_default().to_string(),
                })
            })
            .collect();
        orgs.sort_by_key(|o| o.name.to_lowercase());
        Ok(orgs)
    }

    /// PBI search ported from v1 search_work_items(): title CONTAINS (quotes
    /// escaped), OR exact id when numeric, PBIs only, most recently changed
    /// first. WIQL order is preserved in the result. Every hit carries the
    /// `project` argument (filled here, not asked of Azure DevOps, so the
    /// request is exactly the per-project one).
    pub async fn search_pbis(
        &self,
        organization: &str,
        project: &str,
        text: &str,
        top: u32,
    ) -> Result<Vec<PbiHit>, AdoError> {
        let clause = pbi_search_clause(text);
        let wiql = format!(
            "SELECT [System.Id] FROM workitems \
             WHERE [System.TeamProject] = @project AND {clause} \
             AND [System.WorkItemType] = 'Product Backlog Item' \
             ORDER BY [System.ChangedDate] DESC"
        );
        let url = format!(
            "{}/{}/{}/_apis/wit/wiql?$top={}&api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project),
            top
        );
        self.pbi_hits_for_wiql(
            organization,
            url,
            &wiql,
            "System.Title,System.WorkItemType",
            Some(project),
        )
        .await
    }

    /// The same PBI search across every project of the organization: no
    /// `[System.TeamProject]` clause and an organization-scoped WIQL URL.
    /// Each hit's `project` is the work item's own `System.TeamProject`.
    pub async fn search_pbis_all(
        &self,
        organization: &str,
        text: &str,
        top: u32,
    ) -> Result<Vec<PbiHit>, AdoError> {
        let clause = pbi_search_clause(text);
        let wiql = format!(
            "SELECT [System.Id] FROM workitems \
             WHERE {clause} \
             AND [System.WorkItemType] = 'Product Backlog Item' \
             ORDER BY [System.ChangedDate] DESC"
        );
        let url = format!(
            "{}/{}/_apis/wit/wiql?$top={}&api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            top
        );
        self.pbi_hits_for_wiql(
            organization,
            url,
            &wiql,
            "System.Title,System.WorkItemType,System.TeamProject",
            None,
        )
        .await
    }

    /// Runs a PBI WIQL query and fetches the titles of its hits in one batch.
    /// `fixed_project` is the project every hit belongs to when the query was
    /// scoped to one; `None` reads each hit's `System.TeamProject`.
    async fn pbi_hits_for_wiql(
        &self,
        organization: &str,
        wiql_url: String,
        wiql: &str,
        fields: &str,
        fixed_project: Option<&str>,
    ) -> Result<Vec<PbiHit>, AdoError> {
        let body = self
            .post_json_query(wiql_url, &serde_json::json!({ "query": wiql }))
            .await?;
        let ids: Vec<i64> = body["workItems"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(|w| w["id"].as_i64())
            .collect();
        if ids.is_empty() {
            return Ok(vec![]);
        }

        let ids_csv = ids
            .iter()
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let url = format!(
            "{}/{}/_apis/wit/workitems?ids={}&fields={}&api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            ids_csv,
            fields
        );
        let fetched = self.get_json(url).await?;
        let by_id: std::collections::HashMap<i64, &serde_json::Value> = fetched["value"]
            .as_array()
            .map(|v| {
                v.iter()
                    .filter_map(|w| Some((w["id"].as_i64()?, &w["fields"])))
                    .collect()
            })
            .unwrap_or_default();
        Ok(ids
            .iter()
            .filter_map(|i| {
                let fields = by_id.get(i)?;
                Some(PbiHit {
                    id: *i as i32,
                    title: fields["System.Title"].as_str().unwrap_or_default().to_string(),
                    work_item_type: fields["System.WorkItemType"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    project: match fixed_project {
                        Some(p) => p.to_string(),
                        None => fields["System.TeamProject"]
                            .as_str()
                            .unwrap_or_default()
                            .to_string(),
                    },
                })
            })
            .collect())
    }

    /// Documentation search over the project's Azure DevOps Wiki. Uses the
    /// search-index host (almsearch.dev.azure.com in prod), derived from
    /// `base_url` by substring-swap so wiremock's mock-server override
    /// (which has no "dev.azure.com" substring) still lands on the same
    /// stub server untouched. This POST is a read-only query - same
    /// precedent as the WIQL search in `search_pbis` above - it does NOT
    /// violate the no-writes invariant.
    pub async fn search_wiki(
        &self,
        organization: &str,
        project: &str,
        query: &str,
        top: u32,
    ) -> Result<Vec<WikiHit>, AdoError> {
        let search_base = self.base_url.replacen("dev.azure.com", "almsearch.dev.azure.com", 1);
        let url = format!(
            "{search_base}/{organization}/{project}/_apis/search/wikisearchresults?api-version=7.1"
        );
        self.wiki_hits_for(url, query, top, Some(project)).await
    }

    /// The same wiki search across every project of the organization: the
    /// organization-level search route, no project in the path. Each hit's
    /// `project` is the one the search result names (`project.name`).
    pub async fn search_wiki_all(
        &self,
        organization: &str,
        query: &str,
        top: u32,
    ) -> Result<Vec<WikiHit>, AdoError> {
        let search_base = self.base_url.replacen("dev.azure.com", "almsearch.dev.azure.com", 1);
        let url = format!(
            "{search_base}/{}/_apis/search/wikisearchresults?api-version=7.1",
            percent_encode_segment(organization)
        );
        self.wiki_hits_for(url, query, top, None).await
    }

    /// Runs a wiki search and maps its hits. `fixed_project` is the project
    /// every hit belongs to when the search was scoped to one; `None` reads
    /// each hit's own `project.name`.
    async fn wiki_hits_for(
        &self,
        url: String,
        query: &str,
        top: u32,
        fixed_project: Option<&str>,
    ) -> Result<Vec<WikiHit>, AdoError> {
        let body = self
            .post_json_query(url, &serde_json::json!({ "searchText": query, "$top": top }))
            .await?;
        Ok(body["results"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|hit| {
                let highlights = hit["hits"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .flat_map(|h| h["highlights"].as_array().cloned().unwrap_or_default())
                    .filter_map(|f| f.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
                    .join(" ... ");
                WikiHit {
                    file_name: hit["fileName"].as_str().unwrap_or_default().to_string(),
                    path: hit["path"].as_str().unwrap_or_default().to_string(),
                    wiki_name: hit["wiki"]["name"].as_str().unwrap_or_default().to_string(),
                    wiki_id: hit["wiki"]["id"].as_str().unwrap_or_default().to_string(),
                    project: match fixed_project {
                        Some(p) => p.to_string(),
                        None => hit["project"]["name"].as_str().unwrap_or_default().to_string(),
                    },
                    highlights,
                }
            })
            .collect())
    }

    /// Full content of one wiki page (read-only GET).
    ///
    /// `path` takes the three forms a caller actually has, because the two
    /// they are most likely to paste both used to fail:
    ///
    ///  - the URL from the browser's address bar. It names the wiki and the
    ///    page id, and the id route is exact - there is no path namespace
    ///    left to spell wrong - so `wiki_id` is redundant and may be blank.
    ///  - a `search_wiki` hit's path, in ADO's FILE namespace. Tried
    ///    verbatim first, then re-read as a file name if that page does not
    ///    exist. See `unfile_wiki_path` for why that is safe now.
    ///  - a real page path, which behaves exactly as it always did.
    pub async fn get_wiki_page(
        &self,
        organization: &str,
        project: &str,
        wiki_id: &str,
        path: &str,
    ) -> Result<WikiPage, AdoError> {
        match parse_wiki_url(path) {
            Some(WikiUrlTarget::Id { wiki, id }) => {
                let url = format!(
                    "{}/{}/{}/_apis/wiki/wikis/{}/pages/{}?includeContent=true&api-version=7.1",
                    self.base_url,
                    percent_encode_segment(organization),
                    percent_encode_segment(project),
                    percent_encode_segment(&wiki),
                    percent_encode_segment(&id),
                );
                let body = self.get_json(url).await?;
                Ok(WikiPage {
                    path: body["path"].as_str().unwrap_or(path).to_string(),
                    content: body["content"].as_str().unwrap_or_default().to_string(),
                })
            }
            Some(WikiUrlTarget::Path { wiki, path: page }) => {
                self.wiki_page_at(organization, project, &wiki, &page).await
            }
            // Verbatim FIRST. Only a page that does not exist is worth
            // asking about a second way - a path that resolves is the page
            // the caller asked for, and must never be reinterpreted.
            None => match self.wiki_page_at(organization, project, wiki_id, path).await {
                Err(AdoError::NotFound) => match unfile_wiki_path(path) {
                    Some(retry) => self.wiki_page_at(organization, project, wiki_id, &retry).await,
                    None => Err(AdoError::NotFound),
                },
                other => other,
            },
        }
    }

    /// One page fetch by path. Split out so the retry above is the same
    /// request with a different spelling, not a second code path.
    async fn wiki_page_at(
        &self,
        organization: &str,
        project: &str,
        wiki: &str,
        path: &str,
    ) -> Result<WikiPage, AdoError> {
        // A dot segment is normalised away by the URL parser in any
        // encoding (%2e%2e included), so encoding alone cannot contain it.
        if wiki.is_empty() || wiki == "." || wiki == ".." {
            return Err(AdoError::NotFound);
        }
        let url = format!(
            "{}/{}/{}/_apis/wiki/wikis/{}/pages?path={}&includeContent=true&api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project),
            percent_encode_segment(wiki),
            percent_encode_path(&wiki_page_path(path))
        );
        let body = self.get_json(url).await?;
        Ok(WikiPage {
            path: body["path"].as_str().unwrap_or(path).to_string(),
            content: body["content"].as_str().unwrap_or_default().to_string(),
        })
    }

    /// Distinct values of `field_ref` actually used on the project's Test
    /// Cases - the fallback when the field definition has no picklist (many
    /// orgs keep Modules as plain values, not allowedValues). Scans the 200
    /// most recently changed cases with the field set; values are deduped
    /// case-insensitively (first casing wins) and sorted. Read only.
    pub async fn field_values_in_use(
        &self,
        organization: &str,
        project: &str,
        field_ref: &str,
    ) -> Result<Vec<String>, AdoError> {
        // Field refs come from the project's own field list, but they are
        // interpolated into WIQL - allow only reference-name characters.
        if field_ref.is_empty()
            || !field_ref.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
        {
            return Ok(vec![]);
        }
        let wiql = format!(
            "SELECT [System.Id] FROM workitems \
             WHERE [System.TeamProject] = @project \
             AND [System.WorkItemType] = 'Test Case' \
             AND [{field_ref}] <> '' \
             ORDER BY [System.ChangedDate] DESC"
        );
        let url = format!(
            "{}/{}/{}/_apis/wit/wiql?$top=200&api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project)
        );
        let body = self
            .post_json_query(url, &serde_json::json!({ "query": wiql }))
            .await?;
        let ids: Vec<i64> = body["workItems"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(|w| w["id"].as_i64())
            .collect();
        if ids.is_empty() {
            return Ok(vec![]);
        }

        let mut values: Vec<String> = vec![];
        let mut seen = std::collections::HashSet::new();
        let urls: Vec<String> = ids.chunks(Self::WORKITEM_BATCH_SIZE)
            .map(|chunk| {
                let ids_csv = chunk
                    .iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "{}/{}/_apis/wit/workitems?ids={}&fields={}&api-version=7.1",
                    self.base_url,
                    organization,
                    ids_csv,
                    urlencoding::encode(field_ref)
                )
            })
            .collect();
        for fetched in self.get_json_all(urls).await? {
            for wi in fetched["value"].as_array().cloned().unwrap_or_default() {
                if let Some(v) = wi["fields"][field_ref].as_str() {
                    let t = v.trim();
                    if !t.is_empty() && seen.insert(t.to_lowercase()) {
                        values.push(t.to_string());
                    }
                }
            }
        }
        values.sort_by_key(|v| v.to_lowercase());
        Ok(values)
    }

    /// The ids of the Test Cases a PBI is Tested By, in link order: one
    /// work item GET with its relations, no case fetched. Read only.
    pub(crate) async fn get_pbi_tested_by_ids(
        &self,
        organization: &str,
        pbi_id: i32,
    ) -> Result<Vec<i32>, AdoError> {
        let url = format!(
            "{}/{}/_apis/wit/workitems/{}?$expand=relations&api-version=7.1",
            self.base_url, percent_encode_segment(organization), pbi_id
        );
        let data = self.get_json(url).await?;
        Ok(data["relations"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter(|r| r["rel"].as_str().map(is_tested_by_forward).unwrap_or(false))
            .filter_map(|r| r["url"].as_str()?.rsplit('/').next()?.parse().ok())
            .collect())
    }

    /// All Test Cases linked to a PBI via TestedBy relations, ported from v1
    /// get_test_cases_for_pbi(). Fetches in batches so there is no overall cap.
    pub async fn get_pbi_test_cases(
        &self,
        organization: &str,
        pbi_id: i32,
    ) -> Result<Vec<TestCaseSummary>, AdoError> {
        let url = format!(
            "{}/{}/_apis/wit/workitems/{}?$expand=relations&api-version=7.1",
            self.base_url, percent_encode_segment(organization), pbi_id
        );
        let data = self.get_json(url).await?;
        let tc_ids: Vec<i64> = data["relations"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter(|r| r["rel"].as_str().map(is_tested_by_forward).unwrap_or(false))
            .filter_map(|r| r["url"].as_str()?.rsplit('/').next()?.parse().ok())
            .collect();
        if tc_ids.is_empty() {
            return Ok(vec![]);
        }

        let mut cases = Vec::with_capacity(tc_ids.len());
        let urls: Vec<String> = tc_ids.chunks(Self::WORKITEM_BATCH_SIZE)
            .map(|chunk| {
                let ids_csv = chunk
                    .iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "{}/{}/_apis/wit/workitems?ids={}&fields=System.Id,System.Title,System.Tags,Microsoft.VSTS.TCM.AutomationStatus&api-version=7.1",
                    self.base_url, percent_encode_segment(organization), ids_csv
                )
            })
            .collect();
        for fetched in self.get_json_all(urls).await? {
            for w in fetched["value"].as_array().cloned().unwrap_or_default() {
                let fields = &w["fields"];
                cases.push(TestCaseSummary {
                    id: w["id"].as_i64().unwrap_or_default() as i32,
                    title: fields["System.Title"].as_str().unwrap_or_default().to_string(),
                    tags: fields["System.Tags"].as_str().unwrap_or_default().to_string(),
                    automation_status: fields["Microsoft.VSTS.TCM.AutomationStatus"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                });
            }
        }
        Ok(cases)
    }

    /// The tags of the given work items, id -> `System.Tags` as Azure
    /// DevOps holds them (`; `-separated; an item with none maps to an
    /// empty string). Read only: batched GETs asking for that one field.
    pub async fn get_test_case_tags(
        &self,
        organization: &str,
        ids: &[Option<i32>],
    ) -> Result<std::collections::HashMap<i32, String>, AdoError> {
        let mut unique: Vec<i32> = ids.iter().flatten().copied().collect();
        unique.sort_unstable();
        unique.dedup();
        let mut tags = std::collections::HashMap::with_capacity(unique.len());
        let urls: Vec<String> = unique.chunks(Self::WORKITEM_BATCH_SIZE)
            .map(|chunk| {
                let ids_csv = chunk.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
                format!(
                    "{}/{}/_apis/wit/workitems?ids={}&fields=System.Tags&api-version=7.1",
                    self.base_url, percent_encode_segment(organization), ids_csv
                )
            })
            .collect();
        for fetched in self.get_json_all(urls).await? {
            for w in fetched["value"].as_array().cloned().unwrap_or_default() {
                if let Some(id) = w["id"].as_i64() {
                    tags.insert(
                        id as i32,
                        w["fields"]["System.Tags"].as_str().unwrap_or_default().to_string(),
                    );
                }
            }
        }
        Ok(tags)
    }

    /// Test Cases the PBI is Tested By that were created at or after
    /// `since` and whose title is one of `titles` (outer whitespace
    /// ignored), as (id, title), ids ascending. What an upload whose
    /// `$batch` failed actually created. Read only: one WIQL plus batched GETs.
    pub async fn find_created_test_cases(
        &self,
        organization: &str,
        project: &str,
        pbi_id: i32,
        since: &str,
        titles: &[String],
    ) -> Result<Vec<(i32, String)>, AdoError> {
        let wiql = created_since_wiql(pbi_id, since).ok_or_else(|| AdoError::Http {
            status: 0,
            body: "the upload start time is not a date".into(),
        })?;
        // timePrecision: without it WIQL compares the date part only, and an
        // upload's own start would match every case created that day.
        let url = format!(
            "{}/{}/{}/_apis/wit/wiql?timePrecision=true&api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project)
        );
        let body = self
            .post_json_query(url, &serde_json::json!({ "query": wiql }))
            .await?;
        // The first row of a link query is the source itself, with no rel.
        let ids: Vec<i64> = body["workItemRelations"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter(|r| r["rel"].as_str().map(is_tested_by_forward).unwrap_or(false))
            .filter_map(|r| r["target"]["id"].as_i64())
            .collect();
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let wanted: std::collections::HashSet<&str> = titles.iter().map(|t| t.trim()).collect();
        let mut found: Vec<(i32, String)> = vec![];
        let urls: Vec<String> = ids.chunks(Self::WORKITEM_BATCH_SIZE)
            .map(|chunk| {
                let ids_csv = chunk.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
                format!(
                    "{}/{}/_apis/wit/workitems?ids={}&fields=System.Title&api-version=7.1",
                    self.base_url,
                    percent_encode_segment(organization),
                    ids_csv
                )
            })
            .collect();
        for fetched in self.get_json_all(urls).await? {
            for w in fetched["value"].as_array().cloned().unwrap_or_default() {
                let Some(id) = w["id"].as_i64() else { continue };
                let title = w["fields"]["System.Title"].as_str().unwrap_or_default().to_string();
                if wanted.contains(title.trim()) {
                    found.push((id as i32, title));
                }
            }
        }
        found.sort_by_key(|(id, _)| *id);
        Ok(found)
    }

    /// The JSON-patch document that creates a Test Case: every field the
    /// model carries, and - when `link_pbi` is given - the TestedBy-Reverse
    /// relation to that PBI in the SAME document, so a create is one
    /// request instead of a POST followed by a PATCH. Pure, so the batch
    /// upload can carry it as easily as `create_test_case` can POST it.
    #[allow(clippy::too_many_arguments)]
    pub fn create_test_case_doc(
        &self,
        organization: &str,
        project: &str,
        tc: &crate::model::TestCase,
        module_ref: Option<&str>,
        area_path: &str,
        iteration_path: &str,
        preconditions_ref: Option<&str>,
        link_pbi: Option<i32>,
        attach: &crate::step_attachments::AttachmentInput<'_>,
    ) -> (Vec<serde_json::Value>, Vec<String>) {
        let mut patch = vec![
            serde_json::json!({"op": "add", "path": "/fields/System.Title", "value": tc.title}),
            serde_json::json!({"op": "add", "path": "/fields/Microsoft.VSTS.TCM.Steps",
                "value": crate::steps_xml::build_steps_xml(&tc.steps)}),
            serde_json::json!({"op": "add", "path": "/fields/Microsoft.VSTS.TCM.AutomationStatus",
                "value": tc.automation_status}),
            // Every created case gets a priority: its own, or the default.
            serde_json::json!({"op": "add", "path": "/fields/Microsoft.VSTS.Common.Priority",
                "value": tc.priority.unwrap_or(crate::model::DEFAULT_PRIORITY)}),
        ];
        if !area_path.is_empty() {
            patch.push(serde_json::json!({"op": "add", "path": "/fields/System.AreaPath", "value": area_path}));
        }
        if !iteration_path.is_empty() {
            patch.push(serde_json::json!({"op": "add", "path": "/fields/System.IterationPath", "value": iteration_path}));
        }
        // Blankness is judged AFTER trimming: a field holding only spaces is
        // blank to the person who typed it, and treating it as content
        // wrote a module that matches no picklist entry and a precondition
        // of "<div>   </div>" - a field that looks empty and is not.
        if !tc.tags.trim().is_empty() {
            patch.push(serde_json::json!({"op": "add", "path": "/fields/System.Tags", "value": tc.tags.trim()}));
        }
        if let Some(m) = module_ref {
            if !tc.module_value.trim().is_empty() {
                patch.push(serde_json::json!({"op": "add", "path": format!("/fields/{m}"), "value": tc.module_value.trim()}));
            }
        }
        if let Some(p) = preconditions_ref {
            // A new work item stores the field as HTML: Markdown storage is
            // a switch someone flips on an existing item.
            if !tc.preconditions.trim().is_empty() {
                patch.push(serde_json::json!({"op": "add", "path": format!("/fields/{p}"),
                    "value": crate::case_markdown::prereq_md_to_html(tc.preconditions.trim())}));
            }
        }
        if let Some(pbi_id) = link_pbi {
            patch.push(serde_json::json!({
                "op": "add",
                "path": "/relations/-",
                "value": {
                    "rel": "Microsoft.VSTS.Common.TestedBy-Reverse",
                    "url": self.work_item_url(organization, project, pbi_id),
                    "attributes": {"comment": "Linked by DevOps Test Case Manager"},
                },
            }));
        }
        // A create writes the Steps field from the steps, so the ids are the
        // ones `build_steps_xml` numbers (2, 3, ...).
        let ids = crate::steps_xml::parse_step_ids(&crate::steps_xml::build_steps_xml(&tc.steps));
        let extra = crate::step_attachments::document_ops(tc, &ids, attach);
        patch.extend(extra.ops);
        (patch, extra.notes)
    }

    /// The canonical URL of a work item - what a relation points at.
    pub(crate) fn work_item_url(&self, organization: &str, project: &str, id: i32) -> String {
        format!(
            "{}/{}/{}/_apis/wit/workitems/{}",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project),
            id
        )
    }

    /// POST a new Test Case work item, ported from v1 create_test_case.
    /// Only creates work items of type 'Test Case'. Returns the new id.
    #[allow(clippy::too_many_arguments)]
    pub async fn create_test_case(
        &self,
        organization: &str,
        project: &str,
        tc: &crate::model::TestCase,
        module_ref: Option<&str>,
        area_path: &str,
        iteration_path: &str,
        preconditions_ref: Option<&str>,
    ) -> Result<i32, AdoError> {
        let patch = self.create_test_case_doc(
            organization, project, tc, module_ref, area_path, iteration_path, preconditions_ref, None,
            &crate::step_attachments::AttachmentInput::NONE,
        ).0;
        let url = format!(
            "{}/{}/{}/_apis/wit/workitems/$Test%20Case?api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project)
        );
        let data = self
            .send_json_patch(reqwest::Method::POST, url, &serde_json::Value::Array(patch))
            .await
            // A rule refusal says which field, in plain words, for whoever
            // shows `user_text()`; the raw body is in the log (transport).
            .map_err(AdoError::with_plain_body)?;
        // A create with no id is not a create. `unwrap_or_default` handed
        // back work item 0 and called it success, so the queue reported
        // "created #0" and the link that followed went looking for a work
        // item that does not exist.
        data["id"].as_i64().map(|id| id as i32).ok_or_else(|| AdoError::Http {
            status: 0,
            body: format!(
                "Azure DevOps accepted the test case but its response carried no work item id, \
                 so there is nothing to link or report: {data}"
            ),
        })
    }

    /// PATCH System.State and return the state ADO actually persisted.
    /// Server-side rules (required dates, disallowed transitions) can reject
    /// or rewrite the change - the response body is the truth, so callers
    /// must never assume the requested state was applied. On a 400 rule
    /// rejection, ADO's human-readable message replaces the raw JSON body.
    pub async fn set_work_item_state(
        &self,
        organization: &str,
        project: &str,
        wi_id: i32,
        state: &str,
    ) -> Result<String, AdoError> {
        let patch = serde_json::json!([
            {"op": "add", "path": "/fields/System.State", "value": state}
        ]);
        let url = format!(
            "{}/{}/{}/_apis/wit/workitems/{}?api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project), wi_id
        );
        let data = self
            .send_json_patch(reqwest::Method::PATCH, url, &patch)
            .await
            .map_err(|e| match e {
                AdoError::Http { status: 400, body } => {
                    let msg = serde_json::from_str::<serde_json::Value>(&body)
                        .ok()
                        .and_then(|v| v["message"].as_str().map(String::from))
                        .unwrap_or(body);
                    AdoError::Http { status: 400, body: msg }
                }
                other => other,
            })?;
        Ok(data["fields"]["System.State"]
            .as_str()
            .unwrap_or_default()
            .to_string())
    }

    /// PATCH a work item's fields ({reference_name: value}); the 'add' op
    /// creates-or-replaces. Ported from v1 update_work_item_fields.
    ///
    /// One exception to "creates-or-replaces": System.Tags. Azure DevOps
    /// treats `add` on that one field as a MERGE, so writing tags through
    /// here can only ever grow the list - use `tags_write_ops` when a
    /// removal has to stick.
    pub async fn update_work_item_fields(
        &self,
        organization: &str,
        project: &str,
        wi_id: i32,
        fields: &[(String, String)],
    ) -> Result<(), AdoError> {
        let patch: Vec<serde_json::Value> = fields
            .iter()
            .map(|(r, v)| serde_json::json!({"op": "add", "path": format!("/fields/{r}"), "value": v}))
            .collect();
        self.patch_work_item_ops(organization, project, wi_id, patch).await
    }

    /// PATCH a work item with explicit JSON-Patch operations.
    async fn patch_work_item_ops(
        &self,
        organization: &str,
        project: &str,
        wi_id: i32,
        ops: Vec<serde_json::Value>,
    ) -> Result<(), AdoError> {
        let url = format!(
            "{}/{}/{}/_apis/wit/workitems/{}?api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project), wi_id
        );
        self.send_json_patch(reqwest::Method::PATCH, url, &serde_json::Value::Array(ops))
            .await?;
        Ok(())
    }

    /// Title and AutomationStatus are always overwritten (is_valid rejects an
    /// empty title before any submit). Tags, module and Preconditions follow
    /// `blanks` - see `BlankPolicy`, which is the whole of the difference
    /// between an import and someone editing a form.
    ///
    /// `original_steps_xml` is the Steps field as Azure DevOps currently
    /// holds it, when the caller has it. See `steps_patch` for why that
    /// matters - in short, without it, saving a case you only retitled
    /// deletes the formatting and screenshots from its steps.
    ///
    /// `original_tags` is System.Tags as Azure DevOps currently holds it,
    /// when the caller has it - it decides which PATCH op can actually
    /// REMOVE a tag. See `tags_write_ops`.
    ///
    /// `original_prereq` is the prerequisites field as Azure DevOps
    /// currently holds it, when the caller has it. See `prereq_patch`:
    /// with it, a save that did not edit the field leaves it out.
    #[allow(clippy::too_many_arguments)]
    pub async fn update_test_case_from_model(
        &self,
        organization: &str,
        project: &str,
        tc_id: i32,
        tc: &crate::model::TestCase,
        module_ref: Option<&str>,
        preconditions_ref: Option<&str>,
        original_steps_xml: Option<&str>,
        original_tags: Option<&str>,
        original_prereq: Option<&super::StoredText>,
        blanks: BlankPolicy,
    ) -> Result<(), AdoError> {
        let ops = self.update_test_case_doc(
            tc, module_ref, preconditions_ref, original_steps_xml, original_tags, original_prereq, blanks,
            &crate::step_attachments::AttachmentInput::NONE,
        ).0;
        self.patch_work_item_ops(organization, project, tc_id, ops).await
    }

    /// `update_test_case_from_model` plus the case's step attachments.
    ///
    /// A case with no attachment work (no step carries one, none removed)
    /// takes the plain path: no extra request, the document 2.4.2 sent.
    /// Otherwise the case's relations are read first (a failed read saves
    /// everything else and says so), new files are uploaded, and the
    /// relation ops ride in the same PATCH. Returns the row notes.
    #[allow(clippy::too_many_arguments)]
    pub async fn update_test_case_with_attachments(
        &self,
        organization: &str,
        project: &str,
        tc_id: i32,
        tc: &crate::model::TestCase,
        module_ref: Option<&str>,
        preconditions_ref: Option<&str>,
        original_steps_xml: Option<&str>,
        original_tags: Option<&str>,
        original_prereq: Option<&super::StoredText>,
        blanks: BlankPolicy,
    ) -> Result<Vec<String>, String> {
        self.update_test_case_attached(
            organization, project, tc_id, tc, module_ref, preconditions_ref,
            original_steps_xml, original_tags, original_prereq, blanks,
        )
        .await
        .map(|(notes, _)| notes)
    }

    /// `update_test_case_with_attachments` that also reports the files it
    /// attached (step, local path, new id), so the editor can swap each path
    /// for its id and never upload it twice.
    #[allow(clippy::too_many_arguments)]
    pub async fn update_test_case_attached(
        &self,
        organization: &str,
        project: &str,
        tc_id: i32,
        tc: &crate::model::TestCase,
        module_ref: Option<&str>,
        preconditions_ref: Option<&str>,
        original_steps_xml: Option<&str>,
        original_tags: Option<&str>,
        original_prereq: Option<&super::StoredText>,
        blanks: BlankPolicy,
    ) -> Result<(Vec<String>, Vec<crate::commands::queue::AttachedFile>), String> {
        use crate::step_attachments::{has_attachment_work, AttachmentInput};
        if !has_attachment_work(tc) {
            self.update_test_case_from_model(
                organization, project, tc_id, tc, module_ref, preconditions_ref,
                original_steps_xml, original_tags, original_prereq, blanks,
            )
            .await
            .map_err(|e| e.plain_text())?;
            return Ok((vec![], vec![]));
        }
        let mut notes: Vec<String> = Vec::new();
        let current = match self.case_relations(organization, &[tc_id]).await {
            Ok(mut m) => m.remove(&tc_id),
            Err(e) => {
                crate::applog::warn(&format!("could not read attachments of #{tc_id}: {e}"));
                None
            }
        };
        let uploaded = if current.is_some() {
            self.upload_step_files(organization, project, &tc.steps).await?
        } else {
            notes.push(crate::step_attachments::ATTACHMENTS_NOT_READ.to_string());
            Vec::new()
        };
        let (ops, doc_notes) = self.update_test_case_doc(
            tc, module_ref, preconditions_ref, original_steps_xml, original_tags, original_prereq, blanks,
            &AttachmentInput { current: current.as_ref(), uploaded: &uploaded, skip: current.is_none() },
        );
        notes.extend(doc_notes);
        let guarded = ops.iter().any(|o| o["op"] == "test" && o["path"] == "/rev");
        let attached = crate::commands::queue::attached_files(tc, &uploaded, &serde_json::Value::Array(ops.clone()));
        self.patch_work_item_ops(organization, project, tc_id, ops).await.map_err(|e| match e {
            AdoError::Http { status, ref body } if guarded && is_failed_rev_test(status, body) => {
                crate::applog::warn(&format!("attachment save of #{tc_id} refused: {e}"));
                "This case changed in Azure DevOps after it was read, so nothing was saved. Upload it again."
                    .to_string()
            }
            other => other.plain_text(),
        })?;
        Ok((notes, attached))
    }

    /// The JSON-patch ops an update sends - the same document whether it
    /// goes out alone or inside a batch. Pure.
    #[allow(clippy::too_many_arguments)]
    pub fn update_test_case_doc(
        &self,
        tc: &crate::model::TestCase,
        module_ref: Option<&str>,
        preconditions_ref: Option<&str>,
        original_steps_xml: Option<&str>,
        original_tags: Option<&str>,
        original_prereq: Option<&super::StoredText>,
        blanks: BlankPolicy,
        attach: &crate::step_attachments::AttachmentInput<'_>,
    ) -> (Vec<serde_json::Value>, Vec<String>) {
        let mut fields = vec![
            ("System.Title".to_string(), tc.title.clone()),
            (
                "Microsoft.VSTS.TCM.AutomationStatus".to_string(),
                tc.automation_status.clone(),
            ),
        ];
        if let Some(xml) = steps_patch(&tc.steps, original_steps_xml) {
            fields.push(("Microsoft.VSTS.TCM.Steps".to_string(), xml));
        }
        // A blank is either "no opinion" or "erase it", and only the caller
        // knows which.
        // Trimmed, because a field holding only spaces is blank to the
        // person who left it that way. Judging it as content meant a Skip
        // import overwrote real tags with a space, and wrote a precondition
        // of "<div>   </div>" - which is the "looks blank but is not" case
        // the Clear branch below already went out of its way to avoid.
        let writes = |value: &str| blanks == BlankPolicy::Clear || !value.trim().is_empty();
        // Tags do NOT ride in `fields`: the plain `add` op those become
        // merges on this one field, which is exactly the "removed a tag,
        // nothing happened" bug. They get their own op(s) below.
        let tag_ops = if writes(&tc.tags) {
            tags_write_ops(&tc.tags, original_tags)
        } else {
            vec![]
        };
        if let Some(m) = module_ref {
            if writes(&tc.module_value) {
                fields.push((m.to_string(), tc.module_value.trim().to_string()));
            }
        }
        // Set when the prerequisites are written into a field the work item
        // stores as Markdown: see the format op below.
        let mut markdown_field: Option<&str> = None;
        if let Some(p) = preconditions_ref {
            if writes(&tc.preconditions) {
                if let Some(value) = prereq_patch(&tc.preconditions, original_prereq) {
                    fields.push((p.to_string(), value));
                    if original_prereq.is_some_and(|o| o.markdown) {
                        markdown_field = Some(p);
                    }
                }
            }
        }
        let mut ops: Vec<serde_json::Value> = fields
            .iter()
            .map(|(r, v)| serde_json::json!({"op": "add", "path": format!("/fields/{r}"), "value": v}))
            .collect();
        // Azure DevOps keeps a multi-line field's format as the last edit
        // chose it. A write of the value alone may store the field back as
        // HTML, and the Markdown then shows as `**admin**`. Saying Markdown
        // with the write keeps the format the item already has - it never
        // converts a field, because it is only sent for one already Markdown.
        if let Some(p) = markdown_field {
            ops.push(serde_json::json!({"op": "add", "path": format!("/multilineFieldsFormat/{p}"), "value": "Markdown"}));
        }
        // Priority only when the case sets one, whatever `blanks` says:
        // `None` means "leave Azure DevOps' value alone", and an update
        // never resets a priority to the create default.
        if let Some(p) = tc.priority {
            ops.push(serde_json::json!({"op": "add", "path": "/fields/Microsoft.VSTS.Common.Priority", "value": p}));
        }
        ops.extend(tag_ops);
        let extra = if attach.skip || !crate::step_attachments::has_attachment_work(tc) {
            Default::default()
        } else {
            crate::step_attachments::document_ops(tc, &final_step_ids(&tc.steps, original_steps_xml), attach)
        };
        ops.extend(extra.ops);
        (ops, extra.notes)
    }

    /// PATCH the Test Case to add a TestedBy-Reverse relation to the PBI -
    /// 'Tests' on the Test Case side, 'Tested By' on the PBI side. The PBI
    /// itself is never modified directly. Ported from v1 link_to_pbi.
    pub async fn link_to_pbi(
        &self,
        organization: &str,
        project: &str,
        test_case_id: i32,
        pbi_id: i32,
    ) -> Result<(), AdoError> {
        let pbi_url = self.work_item_url(organization, project, pbi_id);
        let patch = serde_json::json!([{
            "op": "add",
            "path": "/relations/-",
            "value": {
                "rel": "Microsoft.VSTS.Common.TestedBy-Reverse",
                "url": pbi_url,
                "attributes": {"comment": "Linked by DevOps Test Case Manager"},
            },
        }]);
        let url = format!(
            "{}/{}/{}/_apis/wit/workitems/{}?api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project), test_case_id
        );
        self.send_json_patch(reqwest::Method::PATCH, url, &patch).await?;
        Ok(())
    }

}

/// A work item's `Microsoft.VSTS.Common.Priority` as read back: a number
/// (or its string form) in 1-4, else `None` - a missing or odd value leaves
/// the case without one, so a save does not write it back.
pub fn parse_priority(v: &serde_json::Value) -> Option<i32> {
    let n = match v {
        serde_json::Value::Number(n) => n.as_i64()?,
        serde_json::Value::String(s) => s.trim().parse::<i64>().ok()?,
        _ => return None,
    };
    let n = i32::try_from(n).ok()?;
    crate::model::VALID_PRIORITIES.contains(&n).then_some(n)
}

/// The text clause shared by the per-project and organization-wide PBI
/// searches: title CONTAINS (quotes escaped), OR exact id when numeric.
fn pbi_search_clause(text: &str) -> String {
    let safe = text.trim().replace('\'', "''");
    let clause = format!("[System.Title] CONTAINS '{safe}'");
    match text.trim().parse::<i64>() {
        Ok(id) => format!("([System.Id] = {id} OR {clause})"),
        Err(_) => clause,
    }
}

/// Is this relation "the test cases that test THIS work item"?
///
/// Exact match on the forward direction, because the two directions are
/// different links: `TestedBy-Forward` hangs test cases off a PBI, while
/// `TestedBy-Reverse` ("Tests") points the other way. A substring test for
/// "testedby" matched BOTH, so asking for the test cases of an id that was
/// itself a Test Case followed the reverse link and returned the PBI
/// rendered as a test case (2026-08 audit, R-3). Microsoft's own MCP
/// server compares the rel by equality for the same reason.
pub(super) fn is_tested_by_forward(rel: &str) -> bool {
    rel.eq_ignore_ascii_case("Microsoft.VSTS.Common.TestedBy-Forward")
}

/// One test case's fate after a relink attempt - same shape as
/// `deletion::DeleteOutcome` but named for what actually happened: a
/// successful MOVE reported as `deleted: true` would be a lie in the one
/// report a worried user reads most carefully.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct RelinkOutcome {
    pub id: i32,
    pub moved: bool,
    /// Why not, when it was not. `None` on success. Structured, so the
    /// frontend's describeAdoError can lift Azure DevOps' own sentence.
    pub error: Option<super::AdoError>,
}

impl AdoClient {
    /// Move a Test Case's PBI link: drop the TestedBy-Reverse relation
    /// that points at `from_pbi` and add one pointing at `to_pbi`, in ONE
    /// PATCH - the case is never observable in a half-moved state. The
    /// requirement-based suites follow on their own, because they populate
    /// from exactly this link.
    ///
    /// The remove is BY INDEX, which Azure DevOps requires - so the
    /// relations are read first and the index found by matching the
    /// relation URL's trailing id. A case that carries no link to
    /// `from_pbi` is reported as such rather than silently linked to a
    /// second PBI: the caller thought it lived somewhere it does not, and
    /// that misunderstanding is worth surfacing before any write.
    pub async fn relink_test_case(
        &self,
        organization: &str,
        project: &str,
        test_case_id: i32,
        from_pbi: i32,
        to_pbi: i32,
    ) -> Result<(), AdoError> {
        let url = format!(
            "{}/{}/_apis/wit/workitems/{}?$expand=relations&api-version=7.1",
            self.base_url, percent_encode_segment(organization), test_case_id
        );
        let data = self.get_json(url).await?;
        let relations = data["relations"].as_array().cloned().unwrap_or_default();
        let from_suffix_slash = format!("/{from_pbi}");
        let idx = relations.iter().position(|r| {
            r["rel"]
                .as_str()
                .map(|s| s.eq_ignore_ascii_case("Microsoft.VSTS.Common.TestedBy-Reverse"))
                .unwrap_or(false)
                && r["url"]
                    .as_str()
                    .map(|u| u.ends_with(&from_suffix_slash))
                    .unwrap_or(false)
        });
        let Some(idx) = idx else {
            return Err(AdoError::Http {
                status: 0,
                body: format!("test case #{test_case_id} carries no link to PBI #{from_pbi}"),
            });
        };

        let to_url = format!(
            "{}/{}/{}/_apis/wit/workitems/{}",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project), to_pbi
        );
        // `test` on rev first: if the case changed between the read above
        // and this write, the whole PATCH is refused rather than removing
        // an index that now names a different relation.
        let patch = serde_json::json!([
            { "op": "test", "path": "/rev", "value": data["rev"] },
            { "op": "remove", "path": format!("/relations/{idx}") },
            { "op": "add", "path": "/relations/-", "value": {
                "rel": "Microsoft.VSTS.Common.TestedBy-Reverse",
                "url": to_url,
                "attributes": {"comment": "Relinked by DevOps Test Case Manager"},
            }},
        ]);
        let url = format!(
            "{}/{}/{}/_apis/wit/workitems/{}?api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project), test_case_id
        );
        self.send_json_patch(reqwest::Method::PATCH, url, &patch).await?;
        Ok(())
    }

    /// All writable fields on the Test Case type, ported from v1
    /// get_test_case_fields: readOnly dropped, System.* dropped except
    /// Title/Tags/Description, sorted by display name. Read only.
    pub async fn get_test_case_fields(
        &self,
        organization: &str,
        project: &str,
    ) -> Result<Vec<FieldRef>, AdoError> {
        let url = format!(
            "{}/{}/{}/_apis/wit/workitemtypes/Test%20Case/fields?api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project)
        );
        let data = self.get_json(url).await?;
        let mut fields: Vec<FieldRef> = data["value"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(|f| {
                let reference_name = f["referenceName"].as_str()?.to_string();
                if f["readOnly"].as_bool().unwrap_or(false) {
                    return None;
                }
                if reference_name.starts_with("System.")
                    && !matches!(
                        reference_name.as_str(),
                        "System.Title" | "System.Tags" | "System.Description"
                    )
                {
                    return None;
                }
                Some(FieldRef {
                    name: f["name"].as_str().unwrap_or(&reference_name).to_string(),
                    reference_name,
                })
            })
            .collect();
        fields.sort_by_key(|f| f.name.to_lowercase());
        Ok(fields)
    }

    /// The v1 Edit-tab field set (same batch endpoint as the summaries) plus
    /// the optional module/preconditions refs, with steps parsed and
    /// preconditions read as Markdown for editing. Read only.
    pub async fn get_pbi_test_cases_full(
        &self,
        organization: &str,
        pbi_id: i32,
        module_ref: Option<&str>,
        preconditions_ref: Option<&str>,
    ) -> Result<Vec<TestCaseFull>, AdoError> {
        let url = format!(
            "{}/{}/_apis/wit/workitems/{}?$expand=relations&api-version=7.1",
            self.base_url, percent_encode_segment(organization), pbi_id
        );
        let data = self.get_json(url).await?;
        let tc_ids: Vec<i64> = data["relations"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter(|r| r["rel"].as_str().map(is_tested_by_forward).unwrap_or(false))
            .filter_map(|r| r["url"].as_str()?.rsplit('/').next()?.parse().ok())
            .collect();
        if tc_ids.is_empty() {
            return Ok(vec![]);
        }

        self.get_test_cases_by_ids(organization, &tc_ids_i32(&tc_ids), module_ref, preconditions_ref)
            .await
    }

    /// Full test cases for arbitrary work-item ids (chunked at 200) - the
    /// suite browser's Edit-cases handoff and browser views use this
    /// directly; get_pbi_test_cases_full delegates here. Read only.
    pub async fn get_test_cases_by_ids(
        &self,
        organization: &str,
        ids: &[i32],
        module_ref: Option<&str>,
        preconditions_ref: Option<&str>,
    ) -> Result<Vec<TestCaseFull>, AdoError> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let fields = full_case_fields(module_ref, preconditions_ref);

        let mut cases = Vec::with_capacity(ids.len());
        let urls: Vec<String> = ids.chunks(Self::WORKITEM_BATCH_SIZE)
            .map(|chunk| {
                let ids_csv = chunk
                    .iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "{}/{}/_apis/wit/workitems?ids={}&fields={}&api-version=7.1",
                    self.base_url,
                    organization,
                    ids_csv,
                    fields
                )
            })
            .collect();
        for fetched in self.get_json_all(urls).await? {
            for w in fetched["value"].as_array().cloned().unwrap_or_default() {
                cases.push(case_from_row(&w, module_ref, preconditions_ref));
            }
        }
        Ok(cases)
    }

    /// One test case as it read at `as_of` (`applog::iso_stamp` form), read
    /// only. `None` when Azure DevOps has nothing for it then.
    pub async fn get_test_case_as_of(
        &self,
        organization: &str,
        id: i32,
        as_of: &str,
        preconditions_ref: Option<&str>,
    ) -> Result<Option<TestCaseFull>, AdoError> {
        let url = format!(
            "{}/{}/_apis/wit/workitems?ids={id}&fields={}&asOf={}&api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            full_case_fields(None, preconditions_ref),
            percent_encode_segment(as_of)
        );
        match self.get_json(url).await {
            Ok(data) => Ok(data["value"]
                .as_array()
                .and_then(|rows| rows.iter().find(|w| w["id"].as_i64() == Some(i64::from(id))))
                .map(|w| case_from_row(&naming_old_format(w, preconditions_ref), None, preconditions_ref))),
            Err(AdoError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The text of each of `ids` and the project it is in, read only. An id
    /// that is no work item in `organization` is left out
    /// (`errorPolicy=omit`), so one script of another organization never
    /// stops the rest being read.
    pub async fn get_case_texts_with_projects(
        &self,
        organization: &str,
        ids: &[i32],
    ) -> Result<Vec<CaseText>, AdoError> {
        let mut out = Vec::with_capacity(ids.len());
        let urls: Vec<String> = ids.chunks(Self::WORKITEM_BATCH_SIZE)
            .map(|chunk| {
                let ids_csv = chunk.iter().map(i32::to_string).collect::<Vec<_>>().join(",");
                format!(
                    "{}/{}/_apis/wit/workitems?ids={}&fields=System.Id,System.TeamProject,Microsoft.VSTS.TCM.Steps&errorPolicy=omit&api-version=7.1",
                    self.base_url,
                    percent_encode_segment(organization),
                    ids_csv
                )
            })
            .collect();
        for fetched in self.get_json_all(urls).await? {
            for w in fetched["value"].as_array().cloned().unwrap_or_default() {
                let Some(id) = w["id"].as_i64() else { continue };
                let f = &w["fields"];
                let steps = crate::steps_xml::parse_steps_xml(f["Microsoft.VSTS.TCM.Steps"].as_str().unwrap_or_default());
                out.push(CaseText {
                    id: id as i32,
                    project: f["System.TeamProject"].as_str().unwrap_or_default().to_string(),
                    // Words, not Markdown: the seen check matches phrases.
                    text: crate::steps_xml::plain_texts(&steps),
                });
            }
        }
        Ok(out)
    }

    /// State, area path and iteration path for each id, read with the
    /// work-item batch route (one POST per 200 ids; the POST only reads).
    /// A field a work item lacks comes back empty; ADO's order is kept.
    pub async fn get_case_meta(
        &self,
        organization: &str,
        ids: &[i32],
    ) -> Result<Vec<super::CaseMeta>, AdoError> {
        let mut out = Vec::with_capacity(ids.len());
        use futures::stream::{self, StreamExt, TryStreamExt};
        let url = format!(
            "{}/{}/_apis/wit/workitemsbatch?api-version=7.1",
            self.base_url,
            percent_encode_segment(organization)
        );
        // Owned bodies, built first: a closure over borrowed chunks is not
        // general enough for the Send check on the command futures.
        let bodies: Vec<serde_json::Value> = ids
            .chunks(Self::WORKITEM_BATCH_SIZE)
            .map(|chunk| {
                serde_json::json!({
                    "ids": chunk,
                    "fields": ["System.Id", "System.State", "System.AreaPath", "System.IterationPath"],
                })
            })
            .collect();
        let pages: Vec<serde_json::Value> = stream::iter(bodies)
            .map(|body| {
                let url = url.clone();
                async move { self.post_json_query(url, &body).await }
            })
            .buffered(super::READ_CONCURRENCY)
            .try_collect()
            .await?;
        for fetched in pages {
            for w in fetched["value"].as_array().cloned().unwrap_or_default() {
                let f = &w["fields"];
                let str_of = |key: &str| f[key].as_str().unwrap_or_default().to_string();
                out.push(super::CaseMeta {
                    id: w["id"].as_i64().unwrap_or_default() as i32,
                    state: str_of("System.State"),
                    area_path: str_of("System.AreaPath"),
                    iteration_path: str_of("System.IterationPath"),
                });
            }
        }
        Ok(out)
    }

    /// Which type bugs are filed as on this project's process, ported from
    /// v1 detect_bug_type: prefer Bug (ReproSteps), fall back to Issue
    /// (Description). Enumeration failure assumes Bug. Read only.
    pub async fn detect_bug_type(
        &self,
        organization: &str,
        project: &str,
    ) -> Result<BugTypeInfo, AdoError> {
        let url = format!(
            "{}/{}/{}/_apis/wit/workitemtypes?api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project)
        );
        let names: Vec<String> = match self.get_json(url).await {
            Ok(data) => data["value"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .filter_map(|wt| wt["name"].as_str().map(String::from))
                .collect(),
            Err(_) => vec![], // enumeration failure -> assume Bug (v1 behaviour)
        };
        let info = if names.iter().any(|n| n == "Bug") || names.is_empty() {
            BugTypeInfo {
                wi_type: "Bug".into(),
                repro_field: "Microsoft.VSTS.TCM.ReproSteps".into(),
                has_severity: true,
            }
        } else if names.iter().any(|n| n == "Issue") {
            BugTypeInfo {
                wi_type: "Issue".into(),
                repro_field: "System.Description".into(),
                has_severity: false,
            }
        } else {
            BugTypeInfo {
                wi_type: "Bug".into(),
                repro_field: "Microsoft.VSTS.TCM.ReproSteps".into(),
                has_severity: true,
            }
        };
        Ok(info)
    }

    /// POST a new work item of `wi_type` with fields and optional Related
    /// links. Returns (id, web_url). Only POST - never DELETEs.
    pub async fn create_work_item(
        &self,
        organization: &str,
        project: &str,
        wi_type: &str,
        fields: &[(String, String)],
        related_ids: &[i32],
        parent_id: Option<i32>,
    ) -> Result<(i32, String), AdoError> {
        let mut patch: Vec<serde_json::Value> = fields
            .iter()
            .map(|(r, v)| serde_json::json!({"op": "add", "path": format!("/fields/{r}"), "value": v}))
            .collect();
        // A non-positive id is never a real work item - callers use 0 for
        // "no PBI here" (a bug filed from a suite-scoped runner session),
        // and a Related link to /workitems/0 would 400 the whole create.
        for rel_id in related_ids.iter().filter(|i| **i > 0) {
            patch.push(serde_json::json!({
                "op": "add",
                "path": "/relations/-",
                "value": {
                    "rel": "System.LinkTypes.Related",
                    "url": format!("{}/{}/{}/_apis/wit/workitems/{}", self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project), rel_id),
                },
            }));
        }
        // Hierarchy-Reverse = "my parent is" - lands the new item under its
        // PBI/Feature so boards and backlogs nest it correctly.
        if let Some(pid) = parent_id {
            patch.push(serde_json::json!({
                "op": "add",
                "path": "/relations/-",
                "value": {
                    "rel": "System.LinkTypes.Hierarchy-Reverse",
                    "url": format!("{}/{}/{}/_apis/wit/workitems/{}", self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project), pid),
                },
            }));
        }
        let url = format!(
            "{}/{}/{}/_apis/wit/workitems/${}?api-version=7.1",
            self.base_url,
            organization,
            project,
            urlencoding::encode(wi_type)
        );
        let data = self
            .send_json_patch(reqwest::Method::POST, url, &serde_json::Value::Array(patch))
            .await?;
        let web = data["_links"]["html"]["href"].as_str().unwrap_or_default().to_string();
        Ok((data["id"].as_i64().unwrap_or_default() as i32, web))
    }

    /// Upload raw bytes as a work-item attachment; returns the attachment
    /// URL for an AttachedFile relation. POST only.
    pub async fn upload_wi_attachment(
        &self,
        organization: &str,
        project: &str,
        file_name: &str,
        bytes: Vec<u8>,
    ) -> Result<String, AdoError> {
        let url = format!(
            "{}/{}/{}/_apis/wit/attachments?fileName={}&api-version=7.1",
            self.base_url,
            organization,
            project,
            urlencoding::encode(file_name)
        );
        // Through the funnel: paced, logged, throttle hints honoured. A
        // deadline scaled to the size: a large file on a slow link outlasts
        // the ordinary 60 s.
        let deadline = super::upload_timeout(bytes.len());
        let resp = self
            .send(reqwest::Method::POST, &url, |r| {
                r.timeout(deadline)
                    .header("Accept", "application/json")
                    .header("Content-Type", "application/octet-stream")
                    .body(bytes)
            })
            .await?;
        let data = Self::handle_json(resp).await?;
        Ok(data["url"].as_str().unwrap_or_default().to_string())
    }

    /// PATCH an AttachedFile relation onto a work item (bug screenshots).
    pub async fn add_wi_attachment_relation(
        &self,
        organization: &str,
        project: &str,
        wi_id: i32,
        attachment_url: &str,
    ) -> Result<(), AdoError> {
        let patch = serde_json::json!([{
            "op": "add",
            "path": "/relations/-",
            "value": {"rel": "AttachedFile", "url": attachment_url},
        }]);
        let url = format!(
            "{}/{}/{}/_apis/wit/workitems/{}?api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project), wi_id
        );
        self.send_json_patch(reqwest::Method::PATCH, url, &patch).await?;
        Ok(())
    }

    /// All work-item tag names in the project, sorted (v1 get_tags, for the
    /// manual-entry autocomplete). Read only.
    pub async fn get_tags(&self, organization: &str, project: &str) -> Result<Vec<String>, AdoError> {
        let url = format!(
            "{}/{}/{}/_apis/wit/tags?api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project)
        );
        let data = self.get_json(url).await?;
        let mut tags: Vec<String> = data["value"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(|t| t["name"].as_str().map(String::from))
            .collect();
        tags.sort_by_key(|t| t.to_lowercase());
        Ok(tags)
    }

    /// The project's Area or Iteration tree flattened to path strings,
    /// ported from v1 get_classification_paths: built from node NAMES, not
    /// the node's `path` field (that carries an extra \Area or \Iteration
    /// segment the stored field values don't have). Failure -> empty so
    /// pickers fall back gracefully. Read only.
    pub async fn get_classification_paths(
        &self,
        organization: &str,
        project: &str,
        structure: &str,
    ) -> Result<Vec<String>, AdoError> {
        Ok(self
            .classification_paths_strict(organization, project, structure)
            .await
            .unwrap_or_default())
    }

    /// `get_classification_paths` that tells the caller why it failed. The
    /// per-project pickers keep the forgiving one above; a fan-out over
    /// projects must see a refusal (to skip and count the project) and an
    /// expired sign-in (to fail whole), which "failure -> empty" hides.
    async fn classification_paths_strict(
        &self,
        organization: &str,
        project: &str,
        structure: &str,
    ) -> Result<Vec<String>, AdoError> {
        let url = format!(
            "{}/{}/{}/_apis/wit/classificationnodes/{}?$depth=14&api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project), structure
        );
        let root = self.get_json(url).await?;
        fn walk(node: &serde_json::Value, prefix: &str, out: &mut Vec<String>) {
            let name = node["name"].as_str().unwrap_or_default();
            let path = if prefix.is_empty() {
                name.to_string()
            } else {
                format!("{prefix}\\{name}")
            };
            out.push(path.clone());
            for child in node["children"].as_array().cloned().unwrap_or_default() {
                walk(&child, &path, out);
            }
        }
        let mut paths = vec![];
        walk(&root, "", &mut paths);
        Ok(paths)
    }

    /// The Area paths of every project of the organization, together (the
    /// "treat all projects as one" path): each path starts with its own
    /// project, which is the grouping. Projects past the fan-out cap are
    /// left out and counted in `coverage`; one the person cannot read is
    /// skipped and counted out; a project with nothing under its root (a
    /// repository-only project) adds no area. Read only.
    pub async fn classification_paths_all(
        &self,
        organization: &str,
    ) -> Result<crate::work_board::AreasAll, AdoError> {
        let (projects, total) = super::fanout::capped(self.org_project_names(organization).await?);
        let results = super::fanout::per_project(&projects, |project| async move {
            self.classification_paths_strict(organization, &project, "areas").await
        })
        .await;
        let (read, coverage) = super::fanout::gather(results, total)?;
        let mut paths: Vec<String> = read
            .into_iter()
            .filter(|(project, paths)| !(paths.len() == 1 && paths[0] == *project))
            .flat_map(|(_, paths)| paths)
            .collect();
        paths.sort_by_key(|p| p.to_lowercase());
        Ok(crate::work_board::AreasAll { paths, coverage })
    }

    /// Iteration paths WITH their sprint dates (classificationnodes carries
    /// startDate/finishDate in `attributes`), so pickers can render like
    /// Azure DevOps's own iteration dropdown. Non-sprint nodes (the project
    /// root, grouping folders) have no dates. Failure -> empty. Read only.
    pub async fn get_iterations_dated(
        &self,
        organization: &str,
        project: &str,
    ) -> Result<Vec<crate::work_board::IterationRef>, AdoError> {
        let url = format!(
            "{}/{}/{}/_apis/wit/classificationnodes/iterations?$depth=14&api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project)
        );
        let root = match self.get_json(url).await {
            Ok(v) => v,
            Err(_) => return Ok(vec![]),
        };
        fn walk(node: &serde_json::Value, prefix: &str, out: &mut Vec<crate::work_board::IterationRef>) {
            let name = node["name"].as_str().unwrap_or_default();
            let path = if prefix.is_empty() {
                name.to_string()
            } else {
                format!("{prefix}\\{name}")
            };
            out.push(crate::work_board::IterationRef {
                path: path.clone(),
                start_date: node["attributes"]["startDate"].as_str().map(str::to_string),
                finish_date: node["attributes"]["finishDate"].as_str().map(str::to_string),
            });
            for child in node["children"].as_array().cloned().unwrap_or_default() {
                walk(&child, &path, out);
            }
        }
        let mut out = vec![];
        walk(&root, "", &mut out);
        Ok(out)
    }

    /// A work item's area + iteration path (used to home the PBI's test
    /// plan). Read only.
    pub async fn get_work_item_paths(
        &self,
        organization: &str,
        project: &str,
        wi_id: i32,
    ) -> Result<(String, String), AdoError> {
        let url = format!(
            "{}/{}/{}/_apis/wit/workitems/{}?api-version=7.1&$select=System.AreaPath,System.IterationPath",
            self.base_url,
            percent_encode_segment(organization),
            percent_encode_segment(project), wi_id
        );
        let data = self.get_json(url).await?;
        Ok((
            data["fields"]["System.AreaPath"].as_str().unwrap_or_default().to_string(),
            data["fields"]["System.IterationPath"].as_str().unwrap_or_default().to_string(),
        ))
    }

    /// The project a work item is in (`System.TeamProject`), read at the
    /// organization level so the caller needs no project to ask. Read only.
    pub async fn work_item_project(
        &self,
        organization: &str,
        wi_id: i32,
    ) -> Result<String, AdoError> {
        let url = format!(
            "{}/{}/_apis/wit/workitems/{}?fields=System.TeamProject&api-version=7.1",
            self.base_url,
            percent_encode_segment(organization),
            wi_id
        );
        let data = self.get_json(url).await?;
        match data["fields"]["System.TeamProject"].as_str() {
            Some(p) if !p.is_empty() => Ok(p.to_string()),
            _ => Err(AdoError::NotFound),
        }
    }

    pub async fn get_projects(&self, organization: &str) -> Result<Vec<Project>, AdoError> {
        let url = format!(
            "{}/{}/_apis/projects?api-version=7.1&$top=500",
            self.base_url, percent_encode_segment(organization)
        );
        let body = self.get_json(url).await?;
        let projects = body["value"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect();
        Ok(projects)
    }
}

/// RFC 3986 percent-encoding for the wiki page `path` query value: keeps
/// `/` unescaped (wiki paths are slash-separated segments) plus ALPHA /
/// DIGIT / `-._~`; escapes everything else (notably spaces).
/// Percent-encode ONE path segment - an org or project name.
///
/// Unlike `percent_encode_path`, `/` is escaped: a project name is a
/// single segment, so a slash inside it must not read as a separator.
/// These were interpolated raw until the 2026-08 audit (R-6), while the
/// board screen encoded the same value - so a project named "50% Done"
/// (a percent sign is legal in ADO project names and is not restricted in
/// the UI) went out as an invalid escape sequence.
/// Normalise whatever the caller has into a wiki PAGE path.
///
/// Azure DevOps keeps two path namespaces for the same page and this
/// endpoint accepts only one. `WikiPage.path` is the page path
/// (`/Auth Flow`); `gitItemPath` is the backing file (`/Auth-Flow.md`) -
/// and wiki SEARCH results report the file form, which is what
/// `search_wiki` surfaces. Feeding a search hit straight back in therefore
/// asked for a page whose name ends in ".md" (2026-08 audit, R-2).
///
/// Two conversions, both harmless on an already-correct page path:
///  - drop a trailing `.md`;
///  - add the leading `/` this parameter's own samples always carry.
///
/// What this deliberately does NOT do is turn hyphens back into spaces.
/// ADO writes spaces as hyphens in the file name, so "Auth-Flow.md" read
/// as a page name could be "Auth Flow" OR one genuinely named "Auth-Flow",
/// and guessing here would break every page whose title really contains a
/// hyphen. `unfile_wiki_path` does that reading, and `get_wiki_page` only
/// reaches for it after this spelling has 404ed - so a path that resolves
/// is never silently swapped for a different page.
pub(crate) fn wiki_page_path(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_ext = trimmed.strip_suffix(".md").unwrap_or(trimmed);
    if without_ext.is_empty() {
        return "/".to_string();
    }
    if without_ext.starts_with('/') {
        without_ext.to_string()
    } else {
        format!("/{without_ext}")
    }
}

/// Where a pasted wiki URL points.
pub(crate) enum WikiUrlTarget {
    /// `/_wiki/wikis/{wiki}/{id}/{slug}` - the id route, which is exact.
    Id { wiki: String, id: String },
    /// `/_wiki/wikis/{wiki}?pagePath=...` - no id, an explicit page path.
    Path { wiki: String, path: String },
}

/// Recognise the URL a person copies out of the browser, and nothing else.
///
/// Returns None for anything that is not an http(s) wiki URL, so an
/// ordinary page path falls through to the path handling untouched. A URL
/// naming a wiki but no page is also None: there is no page to fetch, and
/// inventing one would be worse than the caller's own error.
pub(crate) fn parse_wiki_url(raw: &str) -> Option<WikiUrlTarget> {
    let raw = raw.trim();
    if !raw.starts_with("http://") && !raw.starts_with("https://") {
        return None;
    }
    let (before_query, query) = match raw.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (raw, None),
    };
    let mut segments = before_query
        .split("/_wiki/wikis/")
        .nth(1)?
        .split('/')
        .filter(|s| !s.is_empty());
    let wiki = percent_decode(segments.next()?);

    // `pagePath` wins when present: it is an explicit page path, so there
    // is no id to prefer over it.
    if let Some(page) = query.and_then(|q| query_value(q, "pagePath")) {
        if !page.trim().is_empty() {
            return Some(WikiUrlTarget::Path { wiki, path: page });
        }
    }

    // The segment after the wiki is the page id. Digits only: the slug that
    // follows it is a title, and treating that as an id would ask the API
    // for a page that cannot exist.
    let id = segments.next()?;
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(WikiUrlTarget::Id { wiki, id: id.to_string() })
}

/// The organization and project a wiki page URL belongs to - the two path
/// segments before `/_wiki/` - percent-decoded. None when the URL has no
/// `/_wiki/` or fewer than two segments before it.
pub fn wiki_url_org_project(raw: &str) -> Option<(String, String)> {
    let raw = raw.trim();
    if !raw.starts_with("http://") && !raw.starts_with("https://") {
        return None;
    }
    let before = raw.split("/_wiki/").next()?;
    let mut segs: Vec<&str> = before.splitn(4, '/').nth(3)?.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() < 2 {
        return None;
    }
    let project = percent_decode(segs.pop()?);
    let org = percent_decode(segs.pop()?);
    Some((org, project))
}

/// Read a FILE-namespace path back as a PAGE path.
///
/// ADO spells a page path as a file name by writing each space as `-` and
/// each real hyphen as `%2D`. That mapping IS reversible while the escapes
/// survive, which is the form `search_wiki` returns - the ambiguity only
/// appears once `%2D` has been decoded to a bare hyphen. So this is applied
/// to the caller's untouched input, and only as a second attempt.
///
/// None when nothing would change: a retry identical to the first request
/// would just ask the same question twice.
pub(crate) fn unfile_wiki_path(raw: &str) -> Option<String> {
    let base = wiki_page_path(raw);
    let bytes = base.as_bytes();
    let mut out = String::with_capacity(base.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 3 <= bytes.len() && bytes[i + 1..i + 3].eq_ignore_ascii_case(b"2d") {
            out.push('-');
            i += 3;
        } else if bytes[i] == b'-' {
            out.push(' ');
            i += 1;
        } else {
            // Multi-byte UTF-8 passes through whole.
            let ch = base[i..].chars().next()?;
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    (out != base).then_some(out)
}

/// Percent-decoding for URL pieces. `+` is left alone: it is literal in a
/// path, and a page title may legitimately contain one.
pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 3 <= bytes.len() {
            // Bytes, not str slices: `%` before a multi-byte character must not split it.
            let pair = &bytes[i + 1..i + 3];
            let hex = if pair.iter().all(u8::is_ascii_hexdigit) {
                std::str::from_utf8(pair).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
            } else {
                None
            };
            if let Some(byte) = hex {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_value(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        k.eq_ignore_ascii_case(key).then(|| percent_decode(v))
    })
}

/// The fields a full test case is read with.
fn full_case_fields(module_ref: Option<&str>, preconditions_ref: Option<&str>) -> String {
    [
        "System.Id",
        "System.Title",
        "System.Tags",
        "Microsoft.VSTS.TCM.AutomationStatus",
        "Microsoft.VSTS.TCM.Steps",
        "Microsoft.VSTS.Common.Priority",
    ]
    .into_iter()
    .chain(module_ref)
    .chain(preconditions_ref)
    .collect::<Vec<_>>()
    .join(",")
}

/// One row of a work items read as a full test case.
fn case_from_row(w: &serde_json::Value, module_ref: Option<&str>, preconditions_ref: Option<&str>) -> TestCaseFull {
    let f = &w["fields"];
    let str_of = |key: &str| f[key].as_str().unwrap_or_default().to_string();
    let steps_xml = str_of("Microsoft.VSTS.TCM.Steps");
    // Both readings from one parse of the field.
    let (steps, legacy) = crate::steps_xml::parse_steps_readings(&steps_xml);
    let preconditions_stored =
        preconditions_ref.map(|p| super::StoredText { value: str_of(p), markdown: stores_markdown(w, p) });
    let (preconditions, preconditions_legacy) = prereq_readings(preconditions_stored.as_ref());
    TestCaseFull {
        id: w["id"].as_i64().unwrap_or_default() as i32,
        title: str_of("System.Title"),
        tags: str_of("System.Tags"),
        automation_status: {
            let s = str_of("Microsoft.VSTS.TCM.AutomationStatus");
            if s.is_empty() { "Not Automated".to_string() } else { s }
        },
        priority: parse_priority(&f["Microsoft.VSTS.Common.Priority"]),
        steps_legacy: (legacy != steps).then_some(legacy),
        steps,
        step_ids: crate::steps_xml::parse_step_ids(&steps_xml),
        steps_xml,
        module_value: module_ref.map(str_of).unwrap_or_default(),
        preconditions,
        preconditions_legacy,
        preconditions_stored,
        attachments_read: false,
    }
}

pub(crate) fn percent_encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub(crate) fn percent_encode_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A date-time for a WIQL literal, from `YYYY-MM-DDTHH:MM:SS` optionally
/// followed by `Z` or `.fff…Z` (what `Date.toISOString()` produces). Anything
/// else is refused, never repaired: the value is interpolated into WIQL.
pub fn wiql_datetime(s: &str) -> Option<String> {
    let s = s.trim();
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let shape = b"dddd-dd-ddTdd:dd:dd";
    for (c, want) in b[..19].iter().zip(shape) {
        let ok = if *want == b'd' { c.is_ascii_digit() } else { c == want };
        if !ok {
            return None;
        }
    }
    let rest = &s[19..];
    let tail_ok = match rest {
        "" | "Z" => true,
        r => {
            r.len() > 2
                && r.starts_with('.')
                && r.ends_with('Z')
                && r[1..r.len() - 1].bytes().all(|c| c.is_ascii_digit())
        }
    };
    tail_ok.then(|| format!("{}Z", &s[..19]))
}

/// The link query behind upload reconciliation: Test Cases the PBI is
/// Tested By, created at or after `since`. `None` when `since` is not a
/// date-time. Titles are filtered after the fetch - an `IN` list of 200
/// full titles can outgrow WIQL's query-length limit.
pub fn created_since_wiql(pbi_id: i32, since: &str) -> Option<String> {
    let at = wiql_datetime(since)?;
    Some(format!(
        "SELECT [System.Id] FROM WorkItemLinks \
         WHERE [Source].[System.Id] = {pbi_id} \
         AND [System.Links.LinkType] = 'Microsoft.VSTS.Common.TestedBy-Forward' \
         AND [Target].[System.WorkItemType] = 'Test Case' \
         AND [Target].[System.CreatedDate] >= '{at}' \
         MODE (MustContain)"
    ))
}

/// The PATCH op(s) that write System.Tags on an EXISTING work item.
///
/// Azure DevOps treats the `add` op on this ONE field as a merge: the
/// listed tags are appended and omitted ones stay put, so an update that
/// dropped a tag silently kept it - both from an import file and from the
/// editor's clear. Removal needs `replace`, but JSON Patch only replaces
/// a path that exists, so the right op depends on what the work item
/// currently holds:
/// - had tags: one `replace` sets the exact final list (`""` clears);
///   skipped entirely when nothing changed.
/// - had none: there is nothing to remove - a plain `add` creates the
///   field, and an empty desired list needs no op at all.
/// - unknown (the caller could not read the current value): `add` then
///   `replace` in the same document - the add guarantees the path exists,
///   the replace makes the value exact. Only for a non-empty desired
///   list: a blind clear could fail the WHOLE patch on a tagless item,
///   and losing the title/steps update over tags that may not even exist
///   is the worse trade.
pub fn tags_write_ops(desired: &str, original: Option<&str>) -> Vec<serde_json::Value> {
    let desired = desired.trim();
    let op = |kind: &str| serde_json::json!({"op": kind, "path": "/fields/System.Tags", "value": desired});
    match original.map(str::trim) {
        Some(orig) if orig == desired => vec![],
        Some(orig) if !orig.is_empty() => vec![op("replace")],
        Some(_) if desired.is_empty() => vec![],
        Some(_) => vec![op("add")],
        None if desired.is_empty() => vec![],
        None => vec![op("add"), op("replace")],
    }
}

/// The Steps XML to write, or `None` to leave the field out of the patch.
///
/// The problem this solves: `steps` on a loaded case is a LOSSY read.
/// `parse_steps_xml` keeps a step's lines, bold and italic but nothing
/// else, so a step whose action is `<b>Click Save</b><img src="...">` comes
/// back as `**Click Save**`. Rebuilding the field from that and PATCHing it
/// - which is what every save used to do, unconditionally - deleted the
/// screenshot from Azure DevOps. Editing only the TITLE was enough to do
/// it, and the save reported success.
///
/// The comparison is deliberately PARSED against PARSED
/// (`steps_unchanged`). A case the user did not touch parses to exactly
/// what it parsed to when it was loaded - or, for a copy saved before steps
/// kept their lines, to what the old one-line reader made of it - so it
/// compares equal and the field is omitted (or only its step types are
/// repaired). A real edit is MERGED into the original (`merge_steps_xml`):
/// only the steps that changed are rewritten, every other step keeps its
/// markup and id, and Shared Steps references are kept.
///
/// Without a baseline (an imported create, or an update whose current XML
/// could not be read) the field is built from the steps.
///
/// A shared step whose reference could not be read, with no original node
/// to keep in its place, is refused: `ref="0"` names no work item.
/// The step ids an UPDATE leaves in the Steps field, in document order: those of
/// the XML `steps_patch` writes, else of the original when nothing is
/// written. Empty when neither exists (a refused write with no baseline).
pub fn final_step_ids(steps: &[crate::steps_xml::Step], original_xml: Option<&str>) -> Vec<String> {
    match steps_patch(steps, original_xml) {
        Some(xml) => crate::steps_xml::parse_step_ids(&xml),
        None => original_xml.map(crate::steps_xml::parse_step_ids).unwrap_or_default(),
    }
}

fn steps_patch(steps: &[crate::steps_xml::Step], original_xml: Option<&str>) -> Option<String> {
    // build_steps_xml(&[]) emits a single blank placeholder step, so writing
    // it would replace a real step list with one empty row. Nothing upstream
    // should send an empty list - is_valid rejects it - but the cost of
    // being wrong here is unrecoverable, so refuse rather than wipe.
    if steps.is_empty() {
        crate::applog::warn("refused to write an empty step list over an existing test case");
        return None;
    }
    if let Some(xml) = original_xml {
        if crate::steps_xml::steps_unchanged(xml, steps) {
            // Same text: leave the markup alone. But a step whose stored
            // TYPE is wrong for its Expected Result (every step this app
            // wrote before 1.25.1 was an ActionStep) is repaired in place -
            // only the attribute changes, so nothing Azure DevOps holds is
            // lost - and a case with every type already right writes nothing.
            return crate::steps_xml::retype_steps_xml(xml, steps);
        }
    }
    // A real edit: merge it in. With no original (or an empty or unreadable
    // one) merge_steps_xml is the build.
    let merged = crate::steps_xml::merge_steps_xml(original_xml.unwrap_or(""), steps);
    if merged.is_none() {
        crate::applog::warn(
            "left the steps unchanged: a shared step's reference could not be read, and writing it would point at no work item",
        );
    }
    merged
}

/// The prerequisites value an update writes, or `None` to leave the field
/// out. The blank policy is the caller's, decided before this.
///
/// With the field as Azure DevOps holds it (`original`), an unedited value
/// is left out: for an HTML field, one `case_markdown::unchanged` accepts -
/// the field read as Markdown, or the text TCM read before Markdown, which
/// every older draft and export holds; for a field stored as Markdown, the
/// same text. That keeps a title-only save from rewriting the field, and an
/// old one-line draft from flattening a list someone formatted in Azure
/// DevOps. Otherwise the value is the Markdown as HTML - or as-is, for a
/// Markdown field - and a blank empties the field.
///
/// The value goes through `prereq_md_to_html`, which escapes text, so a
/// typed `<` or `&` ("value < 10", "Tom & Jerry") reaches Azure DevOps as
/// text, never as broken markup.
///
/// A field is Markdown only when the work item said so (`stores_markdown`).
/// When it says nothing - `multilineFieldsFormat` absent from the read, or
/// no baseline at all - the field is written as HTML, which is what every
/// field held before the Markdown switch existed and what a field nobody
/// converted still holds. Writing HTML into a field someone converted would
/// show its markup as text; guessing Markdown for an unconverted one would
/// show `**` the same way, on every field in every org. The first is the
/// rarer case, so it is the one taken.
pub fn prereq_patch(new_md: &str, original: Option<&super::StoredText>) -> Option<String> {
    let text = new_md.trim();
    let markdown = original.is_some_and(|o| o.markdown);
    if let Some(o) = original {
        let same = if o.markdown {
            text == o.value.trim()
        } else {
            crate::case_markdown::unchanged(text, &o.value, crate::case_markdown::Field::Prereq)
        };
        if same {
            return None;
        }
    }
    Some(if text.is_empty() {
        String::new()
    } else if markdown {
        text.to_string()
    } else {
        crate::case_markdown::prereq_md_to_html(text)
    })
}

/// The prerequisites as TCM shows them, and the old reading when it
/// differs (see `TestCaseFull::preconditions_legacy`). A field stored as
/// Markdown is read as-is and has no old reading worth keeping.
fn prereq_readings(stored: Option<&super::StoredText>) -> (String, Option<String>) {
    match stored {
        None => (String::new(), None),
        Some(s) if s.markdown => (s.value.clone(), None),
        Some(s) => {
            let md = crate::case_markdown::prereq_html_to_md(&s.value);
            let old = crate::case_markdown::legacy_text(&s.value, crate::case_markdown::Field::Prereq);
            let old = (old != md).then_some(old);
            (md, old)
        }
    }
}

/// Whether the work item `w` (an item of a GET response) stores `field` as
/// Markdown. Azure DevOps reports that per item, under
/// `multilineFieldsFormat`, keyed by reference name; a field it does not
/// name is HTML. Both the key and "Markdown" are matched ignoring case.
///
/// Only the STRING "markdown" counts. The REST API sends the format as a
/// name; a number (the extension SDK's `LargeTextCustomHtmlFormat` enum),
/// `null` or anything else is not a name this reader can trust, so it reads
/// as HTML - the format the field had before Markdown existed (see
/// `prereq_patch`).
fn stores_markdown(w: &serde_json::Value, field: &str) -> bool {
    w["multilineFieldsFormat"].as_object().is_some_and(|formats| {
        formats.iter().any(|(k, v)| {
            k.eq_ignore_ascii_case(field) && v.as_str().is_some_and(|f| f.eq_ignore_ascii_case("markdown"))
        })
    })
}

/// A row of a historical read, ready for [`case_from_row`]. It is not known
/// that such a read reports `multilineFieldsFormat`, so prerequisites it
/// names no format for, holding no HTML tag or entity, are taken as Markdown:
/// read as HTML they would never match the same field read today.
fn naming_old_format(w: &serde_json::Value, preconditions_ref: Option<&str>) -> serde_json::Value {
    let mut row = w.clone();
    let Some(field) = preconditions_ref else { return row };
    let named = w["multilineFieldsFormat"]
        .as_object()
        .is_some_and(|formats| formats.keys().any(|k| k.eq_ignore_ascii_case(field)));
    let value = w["fields"][field].as_str().unwrap_or_default();
    if !named && !holds_html_tag(value) && !holds_html_entity(value) {
        row["multilineFieldsFormat"][field] = serde_json::json!("markdown");
    }
    row
}

/// `<name>`, `</name>` or `<name ...>`: not a lone `<`, nor a `<https://...>` link.
fn holds_html_tag(text: &str) -> bool {
    text.split('<').skip(1).any(|after| {
        let name = after.strip_prefix('/').unwrap_or(after);
        let rest = name.trim_start_matches(|c: char| c.is_ascii_alphanumeric());
        name.starts_with(|c: char| c.is_ascii_alphabetic())
            && rest.starts_with(|c: char| c == '>' || c == '/' || c.is_whitespace())
            && rest.contains('>')
    })
}

/// `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&nbsp;` or a numeric `&#39;`: not a bare `&`.
fn holds_html_entity(text: &str) -> bool {
    text.split('&').skip(1).any(|after| {
        let Some((name, _)) = after.split_once(';') else { return false };
        let digits = |d: &str, radix: u32| !d.is_empty() && d.chars().all(|c| c.is_digit(radix));
        match name.strip_prefix('#') {
            Some(number) => match number.strip_prefix(['x', 'X']) {
                Some(hex) => digits(hex, 16),
                None => digits(number, 10),
            },
            None => matches!(name, "amp" | "lt" | "gt" | "quot" | "nbsp"),
        }
    })
}

/// Whether a PATCH refusal is the `test /rev` guard failing: 412, or a 400
/// whose body names the test operation. Any other 400 is a rule refusal.
pub fn is_failed_rev_test(status: u16, body: &str) -> bool {
    status == 412 || (status == 400 && body.to_lowercase().contains("test operation"))
}
