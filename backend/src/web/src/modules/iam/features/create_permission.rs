use super::common::{is_valid_permission_code, permission_to_view};
use crate::AppState;
use crate::modules::iam::contracts::{CreatePermissionReq, PermissionView};
use crate::shared::errors::{AppError, AppResult};

pub fn create_permission(state: &AppState, req: CreatePermissionReq) -> AppResult<PermissionView> {
    let code = req.code.trim().to_ascii_lowercase();
    if !is_valid_permission_code(&code) {
        return Err(AppError::bad_request(
            "权限标识格式须为 resource:action（仅限小写字母、数字、'-'、'_'、':'）",
        ));
    }
    let name = req.name.trim().to_string();
    let resource = req.resource.trim().to_ascii_lowercase();
    let action = req.action.trim().to_ascii_lowercase();
    if name.is_empty() || resource.is_empty() || action.is_empty() {
        return Err(AppError::bad_request("权限名称、资源与操作不能为空"));
    }
    if state.iam.get_permission_by_code(&code)?.is_some() {
        return Err(AppError::conflict(format!(
            "permission '{code}' already exists"
        )));
    }

    let category = req.category.trim().to_ascii_lowercase();
    let category = if category.is_empty() {
        "custom".to_string()
    } else {
        category
    };
    let created = state.iam.create_permission(
        &code,
        &name,
        &resource,
        &action,
        &category,
        req.description.trim(),
    )?;
    Ok(permission_to_view(created))
}
