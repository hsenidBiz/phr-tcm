//! What the skill workspace's handlers share: the failure shape (a status and
//! a sentence), the sentence for a failed wiki call and today's date.

use crate::ado::AdoError;

pub(crate) type Failure = (u16, String);

pub(crate) fn fail(code: u16, msg: impl Into<String>) -> Failure {
    (code, msg.into())
}

/// A sentence for a failed wiki call. The raw error goes to the log, never to the person.
pub(crate) fn ado_text(e: &AdoError) -> Failure {
    match e {
        AdoError::NotFound => fail(404, "That wiki page, or the wiki, was not found, or its name cannot be used."),
        AdoError::Unauthorized => fail(401, "Azure DevOps did not accept the sign-in: sign in again."),
        AdoError::Forbidden => fail(403, "Your account is not allowed to read that wiki."),
        AdoError::RateLimited { .. } => fail(429, "Azure DevOps is limiting requests: try again in a minute."),
        AdoError::RepositoryUnavailable => fail(404, e.to_string()),
        AdoError::Network(sentence) => fail(502, sentence.clone()),
        AdoError::Http { status, body } => {
            crate::applog::warn(format!("skills: wiki read refused ({status}): {}", body.chars().take(200).collect::<String>()));
            fail(502, format!("Azure DevOps refused the request ({status}). See Settings, Logs."))
        }
    }
}

pub(crate) fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}
