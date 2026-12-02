//! HTTP client for the PMS seeder. Carries the signed-in site's cookie and
//! the seeder key; neither is ever logged or shown.

use super::errors::{SeederError, NET_OTHER, NET_TIMEOUT, NET_UNREACHABLE};
use super::types::{CycleList, CycleSummary, DeleteReport, Health};
use crate::applog;
use reqwest::{redirect, StatusCode};
use serde::de::DeserializeOwned;
use std::time::Duration;

#[allow(async_fn_in_trait)]
pub trait SeederApi {
    async fn health(&self) -> Result<Health, SeederError>;
    async fn list_cycles(&self, name_prefix: &str) -> Result<Vec<CycleSummary>, SeederError>;
    async fn delete_cycle(&self, cycle_id: i64, dry_run: bool) -> Result<DeleteReport, SeederError>;
}

pub struct HttpSeeder {
    base: String,
    cookie_header: String,
    key: String,
    http: reqwest::Client,
}

impl std::fmt::Debug for HttpSeeder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpSeeder").finish_non_exhaustive()
    }
}

impl HttpSeeder {
    pub fn new(base: String, cookie_header: String, key: String) -> Self {
        let http = reqwest::Client::builder()
            .redirect(redirect::Policy::none())
            .timeout(Duration::from_secs(60))
            .build()
            .expect("reqwest client");
        Self { base, cookie_header, key, http }
    }

    /// One call: send, log verb/path/status, map failures. `missing` is what
    /// a 404 means for this call.
    async fn call<T: DeserializeOwned>(
        &self,
        post: bool,
        path: &str,
        log_path: &str,
        query: &[(&str, String)],
        missing: SeederError,
    ) -> Result<T, SeederError> {
        let mut url = format!("{}{}", self.base, path);
        for (i, (k, v)) in query.iter().enumerate() {
            url.push(if i == 0 { '?' } else { '&' });
            url.push_str(&format!("{k}={}", urlencoding::encode(v)));
        }
        let req = if post { self.http.post(&url) } else { self.http.get(&url) };
        let verb = if post { "POST" } else { "GET" };
        let resp = req
            .header("Cookie", &self.cookie_header)
            .header("X-Seeder-Key", &self.key)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| {
                // The raw error carries the address, so the log gets only its
                // kind; the user gets the classified sentence.
                let (kind, sentence) = if e.is_timeout() {
                    ("timeout", NET_TIMEOUT)
                } else if e.is_connect() {
                    ("connect", NET_UNREACHABLE)
                } else {
                    ("other", NET_OTHER)
                };
                applog::warn(format!("PMS seeder {verb} {log_path}: transport error ({kind})"));
                SeederError::Network(sentence.to_string())
            })?;
        let status = resp.status();
        applog::info(format!("PMS seeder {verb} {log_path}: {}", status.as_u16()));
        let is_json = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("json"));
        let body = match resp.text().await {
            Ok(b) => b,
            Err(_) => {
                applog::warn(format!("PMS seeder {verb} {log_path}: body read failed"));
                return Err(SeederError::Network(NET_OTHER.to_string()));
            }
        };
        let problem = || serde_json::from_str::<serde_json::Value>(&body).ok();

        match status {
            s if s.is_success() => {
                if !is_json {
                    return Err(SeederError::NotSwitchedOn);
                }
                serde_json::from_str(&body).map_err(|_| SeederError::NotSwitchedOn)
            }
            s if s.is_redirection() => Err(SeederError::Session),
            StatusCode::UNAUTHORIZED => {
                let key_title = problem()
                    .and_then(|v| v["title"].as_str().map(str::to_owned))
                    .is_some_and(|t| t.contains("X-Seeder-Key"));
                Err(if key_title { SeederError::Key } else { SeederError::Session })
            }
            StatusCode::NOT_FOUND => Err(missing),
            _ => {
                let said = problem().and_then(|v| {
                    v["detail"]
                        .as_str()
                        .filter(|d| !d.is_empty())
                        .or_else(|| v["title"].as_str())
                        .map(str::to_owned)
                });
                Err(SeederError::Refused(
                    said.unwrap_or_else(|| format!("The PMS seeder answered {}.", status.as_u16())),
                ))
            }
        }
    }
}

impl SeederApi for HttpSeeder {
    async fn health(&self) -> Result<Health, SeederError> {
        self.call(false, "/health", "/health", &[], SeederError::NotSwitchedOn).await
    }

    async fn list_cycles(&self, name_prefix: &str) -> Result<Vec<CycleSummary>, SeederError> {
        let list: CycleList = self
            .call(
                false,
                "/cycles",
                "/cycles",
                &[("namePrefix", name_prefix.to_string())],
                SeederError::NotSwitchedOn,
            )
            .await?;
        Ok(list.cycles)
    }

    async fn delete_cycle(&self, cycle_id: i64, dry_run: bool) -> Result<DeleteReport, SeederError> {
        self.call(
            true,
            &format!("/cycles/{cycle_id}/delete"),
            "/cycles/{id}/delete",
            &[("dryRun", dry_run.to_string())],
            SeederError::NotFound,
        )
        .await
    }
}
