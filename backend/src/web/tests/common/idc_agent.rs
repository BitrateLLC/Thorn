//! A stand-in for an IDC agent and the machines it looks after. It speaks the protocol as the
//! real one does (Orris, a project of its own); there is no Proxmox VE behind it.

use futures_util::{SinkExt, StreamExt};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use thorn_idc_protocol::*;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

#[derive(Clone)]
pub struct Vm {
    pub rescue: bool,
    pub backups: Vec<Backup>,
    /// Whose it is; none if someone made it by hand.
    pub instance: Option<String>,
    pub spec: CreateSpec,
    pub running: bool,
    pub suspended: bool,
    pub rx: u64,
    pub tx: u64,
    pub disks: Vec<DataDisk>,
    pub ha: bool,
    pub filesystems: Option<Vec<Filesystem>>,
    snapshots: Vec<Snapshot>,
}

/// What outlives the agent: the machines and its notes about jobs.
#[derive(Default)]
pub struct World {
    pub vms: BTreeMap<u32, Vm>,
    /// Jobs are taken on but not finished as long as this is set.
    pub hold: bool,
    /// The next machine is copied, but then this goes wrong.
    pub fail: Option<&'static str>,
    /// The panel wants this release.
    pub upgrade_to: Option<String>,
    /// What the agent says it is.
    pub version: Option<String>,
    /// Nodes that are down.
    pub down: Vec<String>,
    /// GB in use on `local-lvm` of each node.
    pub disk_used: u64,
    /// Every machine uses all of its cores.
    pub busy: bool,
    /// Machines that cannot be moved to another node.
    pub fixed: HashSet<u32>,
    /// An agent of the first release.
    pub old: bool,
    /// What is said of jobs that are not finished.
    pub progress: Option<(Step, Option<u8>)>,
    /// Backups of machines that are gone.
    pub left: Vec<FoundBackup>,
    /// Those the agent made, by id.
    pub made: BTreeMap<u32, String>,
    /// What there is to take on has this wrong with it.
    pub obstacle: Option<Obstacle>,
    waiting: Vec<Job>,
    known: HashSet<String>,
    /// Outcomes the panel has not acknowledged.
    outcomes: HashMap<String, JobState>,
}

pub struct FakeAgent {
    pub panel_url: String,
    pub id: String,
    pub token: String,
    world: Arc<Mutex<World>>,
    connection: Option<JoinHandle<()>>,
}

impl Drop for FakeAgent {
    fn drop(&mut self) {
        self.unplug();
    }
}

impl FakeAgent {
    pub fn new(panel_url: String) -> Self {
        Self {
            panel_url,
            id: String::new(),
            token: String::new(),
            world: Arc::default(),
            connection: None,
        }
    }

    pub fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap()
    }

    pub fn plug_in(&mut self) {
        let dial = Dial {
            url: self.panel_url.replacen("http", "ws", 1),
            id: self.id.clone(),
            token: self.token.clone(),
        };
        self.connection = Some(tokio::spawn(serve(dial, self.world.clone())));
    }

    /// Gone without a goodbye.
    pub fn unplug(&mut self) {
        if let Some(connection) = self.connection.take() {
            connection.abort();
        }
    }
}

#[derive(Clone)]
struct Dial {
    url: String,
    id: String,
    token: String,
}

impl Dial {
    async fn open(&self, path: &str) -> Socket {
        let url = format!("{}{path}", self.url);
        let mut request = url.into_client_request().unwrap();
        let headers = request.headers_mut();
        headers.insert(AGENT_ID_HEADER, self.id.parse().unwrap());
        let token = format!("Bearer {}", self.token);
        headers.insert("authorization", token.parse().unwrap());
        connect_async(request)
            .await
            .expect("the panel lets it in")
            .0
    }
}

async fn serve(dial: Dial, world: Arc<Mutex<World>>) {
    let (mut tx, mut rx) = dial.open(WS_PATH).await.split();
    let (say, mut said) = mpsc::unbounded_channel::<AgentMessage>();
    say.send(world.lock().unwrap().hello()).unwrap();
    let mut offered = world.lock().unwrap().inventory();
    say.send(offered.clone()).unwrap();
    let mut told = HashSet::new();
    let mut tick = tokio::time::interval(Duration::from_millis(20));
    loop {
        tokio::select! {
            Some(message) = said.recv() => {
                let text = serde_json::to_string(&message).unwrap();
                if tx.send(Message::text(text)).await.is_err() {
                    return;
                }
            }
            frame = rx.next() => {
                let Some(Ok(frame)) = frame else { return };
                let Message::Text(text) = frame else { continue };
                match serde_json::from_str(&text).unwrap() {
                    PanelMessage::Job(job) => {
                        let mut world = world.lock().unwrap();
                        // The panel may send it again; it runs once.
                        if world.known.insert(job.id.clone()) {
                            world.waiting.push(*job);
                        }
                    }
                    PanelMessage::CancelJob { id } => world.lock().unwrap().call_off(&id),
                    PanelMessage::JobAck { id } => {
                        world.lock().unwrap().outcomes.remove(&id);
                    }
                    PanelMessage::Upgrade { version } => {
                        world.lock().unwrap().upgrade_to = Some(version);
                    }
                    PanelMessage::Ask(ask) => {
                        tokio::spawn(answer(dial.clone(), world.clone(), ask, say.clone()));
                    }
                }
            }
            _ = tick.tick() => {
                let mut world = world.lock().unwrap();
                world.work();
                for (id, state) in &world.outcomes {
                    if told.insert(id.clone()) {
                        let (id, state) = (id.clone(), state.clone());
                        say.send(AgentMessage::JobUpdate { id, state }).unwrap();
                    }
                }
                if let Some((step, percent)) = world.progress {
                    for job in &world.waiting {
                        let state = JobState::Running { step, percent };
                        let id = job.id.clone();
                        say.send(AgentMessage::JobUpdate { id, state }).unwrap();
                    }
                }
                let now = world.inventory();
                if now != offered {
                    say.send(now.clone()).unwrap();
                    offered = now;
                }
                say.send(world.report()).unwrap();
            }
        }
    }
}

const NODES: [&str; 2] = ["pve1", "pve3"];

fn inventory(made: &BTreeMap<u32, String>) -> AgentMessage {
    let node = || "pve1".to_string();
    let storage = |name: &str, node: &str| Storage {
        name: name.into(),
        node: node.into(),
        kind: "lvmthin".into(),
        shared: false,
    };
    let file = |id: &str| File {
        id: id.into(),
        node: node(),
        shared: false,
    };
    let ceph = |node: &str| Storage {
        shared: true,
        ..storage("ceph", node)
    };
    let own = made.iter().map(|(vmid, name)| Template {
        name: name.clone(),
        node: node(),
        vmid: *vmid,
        disk_gb: 3,
        storage: Some("local-lvm".into()),
        ours: true,
    });
    AgentMessage::Inventory(Inventory {
        systems: vec!["debian-13".into(), "ubuntu-24.04".into()],
        home: Some(node()),
        templates: [
            Template {
                name: "debian-12".into(),
                node: node(),
                vmid: 900,
                disk_gb: 3,
                storage: Some("local-lvm".into()),
                ours: false,
            },
            Template {
                name: "windows-2025".into(),
                node: node(),
                vmid: 901,
                disk_gb: 15,
                storage: Some("local-lvm".into()),
                ours: false,
            },
        ]
        .into_iter()
        .chain(own)
        .collect(),
        storages: NODES
            .iter()
            .flat_map(|n| [storage("local-lvm", n), ceph(n)])
            .collect(),
        bridges: ["vmbr0", "vmbr9"]
            .iter()
            .flat_map(|name| {
                NODES.map(|n| Bridge {
                    name: name.to_string(),
                    node: n.into(),
                })
            })
            .collect(),
        backup_storages: vec![storage("backup", "pve1")],
        isos: vec![file("local:iso/rescue.iso"), file("local:iso/arch.iso")],
        container_templates: vec![file("local:vztmpl/debian-12.tar.zst")],
    })
}

fn fail<T>(code: ErrorCode, message: &str) -> Result<T, JobError> {
    let message = message.to_string();
    Err(JobError { code, message })
}

impl World {
    fn inventory(&self) -> AgentMessage {
        inventory(&self.made)
    }

    fn call_off(&mut self, id: &str) {
        let before = self.waiting.len();
        self.waiting.retain(|job| job.id != id);
        if self.waiting.len() < before {
            let error = JobError {
                code: ErrorCode::Cancelled,
                message: "cancelled".into(),
            };
            self.outcomes
                .insert(id.to_string(), JobState::Failed { error });
        }
    }

    /// A machine somebody made without the panel.
    #[allow(dead_code)]
    pub fn by_hand(&mut self, vmid: u32) {
        let spec = CreateSpec {
            node: "pve1".into(),
            template: String::new(),
            storage: None,
            name: "by hand".into(),
            cores: 1,
            memory_mb: 512,
            disk_gb: 3,
            network: Network {
                bridge: "vmbr0".into(),
                vlan: None,
                rate_mbps: None,
                ipv4: None,
                ipv6: None,
                extra_ips: vec![],
                nameservers: vec![],
                private: None,
            },
            login: Login::default(),
            limits: Limits::default(),
            firewall: Firewall::default(),
            container: false,
        };
        self.vms.insert(vmid, Vm::new(None, spec));
    }

    fn hello(&self) -> AgentMessage {
        AgentMessage::Hello(Hello {
            protocol: PROTOCOL_VERSION,
            agent_version: self.version.clone().unwrap_or("0.0.0".into()),
            pve_version: Some("9.1.2".into()),
            firewall_enabled: Some(true),
            unfinished_jobs: self.waiting.iter().map(|j| j.id.clone()).collect(),
            features: if self.old {
                vec![]
            } else {
                [
                    LIMITS,
                    FIREWALL,
                    BACKUPS,
                    RESCUE,
                    MIGRATE,
                    CONTAINERS,
                    UPGRADE,
                    DISKS,
                    PRIVATE,
                    TASKS,
                    COMPARE,
                    ADOPT,
                    TEMPLATES,
                    FULL_BACKUPS,
                    HA,
                ]
                .map(String::from)
                .to_vec()
            },
        })
    }

    fn report(&self) -> AgentMessage {
        let instances = self.vms.iter().filter_map(|(vmid, vm)| {
            Some(InstanceUsage {
                instance: vm.instance.clone()?,
                vmid: *vmid,
                node: vm.spec.node.clone(),
                running: vm.running,
                suspended: vm.suspended,
                uptime_secs: 5,
                cpu: if self.busy { 1.0 } else { 0.5 },
                memory_used: 1000,
                rx_bytes: vm.rx,
                tx_bytes: vm.tx,
                rescue: vm.rescue,
                filesystems: vm.filesystems.clone(),
            })
        });
        AgentMessage::Report(Report {
            // The second one is there but has no template, so nothing is built on it.
            nodes: NODES
                .map(|name| NodeUsage {
                    name: name.into(),
                    online: !self.down.iter().any(|d| d == name),
                    uptime_secs: 99,
                    cpu: 0.25,
                    cpus: 32,
                    memory_used: 1,
                    memory_total: 8 << 30,
                })
                .to_vec(),
            storages: NODES
                .map(|node| StorageUsage {
                    name: "local-lvm".into(),
                    node: node.into(),
                    used: self.disk_used << 30,
                    total: 100 << 30,
                })
                .to_vec(),
            instances: instances.collect(),
        })
    }

    fn work(&mut self) {
        if self.hold {
            return;
        }
        for job in std::mem::take(&mut self.waiting) {
            let state = match self.run(&job) {
                Ok(result) => JobState::Succeeded { result },
                Err(error) => JobState::Failed { error },
            };
            self.outcomes.insert(job.id, state);
        }
    }

    /// What has nothing to do with one machine of the panel.
    fn chore(&mut self, job: &Job) -> Option<Result<JobResult, JobError>> {
        match &job.action {
            Action::BuildTemplate { system, .. } => {
                if let Some(message) = self.fail.take() {
                    return Some(fail(ErrorCode::Pve, message));
                }
                self.made.insert(job.vmid, system.clone());
            }
            Action::DeleteTemplate => {
                self.made.remove(&job.vmid);
            }
            Action::ClearBackups => self.left.retain(|b| b.instance != job.instance),
            _ => return None,
        }
        Some(Ok(JobResult::default()))
    }

    fn adopt(&mut self, job: &Job, from: &Option<String>) -> Result<JobResult, JobError> {
        if let Some(message) = self.fail.take() {
            return fail(ErrorCode::Pve, message);
        }
        let Some(vm) = self.vms.get_mut(&job.vmid) else {
            return fail(ErrorCode::NotFound, "there is no such machine");
        };
        if vm.instance != *from {
            return fail(ErrorCode::NotManaged, "it is somebody else's");
        }
        vm.instance = Some(job.instance.clone());
        Ok(JobResult {
            machine: Some(vm.machine()),
            snapshots: vm.snapshots.clone(),
            ..JobResult::default()
        })
    }

    fn run(&mut self, job: &Job) -> Result<JobResult, JobError> {
        if let Some(outcome) = self.chore(job) {
            return outcome;
        }
        if let Action::Adopt { from, .. } = &job.action {
            return self.adopt(job, from);
        }
        let taken = self
            .vms
            .get(&job.vmid)
            .is_some_and(|vm| vm.instance.as_ref() != Some(&job.instance));
        match &job.action {
            Action::Create(spec) | Action::Reinstall(spec) => {
                if taken {
                    return fail(ErrorCode::IdTaken, "another machine has this id");
                }
                let mut vm = Vm::new(Some(job.instance.clone()), spec.clone());
                if let Some(old) = self.vms.get(&job.vmid) {
                    vm.disks = old.disks.clone();
                }
                let trouble = self.fail.take();
                vm.running = trouble.is_none();
                let machine = Some(vm.machine());
                self.vms.insert(job.vmid, vm);
                if let Some(message) = trouble {
                    return fail(ErrorCode::Pve, message);
                }
                return Ok(JobResult {
                    machine,
                    ..JobResult::default()
                });
            }
            _ if taken => return fail(ErrorCode::NotManaged, "not a machine of the panel"),
            Action::Migrate { .. } if self.fixed.contains(&job.vmid) => {
                return fail(ErrorCode::Pve, "a local snapshot is in the way");
            }
            Action::Destroy => {
                self.vms.remove(&job.vmid);
                return Ok(JobResult::default());
            }
            _ => {}
        }
        let Some(vm) = self.vms.get_mut(&job.vmid) else {
            return fail(ErrorCode::NotFound, "there is no such machine");
        };
        let snapshots = vm.change(&job.action)?;
        let backups = matches!(
            job.action,
            Action::CreateBackup { .. } | Action::DeleteBackup { .. }
        );
        Ok(JobResult {
            backups: backups.then(|| vm.backups.clone()),
            machine: Some(vm.machine()),
            snapshots: if snapshots {
                vm.snapshots.clone()
            } else {
                vec![]
            },
            ..JobResult::default()
        })
    }
}

impl Vm {
    fn new(instance: Option<String>, spec: CreateSpec) -> Self {
        Self {
            instance,
            spec,
            running: false,
            suspended: false,
            rx: 0,
            tx: 0,
            snapshots: vec![],
            disks: vec![],
            ha: false,
            filesystems: None,
            rescue: false,
            backups: vec![],
        }
    }

    fn machine(&self) -> Machine {
        Machine {
            node: self.spec.node.clone(),
            running: self.running,
            suspended: self.suspended,
            cores: self.spec.cores,
            memory_mb: self.spec.memory_mb,
            disk_gb: self.spec.disk_gb,
            mac: Some("BC:24:11:00:00:01".into()),
            rescue: self.rescue,
            disks: Some(self.disks.clone()),
        }
    }

    /// True if the outcome lists the snapshots.
    fn change(&mut self, action: &Action) -> Result<bool, JobError> {
        let known = |name: &str| self.snapshots.iter().any(|s| s.name == name);
        match action {
            Action::Create(_)
            | Action::Reinstall(_)
            | Action::Destroy
            | Action::Adopt { .. }
            | Action::ClearBackups
            | Action::BuildTemplate { .. }
            | Action::DeleteTemplate => unreachable!(),
            Action::SetHa { on } => self.ha = *on,
            Action::Start | Action::Reboot | Action::Reset if self.suspended => {
                return fail(ErrorCode::Suspended, "the machine is suspended");
            }
            Action::Start | Action::Reboot | Action::Reset => self.running = true,
            Action::Shutdown | Action::Stop => self.running = false,
            Action::Suspend => (self.suspended, self.running) = (true, false),
            Action::Unsuspend => (self.suspended, self.running) = (false, true),
            Action::Resize(size) => {
                if size.disk_gb.is_some_and(|gb| gb < self.spec.disk_gb) {
                    return fail(ErrorCode::Invalid, "the disk cannot shrink");
                }
                let spec = &mut self.spec;
                spec.cores = size.cores.unwrap_or(spec.cores);
                spec.memory_mb = size.memory_mb.unwrap_or(spec.memory_mb);
                spec.disk_gb = size.disk_gb.unwrap_or(spec.disk_gb);
            }
            Action::CreateDisk(disk) => self.disks.push(disk.clone()),
            Action::GrowDisk(disk) => {
                let Some(old) = self.disks.iter_mut().find(|d| d.id == disk.id) else {
                    return fail(ErrorCode::NotFound, "this data disk does not exist");
                };
                old.gb = disk.gb;
            }
            Action::DeleteDisk { id } => self.disks.retain(|d| d.id != *id),
            Action::SetNetwork(network) => self.spec.network = network.clone(),
            Action::SetPassword { password } => {
                self.spec.login.password = Some(password.clone());
            }
            Action::SetLimits(limits) => self.spec.limits = limits.clone(),
            Action::SetFirewall(firewall) => self.spec.firewall = firewall.clone(),
            Action::CreateBackup {
                storage,
                keep,
                data,
            } => {
                let n = self.backups.iter().map(|b| b.created_at).max().unwrap_or(0) + 1;
                self.backups.push(Backup {
                    id: format!("{storage}:backup/{n}"),
                    created_at: n,
                    bytes: 1 << 30,
                    data: *data && !self.disks.is_empty(),
                });
                let most = keep.unwrap_or(u32::MAX) as usize;
                let over = self.backups.len().saturating_sub(most);
                self.backups.drain(..over);
            }
            Action::RestoreBackup { id } => {
                if !self.backups.iter().any(|b| b.id == *id) {
                    return fail(ErrorCode::NotFound, "there is no such backup");
                }
                self.snapshots.clear();
                return Ok(true);
            }
            Action::DeleteBackup { id } => self.backups.retain(|b| b.id != *id),
            Action::StartRescue { .. } => (self.rescue, self.running) = (true, true),
            Action::EndRescue => self.rescue = false,
            Action::Migrate { node } => self.spec.node = node.clone(),
            Action::ListSnapshots => return Ok(true),
            Action::CreateSnapshot { name, .. } if known(name) => {
                return fail(ErrorCode::AlreadyExists, "there already is such a snapshot");
            }
            Action::CreateSnapshot { name, description } => {
                self.snapshots.push(Snapshot {
                    name: name.clone(),
                    description: description.clone(),
                    created_at: 5,
                });
                return Ok(true);
            }
            Action::RollbackSnapshot { name } => {
                if !known(name) {
                    return fail(ErrorCode::NotFound, "there is no such snapshot");
                }
            }
            Action::DeleteSnapshot { name } => {
                self.snapshots.retain(|s| s.name != *name);
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn differences(wanted: &Wanted, vm: &Vm) -> Vec<Difference> {
    let is = &vm.spec;
    let mut found = Vec::new();
    let mut look = |part: Part, wanted: String, is: String| {
        if wanted != is {
            let found_now = is;
            found.push(Difference {
                part,
                wanted,
                found: found_now,
            });
        }
    };
    look(Part::Cores, wanted.cores.to_string(), is.cores.to_string());
    look(
        Part::Memory,
        wanted.memory_mb.to_string(),
        is.memory_mb.to_string(),
    );
    look(
        Part::Disk,
        wanted.disk_gb.to_string(),
        is.disk_gb.to_string(),
    );
    look(
        Part::Network,
        format!("{:?}", wanted.network),
        format!("{:?}", is.network),
    );
    look(
        Part::Limits,
        format!("{:?}", wanted.limits),
        format!("{:?}", is.limits),
    );
    look(
        Part::Firewall,
        format!("{:?}", wanted.firewall),
        format!("{:?}", is.firewall),
    );
    look(
        Part::DataDisks,
        format!("{:?}", wanted.disks),
        format!("{:?}", vm.disks),
    );
    found
}

impl World {
    fn machines(&self) -> Vec<FoundMachine> {
        let found = |(vmid, vm): (&u32, &Vm)| FoundMachine {
            vmid: *vmid,
            node: vm.spec.node.clone(),
            name: vm.spec.name.clone(),
            container: vm.spec.container,
            running: vm.running,
            instance: vm.instance.clone(),
            unfinished: false,
            cores: vm.spec.cores,
            memory_mb: vm.spec.memory_mb,
            disk_gb: vm.spec.disk_gb,
            storage: Some("local-lvm".into()),
            more_disks_gb: vm.disks.iter().map(|d| d.gb).collect(),
            bridge: Some(vm.spec.network.bridge.clone()),
            vlan: vm.spec.network.vlan,
            addresses: vec![
                "192.0.2.2".parse().unwrap(),
                "198.51.100.9".parse().unwrap(),
            ],
            obstacle: self.obstacle,
        };
        self.vms.iter().map(found).collect()
    }

    fn all_backups(&self) -> Vec<FoundBackup> {
        let of = |(vmid, vm): (&u32, &Vm)| {
            let (vmid, instance) = (*vmid, vm.instance.clone().unwrap_or_default());
            let backups = vm.backups.clone().into_iter();
            backups.map(move |backup| FoundBackup {
                instance: instance.clone(),
                vmid,
                backup,
            })
        };
        let mut all: Vec<FoundBackup> = self.vms.iter().flat_map(of).collect();
        all.extend(self.left.iter().cloned());
        all
    }
}

async fn answer(
    dial: Dial,
    world: Arc<Mutex<World>>,
    ask: Ask,
    say: mpsc::UnboundedSender<AgentMessage>,
) {
    let vm = world.lock().unwrap().vms.get(&ask.vmid).cloned();
    let known = vm.filter(|vm| vm.instance.as_ref() == Some(&ask.instance));
    let id = ask.id.clone();
    let outcome = match (&ask.question, known) {
        (Question::Machines, _) => Ok(Reply::Machines {
            machines: world.lock().unwrap().machines(),
        }),
        (Question::Backups, _) => Ok(Reply::Backups {
            backups: world.lock().unwrap().all_backups(),
            unseen: vec![],
        }),
        (Question::Compare(wanted), Some(vm)) => Ok(Reply::Differences {
            differences: differences(wanted, &vm),
        }),
        (_, None) => fail(ErrorCode::NotFound, "there is no such machine"),
        (Question::Metrics { .. }, Some(_)) => Ok(Reply::Metrics {
            // It was off at first.
            points: vec![
                Point {
                    at: 60,
                    ..Point::default()
                },
                Point {
                    at: 120,
                    cpu: Some(0.25),
                    ..Point::default()
                },
            ],
        }),
        (Question::Console, Some(vm)) if !vm.running => fail(ErrorCode::Pve, "it is off"),
        (Question::Console, Some(_)) => {
            let panel = dial.open(&format!("{CONSOLE_PATH}{id}")).await;
            tokio::spawn(screen(panel));
            Ok(Reply::Console {
                password: Secret("8chars!~".into()),
            })
        }
    };
    let _ = say.send(AgentMessage::Answer { id, outcome });
}

/// Greets like a VNC server and then says everything back, until `bye`.
async fn screen(mut panel: Socket) {
    let _ = panel.send(Message::binary(&b"RFB 003.008\n"[..])).await;
    while let Some(Ok(frame)) = panel.next().await {
        let Message::Binary(bytes) = frame else {
            continue;
        };
        if bytes[..] == *b"bye" || panel.send(Message::Binary(bytes)).await.is_err() {
            break;
        }
    }
    let _ = panel.close(None).await;
}
