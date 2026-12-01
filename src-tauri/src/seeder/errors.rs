//! What can go wrong talking to the PMS seeder, and the one sentence each
//! may show a user. No sentence names an address, key or cookie.

#[derive(Debug, Clone, PartialEq)]
pub enum SeederError {
    Session,
    Key,
    NotSwitchedOn,
    NotFound,
    /// The seeder refused: its problem `detail` (or title).
    Refused(String),
    /// A transport failure, already reduced to a user sentence by
    /// `ado::network_error`; the raw error went to the log at the call site.
    Network(String),
}

impl SeederError {
    pub fn sentence(&self) -> String {
        match self {
            SeederError::Session => {
                "The site's session is not signed in or has expired. Sign in again, then retry."
                    .to_string()
            }
            SeederError::Key => {
                "The PMS seeder refused the key. Set it again on the environment's Seeder card."
                    .to_string()
            }
            SeederError::NotSwitchedOn => {
                "The PMS seeder is not switched on for this site.".to_string()
            }
            SeederError::NotFound => "That cycle no longer exists.".to_string(),
            SeederError::Refused(d) => d.lines().next().unwrap_or("").chars().take(300).collect(),
            SeederError::Network(s) => s.clone(),
        }
    }
}

impl std::fmt::Display for SeederError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.sentence())
    }
}
