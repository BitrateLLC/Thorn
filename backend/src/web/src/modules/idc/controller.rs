use super::api_keys::KeyHolder;
use super::console::Viewer;
use super::contracts::*;
use super::entities::FirewallChoice;
use super::instances::{self, Caller};
use super::{
    abuse, addresses, adopt, agent, chores, console, disks, drift, maintenance, orders, private,
    rdns,
};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::modules::signin::confirm;
use crate::shared::errors::AppResult;
use crate::shared::response::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{delete, get, post, put};
use futures_util::{StreamExt, stream};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use thorn_idc_protocol::Span;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::{Instant, sleep, timeout_at};

/// A page that shows instances is told of changes at most this often.
const EVENT_GAP: Duration = Duration::from_secs(1);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(thorn_idc_protocol::WS_PATH, get(agent::connect))
        .route(
            &format!("{}{{id}}", thorn_idc_protocol::CONSOLE_PATH),
            get(console::from_agent),
        )
        .route(
            &format!("{}{{ticket}}", console::BROWSER_PATH),
            get(console::from_browser),
        )
        .route("/api/v1/idc/settings", get(settings).put(save_settings))
        .route(
            "/api/v1/idc/settings/rdns",
            get(rdns_settings).put(save_rdns_settings),
        )
        .route("/api/v1/idc/releases/check", post(check_releases))
        .route("/api/v1/idc/clusters", get(clusters).post(create_cluster))
        .route(
            "/api/v1/idc/clusters/{id}",
            put(update_cluster).delete(delete_cluster),
        )
        .route("/api/v1/idc/clusters/{id}/token", post(rotate_token))
        .route("/api/v1/idc/clusters/{id}/upgrade", post(upgrade_agent))
        .route(
            "/api/v1/idc/clusters/{id}/nodes/{node}/rest",
            put(rest_node),
        )
        .route("/api/v1/idc/clusters/{id}/chores", get(chores))
        .route("/api/v1/idc/clusters/{id}/templates", post(build_template))
        .route(
            "/api/v1/idc/clusters/{id}/templates/{vmid}",
            delete(delete_template),
        )
        .route(
            "/api/v1/idc/clusters/{id}/found",
            get(found).post(adopt_machine),
        )
        .route(
            "/api/v1/idc/clusters/{id}/found/{vmid}",
            delete(destroy_left),
        )
        .route(
            "/api/v1/idc/clusters/{id}/backups/clear",
            post(clear_backups),
        )
        .route("/api/v1/idc/pools", get(pools).post(create_pool))
        .route(
            "/api/v1/idc/pools/{id}",
            put(update_pool).delete(delete_pool),
        )
        .route(
            "/api/v1/idc/pools/{id}/addresses",
            get(addresses).post(add_addresses),
        )
        .route("/api/v1/idc/pools/{id}/nat", get(nat_script))
        .route("/api/v1/idc/addresses/{id}", delete(delete_address))
        .route("/api/v1/idc/images", get(images).post(create_image))
        .route("/api/v1/idc/images/order", put(reorder_images))
        .route(
            "/api/v1/idc/images/{id}",
            put(update_image).delete(delete_image),
        )
        .route("/api/v1/idc/products", get(products).post(create_product))
        .route("/api/v1/idc/products/order", put(reorder_products))
        .route(
            "/api/v1/idc/products/{id}",
            put(update_product).delete(delete_product),
        )
        .route(
            "/api/v1/idc/instances",
            get(all_instances).post(create_instance),
        )
        .route(
            "/api/v1/idc/instances/{id}",
            put(update_instance).delete(delete_instance),
        )
        .route("/api/v1/idc/instances/{id}/jobs", get(instance_jobs))
        .route("/api/v1/idc/instances/{id}/actions", post(admin_act))
        .route("/api/v1/idc/instances/{id}/cancel", post(cancel_job))
        .route("/api/v1/idc/instances/{id}/check", post(compare))
        .route("/api/v1/idc/instances/{id}/repair", post(repair))
        .route("/api/v1/idc/instances/{id}/retry", post(retry))
        .route("/api/v1/idc/instances/{id}/migrate", post(migrate))
        .route("/api/v1/idc/instances/{id}/owner", put(transfer))
        .route("/api/v1/idc/instances/{id}/slow", put(slow_down))
        .route("/api/v1/idc/instances/{id}/private", put(set_private))
        .route("/api/v1/idc/instances/{id}/options", put(set_options))
        .route("/api/v1/idc/instances/{id}/firewall", put(set_firewall))
        .route("/api/v1/idc/instances/{id}/addresses", post(give_address))
        .route(
            "/api/v1/idc/instances/{id}/addresses/{ip_id}",
            delete(take_address),
        )
        .route(
            "/api/v1/idc/instances/{id}/addresses/{ip_id}/replace",
            post(replace_address),
        )
        .route(
            "/api/v1/idc/instances/{id}/addresses/{ip_id}/rdns",
            put(set_rdns),
        )
        .route(
            "/api/v1/idc/instances/{id}/traffic/reset",
            post(reset_traffic),
        )
        .route("/api/v1/idc/instances/{id}/disks", post(set_disk))
        .route(
            "/api/v1/idc/instances/{id}/disks/{disk}",
            delete(delete_disk),
        )
        .route("/api/v1/idc/instances/{id}/metrics", get(metrics))
        .route("/api/v1/idc/instances/{id}/console", post(open_console))
        .route("/api/v1/idc/orders", get(all_orders))
        .route("/api/v1/idc/orders/{order_no}/confirm", post(confirm_order))
        .route("/api/v1/idc/orders/{order_no}/cancel", post(admin_cancel))
        .route("/api/v1/idc/orders/{order_no}/refund", post(refund_order))
        .route("/api/v1/idc/orders/{order_no}/retry", post(retry_order))
        .route("/api/v1/public/servers", get(public_store))
        .route("/api/v1/portal/idc/store", get(store))
        .route("/api/v1/portal/idc/events", get(events))
        .route("/api/v1/portal/idc/instances", get(my_instances))
        .route("/api/v1/portal/idc/instances/{id}", delete(delete_mine))
        .route("/api/v1/portal/idc/instances/{id}/actions", post(my_act))
        .route(
            "/api/v1/portal/idc/instances/{id}/cancel",
            post(cancel_my_job),
        )
        .route("/api/v1/portal/idc/instances/{id}/metrics", get(my_metrics))
        .route(
            "/api/v1/portal/idc/instances/{id}/console",
            post(open_my_console),
        )
        .route("/api/v1/portal/idc/instances/{id}/renew", post(my_renew))
        .route(
            "/api/v1/portal/idc/instances/{id}/upgrades",
            get(my_upgrades).post(my_upgrade),
        )
        .route(
            "/api/v1/portal/idc/instances/{id}/traffic",
            post(buy_traffic),
        )
        .route("/api/v1/portal/idc/instances/{id}/disks", post(buy_disk))
        .route(
            "/api/v1/portal/idc/instances/{id}/disks/quote",
            post(quote_disk),
        )
        .route(
            "/api/v1/portal/idc/instances/{id}/disks/{disk}",
            delete(delete_my_disk),
        )
        .route(
            "/api/v1/portal/idc/instances/{id}/addresses",
            post(buy_address),
        )
        .route(
            "/api/v1/portal/idc/instances/{id}/addresses/quote",
            post(quote_address),
        )
        .route(
            "/api/v1/portal/idc/instances/{id}/addresses/{ip_id}",
            delete(drop_my_address),
        )
        .route(
            "/api/v1/portal/idc/instances/{id}/addresses/{ip_id}/replace",
            post(replace_my_address),
        )
        .route(
            "/api/v1/portal/idc/instances/{id}/private",
            put(set_my_private),
        )
        .route("/api/v1/portal/idc/keys", get(my_keys).post(create_key))
        .route("/api/v1/portal/idc/keys/{id}", delete(delete_key))
        .route(
            "/api/v1/portal/idc/instances/{id}/options",
            put(set_my_options),
        )
        .route(
            "/api/v1/portal/idc/instances/{id}/firewall",
            put(set_my_firewall),
        )
        .route(
            "/api/v1/portal/idc/instances/{id}/addresses/{ip_id}/rdns",
            put(set_my_rdns),
        )
        .route("/api/v1/portal/idc/gifts/quote", post(quote))
        .route("/api/v1/portal/idc/orders", get(my_orders).post(buy))
        .route(
            "/api/v1/portal/idc/orders/{order_no}/cancel",
            post(my_cancel),
        )
        .route("/api/v1/open/servers", get(open_servers))
        .route("/api/v1/open/servers/{id}", get(open_server))
        .route("/api/v1/open/servers/{id}/actions", post(open_act))
}

fn may(principal: &AuthPrincipal, action: &str) -> AppResult<()> {
    principal.require_admin(action, "idc")
}

fn may_buy(principal: &AuthPrincipal) -> AppResult<()> {
    principal.require_portal("portal:read", "portal")
}

fn created(id: impl Into<Value>) -> impl IntoResponse {
    (StatusCode::CREATED, Json(json!({ "id": id.into() })))
}

fn done() -> Json<Value> {
    Json(json!({ "ok": true }))
}

// ---- Settings and clusters ----

async fn settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    Ok(Json(state.idc.settings()?))
}

async fn save_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<IdcSettings>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    Ok(Json(state.idc.save_settings(req)?))
}

async fn clusters(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    let with_token = may(&principal, "idc:update").is_ok();
    Ok(Json(state.idc.clusters(with_token)?))
}

async fn create_cluster(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SaveClusterReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:create")?;
    Ok(created(state.idc.save_cluster(None, req)?))
}

async fn update_cluster(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<SaveClusterReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    state.idc.save_cluster(Some(id), req)?;
    Ok(done())
}

async fn rotate_token(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    state.idc.rotate_cluster_token(id)?;
    Ok(done())
}

async fn delete_cluster(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:delete")?;
    state.idc.delete_cluster(id)?;
    Ok(done())
}

async fn upgrade_agent(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    state.idc.upgrade_agent(id)?;
    Ok(done())
}

async fn rest_node(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path((id, node)): Path<(i64, String)>,
    Json(req): Json<RestReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    maintenance::set(&state, id, &node, &req)?;
    Ok(done())
}

async fn chores(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    Ok(Json(state.idc.chores(id)?))
}

async fn build_template(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<BuildTemplateReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    chores::build_template(&state, id, &req, &principal.user.username)?;
    Ok(done())
}

async fn delete_template(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path((id, vmid)): Path<(i64, u32)>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:delete")?;
    chores::delete_template(&state, id, vmid, &principal.user.username)?;
    Ok(done())
}

async fn found(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    Ok(Json(adopt::found(&state, id).await?))
}

async fn adopt_machine(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<AdoptReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:create")?;
    let id = adopt::adopt(&state, id, req, &principal.user.username).await?;
    Ok(created(id))
}

async fn destroy_left(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path((id, vmid)): Path<(i64, u32)>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:delete")?;
    adopt::destroy(&state, id, vmid, &principal.user.username).await?;
    Ok(done())
}

async fn clear_backups(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<ClearBackupsReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:delete")?;
    let actor = &principal.user.username;
    adopt::clear_backups(&state, id, &req.instance, req.vmid, actor)?;
    Ok(done())
}

async fn check_releases(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    state.idc.check_releases().await?;
    Ok(done())
}

async fn rdns_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    Ok(Json(state.idc.rdns_settings()?))
}

async fn save_rdns_settings(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SaveRdnsReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    state.idc.save_rdns_settings(req)?;
    Ok(done())
}

// ---- Addresses ----

async fn pools(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    Ok(Json(state.idc.pools()?))
}

async fn create_pool(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SavePoolReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:create")?;
    Ok(created(state.idc.save_pool(None, req)?))
}

async fn update_pool(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<SavePoolReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    state.idc.save_pool(Some(id), req)?;
    Ok(done())
}

async fn delete_pool(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:delete")?;
    state.idc.delete_pool(id)?;
    Ok(done())
}

async fn addresses(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    Ok(Json(state.idc.addresses(id)?))
}

async fn add_addresses(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<AddAddressesReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    Ok(Json(json!({ "added": state.idc.add_addresses(id, req)? })))
}

async fn delete_address(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    state.idc.delete_address(id)?;
    Ok(done())
}

async fn nat_script(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    Ok(Json(state.idc.nat_script(id)?))
}

async fn give_address(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<AddInstanceAddressReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    addresses::add(&state, &id, req)?;
    Ok(done())
}

async fn take_address(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path((id, ip_id)): Path<(String, i64)>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    let caller = Caller::Admin(&principal.user.username);
    addresses::drop_one(&state, caller, &id, ip_id)?;
    Ok(done())
}

async fn replace_address(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path((id, ip_id)): Path<(String, i64)>,
    Json(req): Json<ReplaceAddressReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    addresses::replace(&state, &id, ip_id, req.address_id)?;
    Ok(done())
}

async fn set_rdns(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path((id, ip_id)): Path<(String, i64)>,
    Json(req): Json<RdnsReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    let caller = Caller::Admin(&principal.user.username);
    rdns::set(&state, caller, &id, ip_id, &req.name).await?;
    Ok(done())
}

// ---- Images and products ----

async fn images(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    Ok(Json(state.idc.images()?))
}

async fn create_image(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SaveImageReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:create")?;
    Ok(created(state.idc.save_image(None, req)?))
}

async fn update_image(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<SaveImageReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    state.idc.save_image(Some(id), req)?;
    Ok(done())
}

async fn delete_image(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:delete")?;
    state.idc.delete_image(id)?;
    Ok(done())
}

async fn reorder_images(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<OrderReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    state.idc.reorder_images(req)?;
    Ok(done())
}

async fn products(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    Ok(Json(state.idc.products()?))
}

async fn create_product(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<SaveProductReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:create")?;
    Ok(created(state.idc.save_product(None, req)?))
}

async fn update_product(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
    Json(req): Json<SaveProductReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    state.idc.save_product(Some(id), req)?;
    Ok(done())
}

async fn delete_product(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:delete")?;
    state.idc.delete_product(id)?;
    Ok(done())
}

async fn reorder_products(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<OrderReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    state.idc.reorder_products(req)?;
    Ok(done())
}

// ---- Instances ----

async fn all_instances(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    Ok(Json(state.idc.instances(None)?))
}

async fn create_instance(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<CreateInstanceReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:create")?;
    Ok(created(instances::create(&state, req)?))
}

async fn update_instance(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<UpdateInstanceReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    instances::update(&state, &id, req)?;
    Ok(done())
}

#[derive(Deserialize)]
struct DeleteQuery {
    #[serde(default)]
    forget: bool,
}

async fn delete_instance(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Query(query): Query<DeleteQuery>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:delete")?;
    let caller = Caller::Admin(&principal.user.username);
    instances::delete(&state, caller, &id, query.forget)?;
    Ok(done())
}

async fn instance_jobs(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    Ok(Json(state.idc.instance_jobs(&id)?))
}

async fn admin_act(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(action): Json<InstanceAction>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    let caller = Caller::Admin(&principal.user.username);
    instances::act(&state, caller, &id, action)?;
    Ok(done())
}

async fn cancel_job(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    instances::cancel(&state, Caller::Admin(&principal.user.username), &id)?;
    Ok(done())
}

async fn cancel_my_job(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let user = &principal.user;
    instances::cancel(&state, Caller::Owner(user.id, &user.username), &id)?;
    Ok(done())
}

async fn compare(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    Ok(Json(drift::check(&state, &id).await?))
}

async fn repair(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    drift::repair(&state, &id)?;
    Ok(done())
}

#[derive(Deserialize)]
struct RetryReq {
    image_id: Option<i64>,
}

async fn retry(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<RetryReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    instances::retry(&state, &id, req.image_id, &principal.user.username)?;
    Ok(done())
}

async fn reset_traffic(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    instances::reset_traffic(&state, &id)?;
    Ok(done())
}

async fn set_disk(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<SetDiskReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    disks::set(&state, &id, req)?;
    Ok(done())
}

async fn delete_disk(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path((id, disk)): Path<(String, String)>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    let caller = Caller::Admin(&principal.user.username);
    disks::delete(&state, caller, &id, &disk)?;
    Ok(done())
}

#[derive(Deserialize)]
struct SpanQuery {
    span: Span,
}

async fn metrics(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Query(q): Query<SpanQuery>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    let caller = Caller::Admin(&principal.user.username);
    Ok(Json(console::metrics(&state, caller, &id, q.span).await?))
}

async fn open_console(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    let viewer = Viewer {
        principal,
        admin: true,
    };
    Ok(Json(console::open(&state, viewer, &id).await?))
}

async fn migrate(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<MigrateReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    instances::migrate(&state, &id, &req.node, &principal.user.username)?;
    Ok(done())
}

async fn set_options(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<InstanceOptionsReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    let caller = Caller::Admin(&principal.user.username);
    instances::set_options(&state, caller, &id, req)?;
    Ok(done())
}

async fn set_firewall(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<FirewallChoice>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    let caller = Caller::Admin(&principal.user.username);
    instances::set_firewall(&state, caller, &id, req)?;
    Ok(done())
}

async fn transfer(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<TransferReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    instances::transfer(&state, &id, &req.username)?;
    Ok(done())
}

async fn slow_down(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<SlowReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    abuse::set_slowed(&state, &id, req.slowed)?;
    Ok(done())
}

async fn set_private(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<PrivateReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    let caller = Caller::Admin(&principal.user.username);
    private::set(&state, caller, &id, req.on)?;
    Ok(done())
}

// ---- Orders ----

async fn all_orders(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:read")?;
    Ok(Json(state.idc.orders(None)?))
}

async fn confirm_order(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(order_no): Path<String>,
    Json(req): Json<ConfirmReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    Ok(Json(orders::confirm(&state, &order_no, req)?))
}

async fn admin_cancel(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(order_no): Path<String>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    Ok(Json(state.idc.cancel_order(&order_no, None)?))
}

async fn refund_order(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(order_no): Path<String>,
    Json(req): Json<RefundReq>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    let actor = &principal.user.username;
    Ok(Json(orders::refund(&state, &order_no, req, actor)?))
}

async fn retry_order(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(order_no): Path<String>,
) -> AppResult<impl IntoResponse> {
    may(&principal, "idc:update")?;
    Ok(Json(orders::retry(&state, &order_no)?))
}

// ---- Home page ----

async fn public_store(State(state): State<AppState>) -> AppResult<impl IntoResponse> {
    Ok(Json(PublicStoreView::from(state.idc.store()?)))
}

// ---- Portal ----

async fn store(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    Ok(Json(state.idc.store()?))
}

async fn my_instances(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    Ok(Json(state.idc.instances(Some(principal.user.id))?))
}

async fn my_act(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(action): Json<InstanceAction>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let caller = Caller::Owner(principal.user.id, &principal.user.username);
    instances::act(&state, caller, &id, action)?;
    Ok(done())
}

async fn my_metrics(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Query(q): Query<SpanQuery>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let caller = Caller::Owner(principal.user.id, &principal.user.username);
    Ok(Json(console::metrics(&state, caller, &id, q.span).await?))
}

async fn open_my_console(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let viewer = Viewer {
        principal,
        admin: false,
    };
    Ok(Json(console::open(&state, viewer, &id).await?))
}

async fn my_renew(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<RenewReq>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let order = orders::renew(&state, &principal.user, &id, req).await?;
    Ok((StatusCode::CREATED, Json(order)))
}

async fn my_upgrades(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    Ok(Json(orders::upgrades(&state, &principal.user, &id)?))
}

async fn my_upgrade(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<UpgradeReq>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let order = orders::upgrade(&state, &principal.user, &id, req).await?;
    Ok((StatusCode::CREATED, Json(order)))
}

async fn buy_traffic(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<BuyTrafficReq>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let order = orders::buy_traffic(&state, &principal.user, &id, req).await?;
    Ok((StatusCode::CREATED, Json(order)))
}

async fn quote_disk(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<DiskChoice>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    Ok(Json(disks::quote(&state, &principal.user, &id, &req)?))
}

async fn buy_disk(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<BuyDiskReq>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let order = disks::buy(&state, &principal.user, &id, req).await?;
    Ok((StatusCode::CREATED, Json(order)))
}

async fn delete_my_disk(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path((id, disk)): Path<(String, String)>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let caller = Caller::Owner(principal.user.id, &principal.user.username);
    disks::delete(&state, caller, &id, &disk)?;
    Ok(done())
}

async fn delete_mine(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let caller = Caller::Owner(principal.user.id, &principal.user.username);
    instances::delete(&state, caller, &id, false)?;
    Ok(done())
}

async fn quote_address(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    Ok(Json(addresses::quote(&state, &principal.user, &id)?))
}

async fn buy_address(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<BuyAddressReq>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let order = addresses::buy(&state, &principal.user, &id, req).await?;
    Ok((StatusCode::CREATED, Json(order)))
}

async fn replace_my_address(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path((id, ip_id)): Path<(String, i64)>,
    Json(req): Json<BuyAddressReq>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let order = addresses::buy_other(&state, &principal.user, &id, ip_id, req).await?;
    Ok((StatusCode::CREATED, Json(order)))
}

async fn drop_my_address(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path((id, ip_id)): Path<(String, i64)>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let caller = Caller::Owner(principal.user.id, &principal.user.username);
    addresses::drop_one(&state, caller, &id, ip_id)?;
    Ok(done())
}

async fn set_my_private(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<PrivateReq>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let caller = Caller::Owner(principal.user.id, &principal.user.username);
    private::set(&state, caller, &id, req.on)?;
    Ok(done())
}

async fn set_my_options(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<InstanceOptionsReq>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let caller = Caller::Owner(principal.user.id, &principal.user.username);
    instances::set_options(&state, caller, &id, req)?;
    Ok(done())
}

async fn set_my_firewall(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<String>,
    Json(req): Json<FirewallChoice>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let caller = Caller::Owner(principal.user.id, &principal.user.username);
    instances::set_firewall(&state, caller, &id, req)?;
    Ok(done())
}

async fn set_my_rdns(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path((id, ip_id)): Path<(String, i64)>,
    Json(req): Json<RdnsReq>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let caller = Caller::Owner(principal.user.id, &principal.user.username);
    rdns::set(&state, caller, &id, ip_id, &req.name).await?;
    Ok(done())
}

async fn quote(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<QuoteReq>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    Ok(Json(orders::quote(&state, &principal.user, req)?))
}

async fn my_orders(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    Ok(Json(state.idc.orders(Some(principal.user.id))?))
}

async fn buy(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<BuyReq>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let order = orders::buy(&state, &principal.user, req).await?;
    Ok((StatusCode::CREATED, Json(order)))
}

async fn my_cancel(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(order_no): Path<String>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    let owner = Some(principal.user.id);
    Ok(Json(state.idc.cancel_order(&order_no, owner)?))
}

/// Server-sent events for the owner's page: one whenever something of theirs changed, for as
/// long as an access token lasts.
async fn events(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    use crate::modules::iam::features::ACCESS_TTL_SECS;
    may_buy(&principal)?;
    let me = principal.user.id;
    let end = Instant::now() + Duration::from_secs(ACCESS_TTL_SECS as u64);
    let open = stream::iter([Ok(Event::default().event("open").data("open"))]);
    let changes = stream::unfold(state.idc.watch_owners(), move |mut owners| async move {
        loop {
            match timeout_at(end, owners.recv()).await.ok()? {
                Ok(id) if id != me => continue,
                Err(RecvError::Closed) => return None,
                // Too many at once to say whose they were.
                Ok(_) | Err(RecvError::Lagged(_)) => {}
            }
            // Several changes together are one.
            sleep(EVENT_GAP).await;
            owners = owners.resubscribe();
            return Some((Event::default().json_data(["idc"]), owners));
        }
    });
    let events = Sse::new(open.chain(changes)).keep_alive(KeepAlive::new());
    // Nginx would hold the messages back otherwise.
    Ok(([("x-accel-buffering", "no")], events))
}

// ---- Keys for programs, and what they open ----

async fn my_keys(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    Ok(Json(state.idc.api_keys(&principal.user)?))
}

async fn create_key(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(mut req): Json<NewKeyReq>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    // It outlives the session.
    confirm::require(&state, &principal, std::mem::take(&mut req.proof)).await?;
    let key = state.idc.create_api_key(&principal.user, &req)?;
    Ok((StatusCode::CREATED, Json(key)))
}

async fn delete_key(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(id): Path<i64>,
) -> AppResult<impl IntoResponse> {
    may_buy(&principal)?;
    state.idc.delete_api_key(principal.user.id, id)?;
    Ok(done())
}

async fn open_servers(
    State(state): State<AppState>,
    holder: KeyHolder,
) -> AppResult<impl IntoResponse> {
    Ok(Json(holder.servers(&state)?))
}

async fn open_server(
    State(state): State<AppState>,
    holder: KeyHolder,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    Ok(Json(holder.server(&state, &id)?))
}

async fn open_act(
    State(state): State<AppState>,
    holder: KeyHolder,
    Path(id): Path<String>,
    Json(action): Json<OpenAction>,
) -> AppResult<impl IntoResponse> {
    holder.act(&state, &id, action)?;
    Ok((StatusCode::ACCEPTED, done()))
}
