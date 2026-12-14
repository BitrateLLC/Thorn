use crate::AppState;
use crate::shared::errors::AppResult;
use crate::shared::pbac::{self, Effect, PermissionGrant, PolicyStatement};

/// Recomputes every group's admin flag from its own rules.
///
/// Whether a group is an admin group used to be a separate checkbox, which could
/// disagree with its "进入管理后台" permission. It is now derived on every save; this
/// brings groups saved before that in line. Returns how many groups changed.
pub fn sync_admin_groups(state: &AppState) -> AppResult<usize> {
    let all_grants = state.iam.list_all_grants()?;
    let mut changed = 0;
    for group in state.iam.list_groups()? {
        let grants: Vec<PermissionGrant> = all_grants
            .get(&group.id)
            .map(|list| {
                list.iter()
                    .filter_map(|g| {
                        Some(PermissionGrant {
                            code: g.permission_code.clone(),
                            effect: Effect::parse(&g.effect)?,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let policies: Vec<PolicyStatement> =
            serde_json::from_str(&group.policies_json).unwrap_or_default();
        let is_admin = pbac::grants_admin_entry(&grants, &policies);
        if is_admin != group.is_admin {
            state.iam.set_group_admin(group.id, is_admin)?;
            tracing::info!(
                event = "iam.admin_flag_synced",
                group = %group.slug,
                is_admin,
                "admin group flag now follows the admin:access permission"
            );
            changed += 1;
        }
    }
    Ok(changed)
}
