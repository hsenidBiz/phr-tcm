//! The skill tools and `/skills/` routes are offered only to a connector started inside a switched-on skill
//! folder. The listener decides from the request's folder header: outside, a skill route is refused with the
//! skill-folder sentence and the `/tools` answer says the skill tools are off for that reason.

use super::*;
use crate::skill_folders::NOT_A_SKILL_FOLDER;

/// A `/skills/` route answered with the skill-folder sentence when the skill tools are offered but the
/// caller is not in a skill folder. While they are not offered at all, Experimental's own sentence answers.
pub fn skill_folder_guard_for(path: &str, offered: bool, here: bool) -> Option<(u16, String)> {
    if offered && !here && path.starts_with("/skills/") {
        Some((404, NOT_A_SKILL_FOLDER.to_string()))
    } else {
        None
    }
}

/// `GET /tools`'s answer for a caller outside a skill folder: Experimental is reported off and
/// `skill_folder_only` says why. Every other answer comes back unchanged.
pub fn fold_skill_folder(here: bool, method: &str, path: &str, answer: (u16, String)) -> (u16, String) {
    if here || method != "GET" || path != "/tools" || answer.0 != 200 {
        return answer;
    }
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&answer.1) else { return answer };
    if v["experimental"].as_bool() != Some(true) {
        return answer;
    }
    v["experimental"] = serde_json::Value::Bool(false);
    v["skill_folder_only"] = serde_json::Value::Bool(true);
    (200, v.to_string())
}

/// `route_timed` for a caller whose folder is, or is not, a switched-on skill folder (`here`).
#[allow(clippy::too_many_arguments)]
pub async fn route_in_folder(
    here: bool,
    caller: &crate::autorun::agents::Caller,
    ctx: &BridgeContext,
    client: Option<&crate::ado::AdoClient>,
    method: &str,
    target: &str,
    body: &str,
    version: &str,
) -> (u16, String) {
    let path = target.split_once('?').map(|(p, _)| p).unwrap_or(target);
    if let Some(refused) = skill_folder_guard_for(path, crate::experimental::tools_offered(), here) {
        return refused;
    }
    let answer = route_timed(caller, ctx, client, method, target, body, version).await;
    fold_skill_folder(here, method, path, answer)
}
