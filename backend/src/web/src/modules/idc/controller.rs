use super::console::Viewer;
use super::contracts::*;
use super::instances::{self, Caller};
use super::{agent, console, orders};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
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
        .route("/api/v1/idc/clusters", get(clusters).post(create_cluster))
        .route(
            "/api/v1/idc/clusters/{id}",
            put(update_cluster).delete(delete_cluster),
        )
        .route("/api/v1/idc/clusters/{id}/token", post(rotate_token))
        .route("/api/v1/idc/pools", get(pools).post(create_pool))
        .route(
            "/api/v1/idc/pools/{id}",
            put(update_pool).delete(delete_pool),
        )
        .route(
            "/api/v1/idc/pools/{id}/addresses",
            get(addresses).post(add_addresses),
        )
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
        .route("/api/v1/idc/instances/{id}/retry", post(retry))
        .route(
            "/api/v1/idc/instances/{id}/traffic/reset",
            post(reset_traffic),
        )
        .route("/api/v1/idc/instances/{id}/metrics", get(metrics))
        .route("/api/v1/idc/instances/{id}/console", post(open_console))
        .route("/api/v1/idc/orders", get(all_orders))
        .route("/api/v1/idc/orders/{order_no}/confirm", post(confirm_order))
        .route("/api/v1/idc/orders/{order_no}/cancel", post(admin_cancel))
        .route("/api/v1/portal/idc/store", get(store))
        .route("/api/v1/portal/idc/events", get(events))
        .route("/api/v1/portal/idc/instances", get(my_instances))
        .route("/api/v1/portal/idc/instances/{id}/actions", post(my_act))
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
        .route("/api/v1/portal/idc/coupons/quote", post(quote))
        .route("/api/v1/portal/idc/orders", get(my_orders).post(buy))
        .route(
            "/api/v1/portal/idc/orders/{order_no}/cancel",
            post(my_cancel),
        )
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
    instances::delete(&state, &id, query.forget)?;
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
