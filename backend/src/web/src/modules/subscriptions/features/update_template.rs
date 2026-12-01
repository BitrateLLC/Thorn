use super::common::VALID_TEMPLATE_CLIENTS;
use crate::AppState;
use crate::modules::subscriptions::contracts::{SubTemplateView, UpdateTemplateReq};
use crate::shared::errors::{AppError, AppResult};

pub fn update_template(
    state: &AppState,
    client_type: &str,
    req: UpdateTemplateReq,
) -> AppResult<SubTemplateView> {
    let ct = client_type.trim().to_ascii_lowercase();
    if !VALID_TEMPLATE_CLIENTS.contains(&ct.as_str()) {
        return Err(AppError::bad_request(
            "仅支持 mihomo / singbox / surge 模板自定义",
        ));
    }
    if req.name.trim().is_empty() || req.content.trim().is_empty() {
        return Err(AppError::bad_request("模板名称与内容不能为空"));
    }
    let saved = state
        .subscriptions
        .upsert_template(&ct, req.name.trim(), &req.content)?;
    Ok(SubTemplateView {
        client_type: saved.client_type,
        name: saved.name,
        content: saved.content,
        is_custom: true,
        updated_at: Some(saved.updated_at),
    })
}
