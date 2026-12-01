use super::common::VALID_TEMPLATE_CLIENTS;
use crate::AppState;
use crate::modules::subscriptions::contracts::SubTemplateView;
use crate::modules::subscriptions::renderer::default_template;
use crate::shared::errors::AppResult;
use std::collections::HashMap;

pub fn list_templates(state: &AppState) -> AppResult<Vec<SubTemplateView>> {
    let custom_map: HashMap<String, _> = state
        .subscriptions
        .list_templates()?
        .into_iter()
        .map(|t| (t.client_type.clone(), t))
        .collect();
    let mut out = Vec::new();
    for &ct in VALID_TEMPLATE_CLIENTS {
        if let Some(custom) = custom_map.get(ct) {
            out.push(SubTemplateView {
                client_type: ct.to_string(),
                name: custom.name.clone(),
                content: custom.content.clone(),
                is_custom: true,
                updated_at: Some(custom.updated_at),
            });
        } else if let Some((def_name, def_content)) = default_template(ct) {
            out.push(SubTemplateView {
                client_type: ct.to_string(),
                name: def_name.to_string(),
                content: def_content.to_string(),
                is_custom: false,
                updated_at: None,
            });
        }
    }
    Ok(out)
}
