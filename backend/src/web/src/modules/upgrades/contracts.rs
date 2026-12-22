use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
pub struct UpgradeOverview {
    /// Tag of the newest Rose release, once known.
    pub latest: Option<String>,
    pub checked_at: Option<i64>,
    /// Why the last check failed.
    pub check_error: Option<String>,
    pub machines: Vec<MachineUpgrade>,
}

#[derive(Debug, Serialize)]
pub struct MachineUpgrade {
    pub machine_id: String,
    /// Whether the agent acts on upgrade requests; older ones ignore them.
    pub supported: bool,
    pub outdated: bool,
    /// The machine's last upgrade since the panel started.
    pub job: Option<JobView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running,
    Done,
    /// Tried and failed; the machine keeps its old release unless `reason` is a timeout.
    Failed,
    /// Never started; the machine is unchanged.
    Skipped,
}

impl JobState {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Running)
    }
}

/// Why a job failed or was skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Offline,
    Unsupported,
    /// Already runs this release or a newer one.
    Current,
    /// An earlier machine of the same rollout failed.
    Stopped,
    /// The agent never confirmed the request.
    NoAnswer,
    /// The agent confirmed the request but never reported an outcome.
    Timeout,
    /// The host reported it; see `error`.
    Host,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobView {
    pub state: JobState,
    pub version: String,
    pub reason: Option<Reason>,
    pub error: Option<String>,
    pub at: i64,
}

#[derive(Debug, Deserialize)]
pub struct StartReq {
    pub machine_ids: Vec<String>,
}
