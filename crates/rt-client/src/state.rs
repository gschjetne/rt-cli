//! What the CLI remembers between invocations: the current review session per working
//! directory, and the agent binding each agent session holds in each review session.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::paths;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ClientState {
    /// Review session last opened or attached, by repository root or directory.
    #[serde(default)]
    pub current: BTreeMap<String, String>,
    #[serde(default)]
    pub bindings: Vec<BindingEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BindingEntry {
    pub session: String,
    /// The agent session (harness and reference) holding the binding, if known.
    pub agent: Option<String>,
    pub binding: String,
}

impl ClientState {
    pub fn load() -> Self {
        paths::read_own(&paths::client_state_file())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        // Which reviews this user works on, and their agent sessions: theirs to read.
        paths::write_private(
            &paths::client_state_file(),
            &serde_json::to_vec_pretty(self)?,
        )
    }

    pub fn binding(&self, session: &str, agent: Option<&str>) -> Option<&str> {
        self.bindings
            .iter()
            .rev()
            .find(|b| b.session == session && b.agent.as_deref() == agent)
            .map(|b| b.binding.as_str())
    }

    pub fn set_binding(&mut self, session: &str, agent: Option<&str>, binding: &str) {
        self.bindings
            .retain(|b| !(b.session == session && b.agent.as_deref() == agent));
        self.bindings.push(BindingEntry {
            session: session.to_owned(),
            agent: agent.map(str::to_owned),
            binding: binding.to_owned(),
        });
        // Keep the file small: the most recent bindings are the ones that matter.
        let excess = self.bindings.len().saturating_sub(200);
        self.bindings.drain(..excess);
    }
}

/// A login that waits for its person: `rt login`, run again, goes on with the same link.
#[derive(Debug, Serialize, Deserialize)]
pub struct PendingLogin {
    pub endpoint: String,
    pub verifier: String,
    /// Seconds since the epoch.
    pub started_at: u64,
}

impl PendingLogin {
    /// How long a link is picked up again.
    const LIFETIME_SECS: u64 = 60 * 60;

    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }

    /// The one pending for `endpoint`, unless it is too old.
    pub fn load(endpoint: &str) -> Option<Self> {
        let text = paths::read_own(&paths::pending_login_file())?;
        let pending: PendingLogin = serde_json::from_str(&text).ok()?;
        let age = Self::now().checked_sub(pending.started_at)?;
        (pending.endpoint == endpoint && age < Self::LIFETIME_SECS).then_some(pending)
    }

    pub fn save(endpoint: &str, verifier: &str) -> std::io::Result<()> {
        let pending = PendingLogin {
            endpoint: endpoint.to_owned(),
            verifier: verifier.to_owned(),
            started_at: Self::now(),
        };
        paths::write_private(
            &paths::pending_login_file(),
            &serde_json::to_vec_pretty(&pending)?,
        )
    }

    pub fn forget() {
        let _ = std::fs::remove_file(paths::pending_login_file());
    }
}
