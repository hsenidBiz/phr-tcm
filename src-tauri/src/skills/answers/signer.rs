//! The name an answer is signed with: the person's Azure DevOps display name.

pub const NO_NAME: &str = "Your Azure DevOps account has no display name to sign the answers with. Set one on your Azure DevOps profile, then try again.";

/// The display name on one line, or `None` when it is blank or an email address.
pub fn signer_name(display_name: &str) -> Option<String> {
    let cleaned: String = display_name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let name = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.contains('@') {
        None
    } else {
        Some(name)
    }
}
