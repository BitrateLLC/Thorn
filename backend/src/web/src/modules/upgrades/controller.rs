use super::contracts::{MachineUpgrade, StartReq, UpgradeOverview};
use super::releases::{Checked, is_outdated};
use crate::AppState;
use crate::modules::iam::extractor::AuthPrincipal;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::response::Json;
use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/upgrades", get(overview).post(start))
        .route("/api/v1/upgrades/check", post(check))
}

/// The release and the machines the principal may read.
fn build(
    state: &AppState,
    principal: &AuthPrincipal,
    checked: Checked,
) -> AppResult<UpgradeOverview> {
    let latest = checked.latest.as_deref().unwrap_or_default();
    let machines = state
        .machines
        .list()?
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
        .map(|m| MachineUpgrade {
            supported: state.upgrades.is_supported(&m.machine_id),
            outdated: is_outdated(m.agent_version.as_deref().unwrap_or_default(), latest),
            job: state.upgrades.job(&m.machine_id),
            machine_id: m.machine_id,
        })
        .collect();
    Ok(UpgradeOverview {
        latest: checked.latest,
        checked_at: checked.at,
        check_error: checked.error,
        machines,
    })
}

async fn overview(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<UpgradeOverview>> {
    principal.require_scoped_admin("machines:read", "machines")?;
    let checked = state.upgrades.releases.current(&state.live);
    Ok(Json(build(&state, &principal, checked)?))
}

async fn check(
    State(state): State<AppState>,
    principal: AuthPrincipal,
) -> AppResult<Json<UpgradeOverview>> {
    principal.require_scoped_admin("machines:update", "machines")?;
    let checked = state.upgrades.releases.refresh().await;
    Ok(Json(build(&state, &principal, checked)?))
}

/// Upgrades the machines to the newest release. The release is the panel's to choose, not
/// the caller's.
async fn start(
    State(state): State<AppState>,
    principal: AuthPrincipal,
    Json(req): Json<StartReq>,
) -> AppResult<Json<UpgradeOverview>> {
    principal.require_scoped_admin("machines:update", "machines")?;
    for machine_id in &req.machine_ids {
        let machine = state.machines.get(machine_id)?;
        principal.require_admin_with_ctx(
            "machines:update",
            "machines",
            machine.as_ref().and_then(|m| m.region.as_deref()),
            Some(machine_id),
        )?;
        if machine.is_none() {
            return Err(AppError::not_found(format!(
                "machine '{machine_id}' not found"
            )));
        }
    }
    let mut checked = state.upgrades.releases.current(&state.live);
    if checked.latest.is_none() {
        checked = state.upgrades.releases.refresh().await;
    }
    let Some(version) = checked.latest.clone() else {
        return Err(AppError::conflict(format!(
            "无法获取 Rose 最新版本：{}",
            checked.error.as_deref().unwrap_or("未知错误")
        )));
    };
    state.upgrades.start(&state, req.machine_ids, &version);
    Ok(Json(build(&state, &principal, checked)?))
}
