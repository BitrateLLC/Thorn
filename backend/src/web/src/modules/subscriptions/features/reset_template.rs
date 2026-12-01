use crate::AppState;
use crate::modules::subscriptions::contracts::SubTemplateView;
use crate::modules::subscriptions::renderer::default_template;
use crate::shared::errors::{AppError, AppResult};

pub fn reset_template(state: &AppState, client_type: &str) -> AppResult<SubTemplateView> {
    let ct = client_type.trim().to_ascii_lowercase();
    let Some((def_name, def_content)) = default_template(&ct) else {
        return Err(AppError::bad_request(
            "仅支持 mihomo / singbox / surge 模板重置",
        ));
    };
    state.subscriptions.delete_template(&ct)?;
    Ok(SubTemplateView {
        client_type: ct,
        name: def_name.to_string(),
        content: def_content.to_string(),
        is_custom: false,
        updated_at: None,
    })
}
