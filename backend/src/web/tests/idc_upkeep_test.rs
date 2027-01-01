//! Keeping a cluster as it should be: calling work off, comparing machines, taking on those
//! made by hand, templates, what is left behind, and starting machines on other nodes.

mod common;
#[path = "common/db.rs"]
mod db;
#[path = "common/idc_agent.rs"]
mod idc_agent;
#[path = "common/idc_panel.rs"]
mod idc_panel;

use http::StatusCode;
use idc_panel::{DAY, Panel, another, now};
use serde_json::{Value, json};
use thorn_idc_protocol::{Backup, DataDisk, Filesystem, FoundBackup, Obstacle, Step};
use thorn_web::modules::idc::{drift, worker};

const OK: StatusCode = StatusCode::OK;
const CREATED: StatusCode = StatusCode::CREATED;
const CONFLICT: StatusCode = StatusCode::CONFLICT;
const BAD: StatusCode = StatusCode::BAD_REQUEST;

async fn instance(p: &Panel, id: &str) -> Value {
    let list = p.admin_get("instances").await;
    let mut list = list.as_array().unwrap().iter();
    list.find(|i| i["id"] == id).cloned().unwrap_or_default()
}

async fn settled(p: &Panel, id: &str) {
    p.until("the machine is as it should be", async || {
        let i = instance(p, id).await;
        i["status"] == "active" && i["job"]["state"] == "succeeded"
    })
    .await;
}

/// Backups go to this storage, and every machine may have some.
async fn with_backups(p: &mut Panel, change: Value) {
    let mut cluster = p.admin_get("clusters").await[0].clone();
    cluster["backup_storage"] = json!("backup");
    let path = format!("clusters/{}", p.cluster);
    let (status, v) = p.admin("PUT", &path, cluster).await;
    assert_eq!(status, OK, "{v}");
    let mut product = json!({ "backup_limit": 2 });
    for (k, v) in change.as_object().unwrap() {
        product[k] = v.clone();
    }
    p.product = another(p, product).await;
}

async fn cancel(p: &Panel, token: &str, id: &str) -> StatusCode {
    let path = format!("instances/{id}/cancel");
    p.portal(token, "POST", &path, Value::Null).await.0
}

#[tokio::test]
async fn work_shows_how_far_it_is_and_can_be_called_off() {
    let mut p = Panel::new().await;
    with_backups(&mut p, json!({})).await;
    let id = p.buy().await;
    p.active().await;
    assert_eq!(cancel(&p, &p.alice, &id).await, CONFLICT, "nothing to do");

    {
        let mut world = p.agent.world();
        world.hold = true;
        world.progress = Some((Step::BackingUp, Some(40)));
    }
    let (status, v) = p.act(&id, json!({ "kind": "create_backup" })).await;
    assert_eq!(status, OK, "{v}");
    p.until("it is under way", async || {
        let job = p.mine().await["job"].clone();
        job["step"] == "backing_up" && job["percent"] == 40 && job["can_cancel"] == true
    })
    .await;
    let bob = p.register("bob").await;
    assert_eq!(cancel(&p, &bob, &id).await, StatusCode::NOT_FOUND);
    assert_eq!(cancel(&p, &p.alice, &id).await, OK);
    p.until("it was called off", async || {
        let job = p.mine().await["job"].clone();
        job["state"] == "failed" && job["cancelled"] == true && job["percent"] == Value::Null
    })
    .await;
    assert_eq!(instance(&p, &id).await["note"], "", "nobody has to look");
    assert!(p.agent.world().vms[&1000].backups.is_empty());

    // What has begun and would leave half a machine goes on.
    p.agent.world().progress = Some((Step::Accepted, None));
    let snapshot = json!({ "kind": "create_snapshot", "name": "before" });
    p.act(&id, snapshot).await;
    p.until("it waits for its turn", async || {
        let job = p.mine().await["job"].clone();
        job["step"] == "accepted" && job["can_cancel"] == true
    })
    .await;
    p.agent.world().progress = Some((Step::Working, None));
    p.until("it has begun", async || {
        p.mine().await["job"]["can_cancel"] == false
    })
    .await;
    assert_eq!(cancel(&p, &p.alice, &id).await, CONFLICT);
    {
        let mut world = p.agent.world();
        (world.hold, world.progress) = (false, None);
    }
    p.active().await;

    // Only an administrator sees to where machines are.
    p.agent.world().hold = true;
    let path = format!("instances/{id}/migrate");
    let (status, v) = p.admin("POST", &path, json!({ "node": "pve3" })).await;
    assert_eq!(status, OK, "{v}");
    assert_eq!(p.mine().await["job"]["can_cancel"], false);
    assert_eq!(cancel(&p, &p.alice, &id).await, CONFLICT);
    let path = format!("instances/{id}/cancel");
    let (status, v) = p.admin("POST", &path, Value::Null).await;
    assert_eq!(status, OK, "{v}");
    p.until("it stays where it is", async || {
        instance(&p, &id).await["job"]["cancelled"] == true
    })
    .await;
    assert_eq!(instance(&p, &id).await["node"], "pve1");
}

#[tokio::test]
async fn changes_by_hand_are_found_and_taken_back() {
    let p = Panel::new().await;
    let id = p.buy().await;
    p.active().await;
    settled(&p, &id).await;
    let look = async || {
        p.sql("UPDATE idc.instances SET check_at = NULL");
        drift::round(&p.state).await.unwrap();
        instance(&p, &id).await
    };
    let fine = look().await;
    assert_eq!(fine["drift"], json!([]));
    assert!(fine["checked_at"].as_i64().unwrap() >= now() - 60);

    let right = {
        let mut world = p.agent.world();
        let vm = world.vms.get_mut(&1000).unwrap();
        let right = vm.spec.clone();
        (vm.spec.cores, vm.spec.disk_gb) = (8, 50);
        vm.spec.network.rate_mbps = None;
        vm.spec.firewall.block_smtp = false;
        right
    };
    let other = look().await;
    let parts: Vec<&str> = other["drift"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["part"].as_str().unwrap())
        .collect();
    assert_eq!(parts, ["cores", "disk", "network", "firewall"]);
    assert_eq!(other["drift"][0]["wanted"], "2");
    assert_eq!(other["drift"][0]["found"], "8");
    assert_eq!(
        other["drift"][1]["repairable"], false,
        "disks do not shrink"
    );
    assert!(p.mine().await.get("drift").is_none(), "not for its owner");

    let (status, v) = p
        .admin("POST", &format!("instances/{id}/repair"), Value::Null)
        .await;
    assert_eq!(status, OK, "{v}");
    p.until("it is as it was", async || {
        let world = p.agent.world();
        let is = &world.vms[&1000].spec;
        (is.cores, &is.network, &is.firewall) == (right.cores, &right.network, &right.firewall)
    })
    .await;
    settled(&p, &id).await;
    let (status, left) = p
        .admin("POST", &format!("instances/{id}/check"), Value::Null)
        .await;
    assert_eq!(status, OK, "{left}");
    assert_eq!(left.as_array().unwrap().len(), 1);
    assert_eq!(left[0]["part"], "disk");
    let (status, _) = p
        .admin("POST", &format!("instances/{id}/repair"), Value::Null)
        .await;
    assert_eq!(status, CONFLICT, "nothing that could be changed back");
}

/// What the clusters' page shows of the last piece of work.
async fn chore(p: &Panel) -> Value {
    let list = p.admin_get(&format!("clusters/{}/chores", p.cluster)).await;
    list[0].clone()
}

#[tokio::test]
async fn a_machine_made_by_hand_becomes_an_instance() {
    let p = Panel::new().await;
    {
        let mut world = p.agent.world();
        world.by_hand(150);
        let vm = world.vms.get_mut(&150).unwrap();
        vm.disks.push(DataDisk {
            id: "scsi1".into(),
            gb: 30,
        });
        vm.running = true;
    }
    let path = format!("clusters/{}/found", p.cluster);
    let found = p.admin_get(&path).await;
    let machine = &found["machines"][0];
    assert_eq!(machine["vmid"], 150);
    assert_eq!(machine["more_disks_gb"], json!([30]));
    let known = &machine["known_addresses"];
    assert_eq!(known[0]["free"], true);
    assert_eq!(known[1]["id"], Value::Null, "in none of the pools");

    let req = json!({
        "vmid": 150, "username": "alice", "product_id": p.product, "image_id": p.image,
        "name": "old-one", "address_ids": [known[0]["id"]], "expires_at": now() + 30 * DAY,
    });
    for (change, status) in [
        (json!({ "vmid": 151 }), StatusCode::NOT_FOUND),
        (json!({ "username": "nobody" }), BAD),
        (json!({ "address_ids": [] }), BAD),
        (json!({ "expires_at": 5 }), BAD),
    ] {
        let mut wrong = req.clone();
        for (k, v) in change.as_object().unwrap() {
            wrong[k] = v.clone();
        }
        let (got, v) = p.admin("POST", &path, wrong).await;
        assert_eq!(got, status, "{change}: {v}");
    }
    p.agent.world().obstacle = Some(Obstacle::ManyCards);
    let (status, _) = p.admin("POST", &path, req.clone()).await;
    assert_eq!(status, CONFLICT);
    p.agent.world().obstacle = None;

    // It does not work out: nothing stays that could delete the machine.
    p.agent.world().fail = Some("it is locked");
    let (status, v) = p.admin("POST", &path, req.clone()).await;
    assert_eq!(status, CREATED, "{v}");
    p.until("it was given up", async || {
        p.admin_get("instances").await == json!([])
    })
    .await;
    let note = chore(&p).await;
    assert_eq!(
        (&note["kind"], &note["state"], &note["error"]),
        (&json!("adopt"), &json!("failed"), &json!("it is locked"))
    );
    assert!(p.agent.world().vms[&150].running);
    assert_eq!(
        p.admin_get(&path).await["machines"][0]["known_addresses"][0]["free"],
        true
    );

    let id = p.create(&path, req).await;
    let id = id.as_str().unwrap();
    settled(&p, id).await;
    p.until("the panel has set it up", async || {
        let world = p.agent.world();
        let spec = &world.vms[&150].spec;
        spec.network.vlan == Some(20) && spec.firewall.block_smtp
    })
    .await;
    settled(&p, id).await;
    let mine = p.mine().await;
    assert_eq!(mine["name"], "old-one");
    assert_eq!(mine["ips"], json!(["192.0.2.2"]));
    assert_eq!(
        (&mine["cores"], &mine["memory_mb"], &mine["disk_gb"]),
        (&json!(1), &json!(512), &json!(3)),
        "as big as it was"
    );
    assert_eq!(mine["disks"][0]["applied_gb"], 30);
    assert_eq!(mine["disks"][0]["price_cents"], 0);
    assert_eq!(mine["password"], Value::Null, "nobody knows it here");
    assert_eq!(p.admin_get(&path).await["machines"], json!([]));
    p.acted(id, json!({ "kind": "reboot" })).await;
}

#[tokio::test]
async fn what_is_left_behind_is_cleared() {
    let mut p = Panel::new().await;
    with_backups(&mut p, json!({})).await;
    let id = p.buy().await;
    p.active().await;
    p.acted(&id, json!({ "kind": "create_backup" })).await;
    {
        let mut world = p.agent.world();
        world.by_hand(150);
        world.by_hand(151);
        world.vms.get_mut(&151).unwrap().instance = Some("gone-1".into());
        let backup = |id: &str, created_at| FoundBackup {
            instance: "gone-2".into(),
            vmid: 1009,
            backup: Backup {
                id: id.into(),
                created_at,
                bytes: 10,
                data: false,
            },
        };
        world.left = vec![backup("backup:a", 5), backup("backup:b", 9)];
    }
    let path = format!("clusters/{}/found", p.cluster);
    let found = p.admin_get(&path).await;
    assert_eq!(found["machines"].as_array().unwrap().len(), 2);
    assert_eq!(
        found["backups"],
        json!([{ "instance": "gone-2", "vmid": 1009, "count": 2, "bytes": 20, "latest": 9 }]),
        "not those of a machine that is there"
    );

    for (vmid, status) in [
        (1000, CONFLICT),
        (150, CONFLICT),
        (99, StatusCode::NOT_FOUND),
    ] {
        let (got, _) = p
            .admin("DELETE", &format!("{path}/{vmid}"), Value::Null)
            .await;
        assert_eq!(got, status, "{vmid}");
    }
    let (status, v) = p.admin("DELETE", &format!("{path}/151"), Value::Null).await;
    assert_eq!(status, OK, "{v}");
    p.until("it is gone", async || {
        !p.agent.world().vms.contains_key(&151)
    })
    .await;
    assert!(p.agent.world().vms.contains_key(&1000));
    assert!(p.agent.world().vms.contains_key(&150));

    let clear = format!("clusters/{}/backups/clear", p.cluster);
    let (status, _) = p
        .admin("POST", &clear, json!({ "instance": id, "vmid": 1000 }))
        .await;
    assert_eq!(status, CONFLICT, "that one is in use");
    let gone = json!({ "instance": "gone-2", "vmid": 1009 });
    let (status, v) = p.admin("POST", &clear, gone).await;
    assert_eq!(status, OK, "{v}");
    p.until("they are gone", async || {
        p.agent.world().left.is_empty() && chore(&p).await["state"] == "succeeded"
    })
    .await;
    assert_eq!(p.mine().await["backups"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn templates_are_made_and_deleted() {
    let mut p = Panel::new().await;
    let path = format!("clusters/{}/templates", p.cluster);
    let build = |system: &str, storage: &str| json!({ "system": system, "storage": storage });
    for wrong in [build("arch", "local-lvm"), build("debian-13", "nowhere")] {
        let (status, _) = p.admin("POST", &path, wrong).await;
        assert_eq!(status, BAD);
    }
    p.agent.world().fail = Some("no network");
    let (status, v) = p
        .admin("POST", &path, build("debian-13", "local-lvm"))
        .await;
    assert_eq!(status, OK, "{v}");
    p.until("it did not work out", async || {
        let c = chore(&p).await;
        c["state"] == "failed" && c["error"] == "no network"
    })
    .await;

    // It is not forgotten while the agent is away.
    p.agent.world().hold = true;
    p.admin("POST", &path, build("debian-13", "local-lvm"))
        .await;
    let (status, _) = p
        .admin("POST", &path, build("debian-13", "local-lvm"))
        .await;
    assert_eq!(status, CONFLICT, "once is enough");
    p.agent.unplug();
    p.offline().await;
    p.agent.world().hold = false;
    p.plug_in().await;
    p.until("there is one", async || {
        let c = p.admin_get("clusters").await[0].clone();
        c["inventory"]["templates"][2]["name"] == "debian-13"
            && chore(&p).await["state"] == "succeeded"
    })
    .await;
    let images = p.admin_get("images").await;
    let image = images.as_array().unwrap().last().unwrap().clone();
    assert_eq!(
        (&image["name"], &image["template"]),
        (&json!("Debian 13"), &json!("debian-13"))
    );
    p.image = image["id"].clone();
    p.buy().await;
    p.active().await;
    let used = *p.agent.world().made.keys().next().unwrap();
    assert!(!p.agent.world().vms.contains_key(&used), "ids of their own");

    let (status, _) = p.admin("DELETE", &format!("{path}/900"), Value::Null).await;
    assert_eq!(status, CONFLICT, "somebody else's");
    let (status, v) = p
        .admin("DELETE", &format!("{path}/{used}"), Value::Null)
        .await;
    assert_eq!(status, OK, "{v}");
    p.until("it is gone", async || p.agent.world().made.is_empty())
        .await;
}

#[tokio::test]
async fn backups_hold_data_disks_if_they_are_to() {
    let mut p = Panel::new().await;
    let offer = json!({ "step_gb": 10, "price_cents": 200, "max_gb": 100, "max_disks": 2,
                        "in_backups": true });
    with_backups(&mut p, json!({ "disks": offer })).await;
    let id = p.buy().await;
    p.active().await;
    let disk = json!({ "gb": 10, "price_cents": 0 });
    let (status, v) = p
        .admin("POST", &format!("instances/{id}/disks"), disk)
        .await;
    assert_eq!(status, OK, "{v}");
    settled(&p, &id).await;
    p.acted(&id, json!({ "kind": "create_backup" })).await;
    assert_eq!(p.mine().await["backups"][0]["data"], true);

    // Bigger since then; the backup brings back the small one, which then grows again.
    let disk = p.mine().await["disks"][0]["id"].clone();
    let bigger = json!({ "disk": disk, "gb": 20, "price_cents": 0 });
    p.admin("POST", &format!("instances/{id}/disks"), bigger)
        .await;
    settled(&p, &id).await;
    p.agent.world().vms.get_mut(&1000).unwrap().disks[0].gb = 10;
    let backup = p.mine().await["backups"][0]["id"].clone();
    p.act(&id, json!({ "kind": "restore_backup", "id": backup }))
        .await;
    p.until("it is as big as it was paid for", async || {
        p.agent.world().vms[&1000].disks[0].gb == 20
    })
    .await;
    settled(&p, &id).await;

    {
        let mut world = p.agent.world();
        world.vms.get_mut(&1000).unwrap().filesystems = Some(vec![Filesystem {
            mount: "/".into(),
            used: 5,
            total: 10,
        }]);
    }
    p.until("its owner sees how full it is", async || {
        p.mine().await["filesystems"] == json!([{ "mount": "/", "used": 5, "total": 10 }])
    })
    .await;
}

#[tokio::test]
async fn machines_are_started_elsewhere_if_their_node_fails() {
    let mut p = Panel::new().await;
    let mut wrong = p.product_req();
    wrong["ha"] = json!(true);
    let (status, _) = p.admin("POST", "products", wrong).await;
    assert_eq!(status, BAD, "no other node has that disk");

    let id = p.buy().await;
    p.active().await;
    assert_eq!(instance(&p, &id).await["can_ha"], false);
    let (status, _) = p.edit(&id, json!({ "ha": true })).await;
    assert_eq!(status, CONFLICT);

    p.product = another(&p, json!({ "ha": true, "storage": "ceph" })).await;
    let (_, store) = p.portal(&p.alice, "GET", "store", Value::Null).await;
    assert_eq!(store["products"][1]["ha"], true);
    let order = p.order();
    let (_, order) = p.portal(&p.alice, "POST", "orders", order).await;
    let id = p.confirm(&order).await;
    settled(&p, &id).await;
    p.until("Proxmox VE looks after it", async || {
        p.agent.world().vms[&1001].ha
    })
    .await;
    settled(&p, &id).await;

    // Proxmox VE started it on another node, and nobody had to tell the panel.
    p.agent.world().vms.get_mut(&1001).unwrap().spec.node = "pve3".into();
    p.until("the panel knows", async || {
        instance(&p, &id).await["node"] == "pve3"
    })
    .await;

    let mut body = instance(&p, &id).await;
    body["ha"] = json!(false);
    let (status, v) = p.admin("PUT", &format!("instances/{id}"), body).await;
    assert_eq!(status, OK, "{v}");
    p.until("no longer", async || !p.agent.world().vms[&1001].ha)
        .await;
    worker::pass(&p.state).unwrap();
}
