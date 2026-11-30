use crate::AppState;
use crate::modules::machines::contracts::{
    CreateMachineReq, DispatchResult, MachineView, UpdateMachineReq, UpdateRoutingReq,
};
use crate::modules::machines::features;
use crate::shared::errors::AppResult;
use crate::shared::rose_protocol::PanelMessage;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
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

async fn list(State(state): State<AppState>) -> AppResult<Json<Vec<MachineView>>> {
    Ok(Json(features::list_machines(&state).await?))
}

async fn get_one(
    State(state): State<AppState>,
    Path(machine_id): Path<String>,
) -> AppResult<Json<MachineView>> {
    Ok(Json(features::get_machine(&state, &machine_id).await?))
}

async fn create(
    State(state): State<AppState>,
    Json(req): Json<CreateMachineReq>,
) -> AppResult<(StatusCode, Json<MachineView>)> {
    let created = features::create_machine(&state, req).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn update(
    State(state): State<AppState>,
    Path(machine_id): Path<String>,
    Json(req): Json<UpdateMachineReq>,
) -> AppResult<Json<MachineView>> {
    Ok(Json(
        features::update_machine(&state, &machine_id, req).await?,
    ))
}

async fn rotate_token(
    State(state): State<AppState>,
    Path(machine_id): Path<String>,
) -> AppResult<Json<MachineView>> {
    Ok(Json(features::rotate_token(&state, &machine_id).await?))
}

async fn update_routing(
    State(state): State<AppState>,
    Path(machine_id): Path<String>,
    Json(req): Json<UpdateRoutingReq>,
) -> AppResult<Json<DispatchResult>> {
    Ok(Json(
        features::update_routing(&state, &machine_id, req).await?,
    ))
}

async fn remove(
    State(state): State<AppState>,
    Path(machine_id): Path<String>,
) -> AppResult<Json<Value>> {
    features::delete_machine(&state, &machine_id)?;
    Ok(Json(json!({ "deleted": true, "machine_id": machine_id })))
}

async fn sync(
    State(state): State<AppState>,
    Path(machine_id): Path<String>,
) -> AppResult<Json<DispatchResult>> {
    Ok(Json(
        features::dispatch_sync_nodes(&state, &machine_id, "manual sync").await?,
    ))
}

async fn force_report(
    State(state): State<AppState>,
    Path(machine_id): Path<String>,
) -> AppResult<Json<Value>> {
    let pushed = features::force_report(&state, &machine_id).await?;
    Ok(Json(json!({
        "machine_id": machine_id,
        "pushed": pushed,
    })))
}

async fn desired_state(
    State(state): State<AppState>,
    Path(machine_id): Path<String>,
) -> AppResult<Json<PanelMessage>> {
    let (revision, routing, nodes) = features::build_desired_state(&state, &machine_id)?;
    Ok(Json(PanelMessage::SyncNodes {
        revision,
        routing,
        nodes,
    }))
}
