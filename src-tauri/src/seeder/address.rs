//! Where an environment's PMS seeder answers. Blank means "the same site,
//! under PMS's own path"; a configured address must be https, or a local
//! http one (a seeder run on this machine).

const REFUSED: &str =
    "The PMS seeder address must start with https://, or be a local http://127.0.0.1 or http://localhost address.";
const NO_HOST: &str = "Set the environment's start address first.";

/// The seeder's base address, without a trailing slash.
pub fn pms_base(start_url: &str, configured: &str) -> Result<String, String> {
    let configured = configured.trim();
    if configured.is_empty() {
        let host = host_of(start_url.trim()).ok_or_else(|| NO_HOST.to_string())?;
        return Ok(format!("https://{host}/hr/pmsv10/seeder"));
    }
    let ok = configured.strip_prefix("https://").is_some_and(|rest| !authority(rest).is_empty())
        || ["http://127.0.0.1", "http://localhost"].iter().any(|p| is_local(configured, p));
    if !ok {
        return Err(REFUSED.to_string());
    }
    Ok(configured.trim_end_matches('/').to_string())
}

/// `prefix` followed by a port (`:digits`) and then a path or nothing: so
/// `http://127.0.0.1.evil.dev` and `http://localhost@evil.dev` do not pass.
fn is_local(address: &str, prefix: &str) -> bool {
    let Some(rest) = address.strip_prefix(prefix) else { return false };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let port = &rest[..end];
    match port.strip_prefix(':') {
        Some(digits) => !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()),
        None => port.is_empty(),
    }
}

fn authority(rest: &str) -> &str {
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    &rest[..end]
}

/// The host (and port, if any) of an http(s) address, without credentials.
fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let auth = authority(rest);
    let auth = auth.rsplit('@').next().unwrap_or(auth);
    (!auth.is_empty()).then(|| auth.to_string())
}
