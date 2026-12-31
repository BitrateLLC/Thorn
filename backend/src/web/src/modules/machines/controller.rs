use crate::AppState;
use crate::modules::delivery;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::modules::machines::contracts::{
    CreateMachineReq, DispatchResult, MachineView, UpdateMachineReq, UpdateRoutingReq,
};
use crate::modules::machines::features;
use crate::shared::errors::AppResult;
use crate::shared::response::Json;
use crate::shared::rose_protocol::PanelMessage;
use crate::shared::rose_schema;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use serde_json::{Value, json};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/machines", get(list).post(create))
        .route(
            "/api/v1/machines/{machine_id}",
            get(get_one).put(update).delete(remove),
        )
        .route(
            "/api/v1/machines/{machine_id}/rotate-token",
            post(rotate_token),
        )
        .route("/api/v1/machines/{machine_id}/routing", put(update_routing))
        .route("/api/v1/machines/{machine_id}/sync", post(sync))
        .route(
            "/api/v1/machines/{machine_id}/force-report",
            post(force_report),
        )
        .route(
            "/api/v1/machines/{machine_id}/desired-state",
            get(desired_state),
        )
}

fn normalized_opt_region(raw: Option<&str>) -> Option<String> {
    raw.map(|r| r.trim().to_ascii_uppercase())
        .filter(|r| !r.is_empty())
}

fn may_edit(principal: &AuthPrincipal, region: Option<&str>, machine_id: &str) -> bool {
    principal
        .require_admin_with_ctx("machines:update", "machines", region, Some(machine_id))
        .is_ok()
}

/// Leaves the token in `view` only for a principal who may edit that machine.
fn hide_token_unless_editor(principal: &AuthPrincipal, mut view: MachineView) -> MachineView {
    if !may_edit(principal, view.region.as_deref(), &view.machine_id) {
        view.token = None;
    }
    view
}

fn existing_machine_region(state: &AppState, machine_id: &str) -> AppResult<Option<String>> {
    Ok(state.machines.get(machine_id)?.and_then(|m| m.region))
}

async fn list(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<Vec<MachineView>>> {
    principal.require_scoped_admin("machines:read", "machines")?;
    let all = features::list_machines(&state).await?;
    let filtered = all
        .into_iter()
        .filter(|m| {
            principal
                .require_admin_with_ctx(
                    "machines:read",
                    "machines",
                    m.region.as_deref(),
                    Some(&m.machine_id),
                )
                .is_ok()
        })
        .map(|m| hide_token_unless_editor(&principal, m))
        .collect();
    Ok(Json(filtered))
}

async fn get_one(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(machine_id): Path<String>,
) -> AppResult<Json<MachineView>> {
    let region = existing_machine_region(&state, &machine_id)?;
    principal.require_admin_with_ctx(
        "machines:read",
        "machines",
        region.as_deref(),
        Some(&machine_id),
    )?;
    let view = features::get_machine(&state, &machine_id).await?;
    Ok(Json(hide_token_unless_editor(&principal, view)))
}

async fn create(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<CreateMachineReq>,
) -> AppResult<(StatusCode, Json<MachineView>)> {
    let target_region = normalized_opt_region(req.region.as_deref());
    principal.require_admin_with_ctx(
        "machines:create",
        "machines",
        target_region.as_deref(),
        Some(req.machine_id.trim()),
    )?;
    let created = features::create_machine(&state, req).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn update(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(machine_id): Path<String>,
    Json(req): Json<UpdateMachineReq>,
) -> AppResult<Json<MachineView>> {
    let existing_region = existing_machine_region(&state, &machine_id)?;
    // Enforce PBAC on the machine's CURRENT region first (prevents bypassing Deny by changing region in body)
    principal.require_admin_with_ctx(
        "machines:update",
        "machines",
        existing_region.as_deref(),
        Some(&machine_id),
    )?;
    // Also enforce PBAC on the TARGET region when it differs
    let target_region = normalized_opt_region(req.region.as_deref());
    if target_region != existing_region {
        principal.require_admin_with_ctx(
            "machines:update",
            "machines",
            target_region.as_deref(),
            Some(&machine_id),
        )?;
    }
    Ok(Json(
        features::update_machine(&state, &machine_id, req).await?,
    ))
}

async fn rotate_token(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(machine_id): Path<String>,
) -> AppResult<Json<MachineView>> {
    let region = existing_machine_region(&state, &machine_id)?;
    principal.require_admin_with_ctx(
        "machines:update",
        "machines",
        region.as_deref(),
        Some(&machine_id),
    )?;
    Ok(Json(features::rotate_token(&state, &machine_id).await?))
}

async fn update_routing(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(machine_id): Path<String>,
    Json(req): Json<UpdateRoutingReq>,
) -> AppResult<Json<DispatchResult>> {
    let region = existing_machine_region(&state, &machine_id)?;
    principal.require_admin_with_ctx(
        "machines:update",
        "machines",
        region.as_deref(),
        Some(&machine_id),
    )?;
    Ok(Json(
        features::update_routing(&state, &machine_id, req).await?,
    ))
}

async fn remove(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(machine_id): Path<String>,
) -> AppResult<Json<Value>> {
    let region = existing_machine_region(&state, &machine_id)?;
    principal.require_admin_with_ctx(
        "machines:delete",
        "machines",
        region.as_deref(),
        Some(&machine_id),
    )?;
    features::delete_machine(&state, &machine_id).await?;
    Ok(Json(json!({ "deleted": true, "machine_id": machine_id })))
}

async fn sync(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(machine_id): Path<String>,
) -> AppResult<Json<DispatchResult>> {
    let region = existing_machine_region(&state, &machine_id)?;
    principal.require_admin_with_ctx(
        "machines:update",
        "machines",
        region.as_deref(),
        Some(&machine_id),
    )?;
    Ok(Json(
        delivery::resend(&state, &machine_id, "manual sync").await?,
    ))
}

async fn force_report(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(machine_id): Path<String>,
) -> AppResult<Json<Value>> {
    let region = existing_machine_region(&state, &machine_id)?;
    principal.require_admin_with_ctx(
        "machines:update",
        "machines",
        region.as_deref(),
        Some(&machine_id),
    )?;
    let pushed = features::force_report(&state, &machine_id).await?;
    Ok(Json(json!({
        "machine_id": machine_id,
        "pushed": pushed,
    })))
}

async fn desired_state(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Path(machine_id): Path<String>,
) -> AppResult<Json<PanelMessage>> {
    let region = existing_machine_region(&state, &machine_id)?;
    principal.require_admin_with_ctx(
        "machines:read",
        "machines",
        region.as_deref(),
        Some(&machine_id),
    )?;
    let mut desired = delivery::build_desired_state(&state, &machine_id)?;
    // Whoever may edit the machine sees its token, and with it everything the agent gets.
    if !may_edit(&principal, region.as_deref(), &machine_id) {
        desired
            .nodes
            .iter_mut()
            .for_each(rose_schema::remove_secrets);
    }
    Ok(Json(PanelMessage::SyncNodes {
        revision: desired.revision,
        routing: Some(desired.routing),
        nodes: desired.nodes,
    }))
}
