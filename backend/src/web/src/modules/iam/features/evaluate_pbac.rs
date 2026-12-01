use super::common::{load_group_grants, load_subject};
use crate::AppState;
use crate::modules::iam::contracts::EvaluatePbacReq;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::pbac::{self, EvalContext, EvalDecision, SubjectContext};

pub fn evaluate_pbac(state: &AppState, req: EvaluatePbacReq) -> AppResult<EvalDecision> {
    let action = req.action.trim();
    if action.is_empty() {
        return Err(AppError::bad_request("action must not be empty"));
    }
    let resource = if req.resource.trim().is_empty() {
        "*"
    } else {
        req.resource.trim()
    };

    let subject = if let Some(uid) = req.user_id {
        let user = state.iam.require_user(uid)?;
        let group = state.iam.require_group(user.group_id)?;
        load_subject(state, &user, &group)?
    } else if let Some(gid) = req.group_id {
        let group = state.iam.require_group(gid)?;
        let grants = load_group_grants(state, group.id)?;
        let statements = serde_json::from_str(&group.policies_json).unwrap_or_default();
        SubjectContext {
            user_id: 0,
            username: format!("group:{}", group.slug),
            group_id: group.id,
            group_slug: group.slug.clone(),
            group_is_admin: group.is_admin,
            user_enabled: true,
            group_enabled: group.enabled,
            grants,
            statements,
        }
    } else {
        return Err(AppError::bad_request(
            "must provide either user_id or group_id",
        ));
    };

    Ok(pbac::evaluate(
        &subject,
        &EvalContext {
            action,
            resource,
            scope: req
                .scope
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
            region: req
                .region
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
            resource_id: req
                .resource_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
            client_ip: req
                .client_ip
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
        },
    ))
}
