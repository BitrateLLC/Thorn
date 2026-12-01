use super::common::permission_to_view;
use crate::AppState;
use crate::modules::iam::contracts::PermissionView;
use crate::shared::errors::AppResult;

pub fn list_permissions(state: &AppState) -> AppResult<Vec<PermissionView>> {
    Ok(state
        .iam
        .list_permissions()?
        .into_iter()
        .map(permission_to_view)
        .collect())
}
