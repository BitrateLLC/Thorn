//! Messages between the panel and an IDC agent.
//!
//! The agent opens a WebSocket to [`WS_PATH`] and proves who it is with [`AGENT_ID_HEADER`]
//! and an `Authorization: Bearer` token. Every frame is one JSON message.
//!
//! Work is handed out as jobs. The agent writes a job down before starting it and keeps its
//! outcome, so the panel may send the same job again after any interruption: it runs once.
//! The panel answers each outcome with [`PanelMessage::JobAck`]; until then the agent repeats
//! it on every connection.
//!
//! A [`PanelMessage::Ask`] is for someone waiting at a page: it is answered at once or not at
//! all, and nothing is kept of it.
//!
//! The panel and the agent are projects of their own, and each has a copy of this crate:
//! `backend/src/idc-protocol` in Thorn, `protocol` in Orris. Change both together,
//! `messages.json` included. They are not updated at the same moment, so new fields need a
//! default; [`PROTOCOL_VERSION`] goes up when the other side cannot do without the change.

mod cidr;

pub use cidr::Cidr;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::net::IpAddr;

pub const PROTOCOL_VERSION: u32 = 1;
pub const WS_PATH: &str = "/api/v1/idc/agent/ws";
/// Where the agent brings the screen of a machine; the id of the question follows.
pub const CONSOLE_PATH: &str = "/api/v1/idc/agent/console/";
pub const AGENT_ID_HEADER: &str = "x-thorn-agent-id";

/// What an agent can do beyond the first release. The panel only asks for what is named in
/// [`Hello::features`].
pub const LIMITS: &str = "limits";
pub const FIREWALL: &str = "firewall";
pub const BACKUPS: &str = "backups";
pub const RESCUE: &str = "rescue";
pub const MIGRATE: &str = "migrate";
pub const CONTAINERS: &str = "containers";
pub const UPGRADE: &str = "upgrade";
pub const DISKS: &str = "disks";
/// [`Network::private`].
pub const PRIVATE: &str = "private";
/// Says how far a job is, and [`PanelMessage::CancelJob`].
pub const TASKS: &str = "tasks";
/// [`Question::Compare`].
pub const COMPARE: &str = "compare";
/// Machines that were there before, and what is left of those that are gone:
/// [`Question::Machines`], [`Question::Backups`], [`Action::Adopt`], [`Action::ClearBackups`].
pub const ADOPT: &str = "adopt";
/// [`Action::BuildTemplate`] and [`Action::DeleteTemplate`].
pub const TEMPLATES: &str = "templates";
/// Backups that hold the data disks as well.
pub const FULL_BACKUPS: &str = "full_backups";
/// [`Action::SetHa`]; only if the agent may do that.
pub const HA: &str = "ha";

// ---- Panel to agent ----

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PanelMessage {
    Job(Box<Job>),
    /// The outcome of this job is stored; the agent need not repeat it.
    JobAck {
        id: String,
    },
    /// Nobody wants this job any more. One that has not begun does not begin; a backup or a
    /// move that is under way stops. The outcome is then [`ErrorCode::Cancelled`]. Others go on.
    CancelJob {
        id: String,
    },
    Ask(Ask),
    /// Replace the agent by this release, such as `v0.2.0`. Only for an agent that names
    /// [`UPGRADE`] among its features.
    Upgrade {
        version: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    /// Letters and digits; whoever knows the id of a console can use it.
    pub id: String,
    /// Empty, as `vmid` is 0, if it is about the whole cluster.
    pub instance: String,
    pub vmid: u32,
    pub question: Question,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Question {
    /// How busy the machine was.
    Metrics { span: Span },
    /// The screen: the agent opens another WebSocket to [`CONSOLE_PATH`], proves who it is
    /// as on the first one, and passes the VNC connection through in binary frames.
    Console,
    /// Whether the machine is as it should be. Changes nothing.
    Compare(Box<Wanted>),
    /// All machines of the cluster, those of others included. About the whole cluster.
    Machines,
    /// All backups the agent ever made. About the whole cluster.
    Backups,
}

/// How a machine should be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wanted {
    pub cores: u32,
    pub memory_mb: u32,
    pub disk_gb: u32,
    pub network: Network,
    pub limits: Limits,
    pub firewall: Firewall,
    pub disks: Vec<DataDisk>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Span {
    Hour,
    Day,
    Week,
    Month,
}

/// One piece of work on one instance. Jobs of an instance run in the order they arrive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    /// Unique; letters, digits and `-`, at most 64 of them.
    pub id: String,
    /// The panel's id of the instance, which the agent also notes on the virtual machine. It
    /// refuses to touch a machine that carries another id or none. For a template any id.
    pub instance: String,
    pub vmid: u32,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    Create(CreateSpec),
    /// Deletes the machine and its disks, then creates it anew under the same id. One with data
    /// disks keeps those and stays on its node.
    Reinstall(CreateSpec),
    /// Stops the machine if needed and deletes it with its disks.
    Destroy,

    Start,
    /// Asks the system to shut down, and cuts the power if it does not within a minute.
    Shutdown,
    /// Cuts the power.
    Stop,
    Reboot,
    /// Restarts without asking the system.
    Reset,

    /// Shuts the machine down and refuses to start it until `Unsuspend`.
    Suspend,
    Unsuspend,

    Resize(ResizeSpec),
    SetNetwork(Network),
    SetPassword {
        password: Secret,
    },

    ListSnapshots,
    CreateSnapshot {
        name: String,
        #[serde(default)]
        description: String,
    },
    RollbackSnapshot {
        name: String,
    },
    DeleteSnapshot {
        name: String,
    },

    /// How much of its node the machine may take.
    SetLimits(Limits),
    /// Replaces the rules the panel set before; those made by hand stay.
    SetFirewall(Firewall),

    CreateBackup {
        storage: String,
        /// Afterwards only so many are kept, the oldest go.
        #[serde(default)]
        keep: Option<u32>,
        /// With the data disks.
        #[serde(default)]
        data: bool,
    },
    /// Puts the disk back as it was; size, network and owner stay as they are. So do the data
    /// disks, but those the backup holds.
    RestoreBackup {
        id: String,
    },
    DeleteBackup {
        id: String,
    },

    /// Restarts the machine from this disc image instead of its disk.
    StartRescue {
        iso: String,
    },
    EndRescue,

    /// Adds an empty data disk on the storage of the main one. Does nothing if it is there.
    CreateDisk(DataDisk),
    /// Disks only grow.
    GrowDisk(DataDisk),
    /// Deletes a data disk and all that is on it. Not while the machine has snapshots.
    DeleteDisk {
        id: String,
    },

    /// Moves the machine to another node, without stopping it if that is possible.
    Migrate {
        node: String,
    },

    /// Lets Proxmox VE start the machine on another node if its own one fails, or no more.
    /// Needs a disk on a shared storage.
    SetHa {
        on: bool,
    },

    /// Takes on a machine that somebody made by hand, as it is. Further disks become data disks.
    Adopt {
        /// Whose it is so far, if it is one of the agent's that the panel does not know.
        #[serde(default)]
        from: Option<String>,
        /// Who logs in, unless the machine says so itself.
        #[serde(default)]
        username: Option<String>,
    },
    /// Deletes the backups of an instance that is gone.
    ClearBackups,

    /// Makes a template with the id `vmid` on the node the agent is on.
    BuildTemplate {
        /// One of [`Inventory::systems`], which is then also the name of the template. One of
        /// that name the agent made before goes.
        system: String,
        storage: String,
    },
    /// Deletes a template the agent made.
    DeleteTemplate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateSpec {
    /// Where the machine goes.
    pub node: String,
    /// Name of the template to copy. One on `node` is preferred.
    pub template: String,
    /// Where the disk goes; the template's storage if absent.
    #[serde(default)]
    pub storage: Option<String>,
    /// Host name of the machine.
    pub name: String,
    pub cores: u32,
    pub memory_mb: u32,
    pub disk_gb: u32,
    pub network: Network,
    #[serde(default)]
    pub login: Login,
    #[serde(default)]
    pub limits: Limits,
    #[serde(default)]
    pub firewall: Firewall,
    /// A container instead of a virtual machine; `template` is then the id of a
    /// [`File`] in [`Inventory::container_templates`], and `storage` is needed.
    #[serde(default)]
    pub container: bool,
}

/// A disk besides the one with the system. Backups leave it out unless told otherwise,
/// snapshots do not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataDisk {
    /// 1 to 14 letters and digits, and never used again. The system sees it as the serial
    /// number `thorn-<id>`.
    pub id: String,
    pub gb: u32,
}

/// What is absent is not limited.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    /// In cores; may be less than one.
    #[serde(default)]
    pub cpu: Option<f64>,
    /// Reads and as many writes a second. Not for containers, as `disk_mbps`.
    #[serde(default)]
    pub disk_iops: Option<u32>,
    /// MB a second, each way.
    #[serde(default)]
    pub disk_mbps: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Firewall {
    /// No mail to other servers (TCP port 25).
    #[serde(default)]
    pub block_smtp: bool,
    /// Lets nothing in but what a rule accepts.
    #[serde(default)]
    pub closed: bool,
    /// For what comes in; the first that fits decides.
    #[serde(default)]
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub accept: bool,
    pub proto: Proto,
    /// Such as `22`, `80,443` or `8000:8100`; any if absent. Only for TCP and UDP.
    #[serde(default)]
    pub ports: Option<String>,
    /// Any if absent.
    #[serde(default)]
    pub source: Option<Cidr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Proto {
    Any,
    Tcp,
    Udp,
    Icmp,
}

/// How the owner gets in, set up by cloud-init.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Login {
    /// The template's default user if absent.
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<Secret>,
    #[serde(default)]
    pub ssh_keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Network {
    pub bridge: String,
    #[serde(default)]
    pub vlan: Option<u16>,
    /// Speed limit in Mbit/s, each way.
    #[serde(default)]
    pub rate_mbps: Option<u32>,
    #[serde(default)]
    pub ipv4: Option<Address>,
    #[serde(default)]
    pub ipv6: Option<Address>,
    /// Further addresses the machine may use. It cannot send from any that is not listed.
    #[serde(default)]
    pub extra_ips: Vec<Cidr>,
    #[serde(default)]
    pub nameservers: Vec<IpAddr>,
    /// A second card, in the private network of the owner. Not for containers.
    #[serde(default)]
    pub private: Option<PrivateCard>,
}

/// What goes through this card does not count as traffic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrivateCard {
    pub bridge: String,
    /// Keeps the networks of different owners apart.
    pub vlan: u16,
    /// With the size of the network, such as `10.66.0.2/24`.
    pub address: Cidr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Address {
    /// The machine's own address with the size of its network, such as `192.0.2.10/24`.
    pub address: Cidr,
    #[serde(default)]
    pub gateway: Option<IpAddr>,
}

/// What is absent stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ResizeSpec {
    #[serde(default)]
    pub cores: Option<u32>,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    /// Disks only grow.
    #[serde(default)]
    pub disk_gb: Option<u32>,
}

/// A password; never shows up in logs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

// ---- Agent to panel ----

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentMessage {
    /// First message of every connection.
    Hello(Hello),
    JobUpdate {
        id: String,
        #[serde(flatten)]
        state: JobState,
    },
    /// What the cluster offers; sent after `Hello` and whenever it changes.
    Inventory(Inventory),
    Report(Report),
    Answer {
        id: String,
        outcome: Result<Reply, JobError>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reply {
    /// Oldest first.
    Metrics {
        points: Vec<Point>,
    },
    /// The screen is on its way; this is the VNC password.
    Console {
        password: Secret,
    },
    /// None if all is as it should be.
    Differences {
        differences: Vec<Difference>,
    },
    Machines {
        machines: Vec<FoundMachine>,
    },
    Backups {
        backups: Vec<FoundBackup>,
        /// Storages that did not answer.
        unseen: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    pub part: Part,
    /// In the words of Proxmox VE.
    pub wanted: String,
    pub found: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Cores,
    Memory,
    Disk,
    /// The card, or how the system is told to set it up.
    Network,
    /// What the machine may send from.
    Addresses,
    Private,
    Limits,
    Firewall,
    DataDisks,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoundMachine {
    pub vmid: u32,
    pub node: String,
    pub name: String,
    pub container: bool,
    pub running: bool,
    /// Whose it is; absent if it is none of the agent's.
    pub instance: Option<String>,
    /// The agent never finished it, so nobody had access to it.
    pub unfinished: bool,
    pub cores: u32,
    pub memory_mb: u32,
    pub disk_gb: u32,
    /// Where that disk is.
    #[serde(default)]
    pub storage: Option<String>,
    /// Sizes of the further ones.
    pub more_disks_gb: Vec<u32>,
    pub bridge: Option<String>,
    pub vlan: Option<u16>,
    /// As far as anybody knows: from cloud-init, or from the system itself.
    pub addresses: Vec<IpAddr>,
    /// Why it cannot be taken on.
    pub obstacle: Option<Obstacle>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Obstacle {
    /// Proxmox VE is working on it.
    Locked,
    NoDisk,
    NoCard,
    /// Nothing would keep the other cards to their addresses.
    ManyCards,
    /// More or other disks than can be data disks.
    Disks,
    /// Its root is that of the node.
    Privileged,
    /// It could not be looked at.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundBackup {
    pub instance: String,
    pub vmid: u32,
    pub backup: Backup,
}

/// Averages of a stretch of time; what is absent was not measured, as while it was off.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub at: i64,
    /// Share of its cores in use, 0 to 1.
    pub cpu: Option<f64>,
    pub memory_used: Option<f64>,
    /// Bytes a second, as all below.
    pub net_in: Option<f64>,
    pub net_out: Option<f64>,
    pub disk_read: Option<f64>,
    pub disk_write: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    pub agent_version: String,
    /// Absent while Proxmox VE does not answer.
    pub pve_version: Option<String>,
    /// Without the firewall of the data center, machines can use addresses of others.
    pub firewall_enabled: Option<bool>,
    /// Jobs the agent has taken on and not finished.
    pub unfinished_jobs: Vec<String>,
    #[serde(default)]
    pub features: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum JobState {
    Running {
        step: Step,
        /// How much of this step is done, where that is known.
        #[serde(default)]
        percent: Option<u8>,
    },
    Succeeded {
        result: JobResult,
    },
    Failed {
        error: JobError,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// Written down, waiting for its turn.
    Accepted,
    Working,
    Deleting,
    Cloning,
    Configuring,
    Starting,
    BackingUp,
    Restoring,
    Migrating,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct JobResult {
    /// The machine afterwards; absent once it is deleted.
    pub machine: Option<Machine>,
    /// Some changes only take effect after `Reboot`.
    #[serde(default)]
    pub reboot_required: bool,
    /// The work is done, but something needs a look.
    #[serde(default)]
    pub warning: Option<String>,
    /// For `ListSnapshots`.
    #[serde(default)]
    pub snapshots: Vec<Snapshot>,
    /// All of the instance, where the action changed them.
    #[serde(default)]
    pub backups: Option<Vec<Backup>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub node: String,
    pub running: bool,
    pub suspended: bool,
    pub cores: u32,
    pub memory_mb: u32,
    pub disk_gb: u32,
    pub mac: Option<String>,
    #[serde(default)]
    pub rescue: bool,
    /// Absent from an agent that does not know of [`DISKS`].
    #[serde(default)]
    pub disks: Option<Vec<DataDisk>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub name: String,
    pub description: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    pub id: String,
    pub created_at: i64,
    pub bytes: u64,
    /// It holds the data disks as well.
    #[serde(default)]
    pub data: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobError {
    pub code: ErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The job itself makes no sense.
    Invalid,
    /// This agent does not know the action; it needs an update.
    Unsupported,
    NotFound,
    AlreadyExists,
    /// Another machine has this vmid; the panel should pick a new one.
    IdTaken,
    /// The machine is not one of the panel's, or belongs to another instance.
    NotManaged,
    Suspended,
    /// Proxmox VE refused or failed; the message is its own.
    Pve,
    Timeout,
    /// By [`PanelMessage::CancelJob`].
    Cancelled,
    /// The agent itself is in trouble, for example out of disk space.
    Agent,
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for JobError {}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub templates: Vec<Template>,
    pub storages: Vec<Storage>,
    pub bridges: Vec<Bridge>,
    /// Where backups can go.
    #[serde(default)]
    pub backup_storages: Vec<Storage>,
    #[serde(default)]
    pub isos: Vec<File>,
    #[serde(default)]
    pub container_templates: Vec<File>,
    /// What templates the agent can make.
    #[serde(default)]
    pub systems: Vec<String>,
    /// The node the agent is on, where it makes them.
    #[serde(default)]
    pub home: Option<String>,
}

/// A file on a storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    /// With the storage, such as `local:iso/rescue.iso`.
    pub id: String,
    pub node: String,
    /// The same on every node.
    pub shared: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub name: String,
    pub node: String,
    pub vmid: u32,
    /// The smallest disk a machine made from it can have.
    pub disk_gb: u32,
    /// Where its disk is, and with it that of a copy for which no storage is named.
    #[serde(default)]
    pub storage: Option<String>,
    /// The agent made it, so it can delete it again.
    #[serde(default)]
    pub ours: bool,
}

/// A storage that can hold disks of virtual machines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Storage {
    pub name: String,
    pub node: String,
    pub kind: String,
    pub shared: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bridge {
    pub name: String,
    pub node: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub nodes: Vec<NodeUsage>,
    pub storages: Vec<StorageUsage>,
    pub instances: Vec<InstanceUsage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeUsage {
    pub name: String,
    pub online: bool,
    pub uptime_secs: u64,
    /// Share of all cores in use, 0 to 1.
    pub cpu: f64,
    pub cpus: u32,
    pub memory_used: u64,
    pub memory_total: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StorageUsage {
    pub name: String,
    pub node: String,
    pub used: u64,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstanceUsage {
    pub instance: String,
    pub vmid: u32,
    pub node: String,
    pub running: bool,
    pub suspended: bool,
    pub uptime_secs: u64,
    pub cpu: f64,
    pub memory_used: u64,
    /// Bytes received since the agent first saw the instance. Never goes back, also not when
    /// the machine restarts; only an agent that lost its files starts over from zero.
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    #[serde(default)]
    pub rescue: bool,
    /// How full its disks are, if the system in it says so.
    #[serde(default)]
    pub filesystems: Option<Vec<Filesystem>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filesystem {
    /// Where it is in the system, such as `/` or `C:\`.
    pub mount: String,
    pub used: u64,
    pub total: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_reads_as_documented() {
        let job: Job = serde_json::from_str(
            r#"{"id":"j1","instance":"i1","vmid":1001,"action":{"kind":"create","node":"pve1",
                "template":"debian-12","name":"web","cores":2,"memory_mb":2048,"disk_gb":20,
                "network":{"bridge":"vmbr0","ipv4":{"address":"192.0.2.10/24","gateway":"192.0.2.1"}},
                "login":{"password":"hunter2"}}}"#,
        )
        .unwrap();
        let Action::Create(spec) = &job.action else {
            panic!("{job:?}")
        };
        assert_eq!(
            spec.network.ipv4.as_ref().unwrap().address.to_string(),
            "192.0.2.10/24"
        );
        assert!(!format!("{job:?}").contains("hunter2"));
    }

    /// Every kind of message as it goes over the line; the other project checks the same file.
    #[test]
    fn messages_look_as_agreed() {
        fn check<T: Serialize + serde::de::DeserializeOwned>(messages: &serde_json::Value) {
            for message in messages.as_array().unwrap() {
                let read: T = serde_json::from_value(message.clone())
                    .unwrap_or_else(|e| panic!("{e}: {message}"));
                assert_eq!(serde_json::to_value(&read).unwrap(), *message);
            }
        }
        let agreed: serde_json::Value =
            serde_json::from_str(include_str!("../messages.json")).unwrap();
        check::<PanelMessage>(&agreed["panel"]);
        check::<AgentMessage>(&agreed["agent"]);
    }

    #[test]
    fn job_updates_are_flat() {
        let msg = AgentMessage::JobUpdate {
            id: "j1".into(),
            state: JobState::Running {
                step: Step::Cloning,
                percent: Some(40),
            },
        };
        assert_eq!(
            serde_json::to_value(&msg).unwrap(),
            serde_json::json!({ "type": "job_update", "id": "j1", "state": "running", "step": "cloning", "percent": 40 })
        );
    }
}
