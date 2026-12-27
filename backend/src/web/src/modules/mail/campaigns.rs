//! Mails to many users: drafts, who they go to, starting and pausing them.

use super::contracts::{
    Audience, AudienceOption, AudienceOptions, AudienceScope, CampaignAction, CampaignActionReq,
    CampaignView, SaveCampaignReq,
};
use super::outbox::MAIL_IS_OFF;
use super::templates::{campaign_variables, clean};
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};

const PER_MINUTE_MAX: i64 = 600;
const IDS_MAX: usize = 200;

fn check_audience(audience: &Audience) -> AppResult<()> {
    let picked = matches!(audience.scope, AudienceScope::Plans | AudienceScope::Groups);
    if picked && audience.ids.is_empty() {
        return Err(AppError::bad_request("请选择收件范围"));
    }
    if audience.ids.len() > IDS_MAX {
        return Err(AppError::bad_request("选的太多了"));
    }
    Ok(())
}

fn cleaned(req: SaveCampaignReq) -> AppResult<SaveCampaignReq> {
    check_audience(&req.audience)?;
    if !(1..=PER_MINUTE_MAX).contains(&req.per_minute) {
        return Err(AppError::bad_request(format!(
            "每分钟发送数量应为 1 到 {PER_MINUTE_MAX}"
        )));
    }
    Ok(SaveCampaignReq {
        content: clean(req.content, &campaign_variables())?,
        ..req
    })
}

fn require(state: &AppState, id: i64) -> AppResult<CampaignView> {
    state
        .mail
        .repo
        .campaigns()?
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| AppError::not_found("邮件不存在"))
}

pub fn list(state: &AppState) -> AppResult<Vec<CampaignView>> {
    state.mail.repo.campaigns()
}

pub fn audience_options(state: &AppState) -> AppResult<AudienceOptions> {
    let options = |list: Vec<(i64, String)>| {
        list.into_iter()
            .map(|(id, name)| AudienceOption { id, name })
            .collect()
    };
    Ok(AudienceOptions {
        plans: options(state.mail.repo.plans()?),
        groups: options(state.mail.repo.groups()?),
    })
}

pub fn count_audience(state: &AppState, audience: Audience) -> AppResult<i64> {
    check_audience(&audience)?;
    state.mail.repo.count_audience(&audience)
}

pub fn create(state: &AppState, req: SaveCampaignReq) -> AppResult<CampaignView> {
    let id = state.mail.repo.insert_campaign(&cleaned(req)?)?;
    require(state, id)
}

pub fn update(state: &AppState, id: i64, req: SaveCampaignReq) -> AppResult<CampaignView> {
    let req = cleaned(req)?;
    require(state, id)?;
    if !state.mail.repo.update_campaign(id, &req)? {
        return Err(AppError::conflict("已经开始发送，不能再修改"));
    }
    require(state, id)
}

pub fn delete(state: &AppState, id: i64) -> AppResult<()> {
    require(state, id)?;
    if !state.mail.repo.delete_campaign(id)? {
        return Err(AppError::conflict("正在发送，请先暂停"));
    }
    Ok(())
}

pub fn act(state: &AppState, id: i64, req: CampaignActionReq) -> AppResult<CampaignView> {
    let campaign = require(state, id)?;
    let repo = &state.mail.repo;
    if req.action != CampaignAction::Pause && !state.notify.repo().load()?.mail.enabled {
        return Err(AppError::bad_request(MAIL_IS_OFF));
    }
    match req.action {
        CampaignAction::Send => {
            let base = link_base(state, &req.origin)?;
            match repo.start_campaign(id, &campaign.content.subject, &campaign.audience, &base)? {
                None => return Err(AppError::conflict("这封邮件已经发送过了")),
                Some(0) => return Err(AppError::bad_request("没有符合条件的收件人")),
                Some(recipients) => tracing::info!(
                    event = "mail.campaign_started",
                    campaign_id = id,
                    recipients,
                    "mail campaign started"
                ),
            }
        }
        CampaignAction::Pause => {
            if !repo.pause_campaign(id, None)? {
                return Err(AppError::conflict("这封邮件没有在发送"));
            }
        }
        CampaignAction::Resume => {
            if !repo.resume_campaign(id)? {
                return Err(AppError::conflict("没有待发送的邮件"));
            }
        }
        CampaignAction::Retry => {
            if repo.requeue_failed(id)? == 0 || !repo.resume_campaign(id)? {
                return Err(AppError::conflict("没有可以重发的邮件"));
            }
        }
    }
    state.mail.wake.notify_one();
    require(state, id)
}

/// Where unsubscribe links lead: the public address in the payment settings, or else the
/// address the administrator has the panel open at.
fn link_base(state: &AppState, origin: &str) -> AppResult<String> {
    let public = state.payments.settings.load()?.public_url;
    let base = if public.trim().is_empty() {
        origin
    } else {
        &public
    };
    let base = base.trim().trim_end_matches('/');
    let valid = reqwest::Url::parse(base)
        .is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host());
    if !valid {
        return Err(AppError::bad_request("站点地址无效，无法生成退订链接"));
    }
    Ok(base.to_string())
}
