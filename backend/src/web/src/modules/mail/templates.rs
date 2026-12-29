//! The panel's own mails with their built-in texts, and the administrators' templates.

use super::contracts::{
    MailContent, MailFormat, MailTemplateView, SaveTemplateReq, SystemTemplateView, TemplatesView,
    VariableView,
};
use super::render;
use crate::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::text::required_text;

const SUBJECT_MAX: usize = 200;
const BODY_MAX: usize = 100_000;
const NAME_MAX: usize = 50;

/// A mail the panel sends by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemMail {
    Code,
    Expiry,
    TicketReply,
    InstanceReady,
    InstanceExpiry,
    InstanceStopped,
    InstanceDeleteSoon,
    InstanceDeleted,
    InstanceSlowed,
    RenewFailed,
}

pub const SYSTEM_MAILS: [SystemMail; 10] = [
    SystemMail::Code,
    SystemMail::Expiry,
    SystemMail::TicketReply,
    SystemMail::InstanceReady,
    SystemMail::InstanceExpiry,
    SystemMail::InstanceStopped,
    SystemMail::InstanceDeleteSoon,
    SystemMail::InstanceDeleted,
    SystemMail::InstanceSlowed,
    SystemMail::RenewFailed,
];

const INSTANCE: VariableView = var("instance", "云主机名称", "web-1");

const fn var(name: &'static str, label: &'static str, sample: &'static str) -> VariableView {
    VariableView {
        name,
        label,
        sample,
    }
}

const SITE: VariableView = var("site", "站点名称", "Thorn");
const NAME: VariableView = var("name", "用户昵称", "Alice");

impl SystemMail {
    pub fn code(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Expiry => "expiry",
            Self::TicketReply => "ticket_reply",
            Self::InstanceReady => "instance_ready",
            Self::InstanceExpiry => "instance_expiry",
            Self::InstanceStopped => "instance_stopped",
            Self::InstanceDeleteSoon => "instance_delete_soon",
            Self::InstanceDeleted => "instance_deleted",
            Self::InstanceSlowed => "instance_slowed",
            Self::RenewFailed => "renew_failed",
        }
    }

    pub fn parse(code: &str) -> AppResult<Self> {
        SYSTEM_MAILS
            .into_iter()
            .find(|m| m.code() == code)
            .ok_or_else(|| AppError::not_found("没有这种系统邮件"))
    }

    fn name(self) -> &'static str {
        match self {
            Self::Code => "邮箱验证码",
            Self::Expiry => "订阅到期提醒",
            Self::TicketReply => "工单回复通知",
            Self::InstanceReady => "云主机开通通知",
            Self::InstanceExpiry => "云主机到期提醒",
            Self::InstanceStopped => "云主机停用通知",
            Self::InstanceDeleteSoon => "云主机删除提醒",
            Self::InstanceDeleted => "云主机删除通知",
            Self::InstanceSlowed => "云主机流量用完通知",
            Self::RenewFailed => "自动续费失败通知",
        }
    }

    pub fn variables(self) -> Vec<VariableView> {
        match self {
            Self::Code => vec![
                SITE,
                var("action", "操作", "注册账户"),
                var("code", "验证码", "123456"),
                var("minutes", "有效分钟数", "10"),
            ],
            Self::Expiry => vec![
                SITE,
                NAME,
                var("plan", "套餐名称", "标准套餐"),
                var("expires_at", "到期时间", "2030-01-01 12:00"),
                var("days", "剩余天数", "3"),
            ],
            Self::TicketReply => vec![
                SITE,
                NAME,
                var("ticket", "工单标题", "无法连接节点"),
                var("reply", "回复内容", "请更新订阅后再试。"),
            ],
            Self::InstanceReady => vec![
                SITE,
                NAME,
                INSTANCE,
                var("image", "系统", "Debian 12"),
                var("ip", "IP 地址", "192.0.2.10"),
                var("login", "登录用户", "root"),
            ],
            Self::InstanceExpiry => vec![
                SITE,
                NAME,
                INSTANCE,
                var("expires_at", "到期时间", "2030-01-01 12:00"),
                var("days", "剩余天数", "3"),
            ],
            Self::InstanceStopped => vec![
                SITE,
                NAME,
                INSTANCE,
                var("expires_at", "到期时间", "2030-01-01 12:00"),
                var("keep", "数据保留说明", "数据保留到 2030-01-08 12:00"),
            ],
            Self::InstanceDeleteSoon => vec![
                SITE,
                NAME,
                INSTANCE,
                var("delete_at", "删除时间", "2030-01-08 12:00"),
            ],
            Self::InstanceDeleted => vec![SITE, NAME, INSTANCE],
            Self::InstanceSlowed => vec![
                SITE,
                NAME,
                INSTANCE,
                var("traffic", "本月流量", "1000 GB"),
                var("reset_at", "流量重置时间", "2030-01-01 12:00"),
            ],
            Self::RenewFailed => vec![
                SITE,
                NAME,
                INSTANCE,
                var("amount", "续费金额", "30.00 CNY"),
                var("expires_at", "到期时间", "2030-01-01 12:00"),
            ],
        }
    }

    /// Without it the mail would be useless.
    fn required(self) -> Option<&'static str> {
        (self == Self::Code).then_some("code")
    }

    pub fn built_in(self) -> MailContent {
        let (subject, body) = match self {
            Self::Code => (
                "【{{site}}】{{action}}验证码：{{code}}",
                "你正在{{action}}，验证码是：\n\n    {{code}}\n\n验证码 {{minutes}} 分钟内有效，请勿告诉他人。\n如果这不是你本人的操作，请忽略这封邮件。\n\n— {{site}}\n",
            ),
            Self::Expiry => (
                "【{{site}}】你的订阅将在 {{days}} 天后到期",
                "{{name}}：\n\n你的「{{plan}}」将于 {{expires_at}} 到期（剩余约 {{days}} 天）。\n到期后将无法继续使用，请及时续费。\n\n—— {{site}}\n",
            ),
            Self::TicketReply => (
                "【{{site}}】你的工单有新回复：{{ticket}}",
                "{{name}}：\n\n你的工单「{{ticket}}」有新回复：\n\n{{reply}}\n\n登录用户中心即可查看和回复。\n\n—— {{site}}\n",
            ),
            Self::InstanceReady => (
                "【{{site}}】云主机「{{instance}}」已开通",
                "{{name}}：\n\n你的云主机「{{instance}}」已经开通。\n\nIP 地址：{{ip}}\n系统：{{image}}\n登录用户：{{login}}\n\n登录密码请到用户中心的「云主机」里查看。\n\n—— {{site}}\n",
            ),
            Self::InstanceExpiry => (
                "【{{site}}】云主机「{{instance}}」将在 {{days}} 天后到期",
                "{{name}}：\n\n你的云主机「{{instance}}」将于 {{expires_at}} 到期（剩余约 {{days}} 天）。\n到期后会关机停用，请及时续费。\n\n—— {{site}}\n",
            ),
            Self::InstanceStopped => (
                "【{{site}}】云主机「{{instance}}」已到期停用",
                "{{name}}：\n\n你的云主机「{{instance}}」已于 {{expires_at}} 到期，现在已经关机停用。\n{{keep}}，续费后会自动恢复运行。\n\n—— {{site}}\n",
            ),
            Self::InstanceDeleteSoon => (
                "【{{site}}】云主机「{{instance}}」即将删除",
                "{{name}}：\n\n你的云主机「{{instance}}」到期后一直没有续费，将于 {{delete_at}} 删除。\n删除后数据和备份都无法找回，需要保留请尽快续费。\n\n—— {{site}}\n",
            ),
            Self::InstanceDeleted => (
                "【{{site}}】云主机「{{instance}}」已删除",
                "{{name}}：\n\n你的云主机「{{instance}}」到期后没有续费，现已删除，数据无法找回。\n\n—— {{site}}\n",
            ),
            Self::InstanceSlowed => (
                "【{{site}}】云主机「{{instance}}」本月流量已用完",
                "{{name}}：\n\n你的云主机「{{instance}}」本月的 {{traffic}} 流量已经用完，网速会受限，{{reset_at}} 恢复。\n\n—— {{site}}\n",
            ),
            Self::RenewFailed => (
                "【{{site}}】余额不足，云主机「{{instance}}」没有自动续费",
                "{{name}}：\n\n你的云主机「{{instance}}」续费需要 {{amount}}，余额不够，没有续上。\n它将于 {{expires_at}} 到期，充值后会自动再试。\n\n—— {{site}}\n",
            ),
        };
        MailContent {
            subject: subject.into(),
            body: body.into(),
            format: MailFormat::Text,
        }
    }
}

/// What mails to many users may use.
pub fn campaign_variables() -> Vec<VariableView> {
    vec![
        SITE,
        NAME,
        var("username", "用户名", "alice"),
        var("email", "邮箱", "alice@example.com"),
        var(
            "unsubscribe",
            "退订链接",
            "https://example.com/unsubscribe/sample",
        ),
    ]
}

/// Checks lengths and that only `variables` are used.
pub fn clean(content: MailContent, variables: &[VariableView]) -> AppResult<MailContent> {
    let subject = required_text(&content.subject, "主题", SUBJECT_MAX)?;
    // Not trimmed: the layout is the author's.
    required_text(&content.body, "正文", BODY_MAX)?;
    for name in render::variables(&subject)
        .into_iter()
        .chain(render::variables(&content.body))
    {
        if !variables.iter().any(|v| v.name == name) {
            return Err(AppError::bad_request(format!(
                "这封邮件不支持变量 {{{{{name}}}}}"
            )));
        }
    }
    Ok(MailContent { subject, ..content })
}

pub fn list(state: &AppState) -> AppResult<TemplatesView> {
    let system = SYSTEM_MAILS
        .into_iter()
        .map(|mail| {
            let own = state.mail.repo.system_template(mail.code())?;
            Ok(SystemTemplateView {
                code: mail.code(),
                name: mail.name(),
                customized: own.is_some(),
                content: own.unwrap_or_else(|| mail.built_in()),
                variables: mail.variables(),
            })
        })
        .collect::<AppResult<_>>()?;
    Ok(TemplatesView {
        system,
        custom: state.mail.repo.custom_templates()?,
        variables: campaign_variables(),
    })
}

pub fn save_system(state: &AppState, code: &str, content: MailContent) -> AppResult<()> {
    let mail = SystemMail::parse(code)?;
    let content = clean(content, &mail.variables())?;
    if let Some(name) = mail.required()
        && !render::variables(&content.body).contains(&name)
    {
        return Err(AppError::bad_request(format!("正文里要有 {{{{{name}}}}}")));
    }
    state
        .mail
        .repo
        .save_system_template(mail.code(), mail.name(), &content)
}

/// Goes back to the built-in text.
pub fn restore_system(state: &AppState, code: &str) -> AppResult<()> {
    let mail = SystemMail::parse(code)?;
    state.mail.repo.delete_system_template(mail.code())
}

fn cleaned(req: SaveTemplateReq) -> AppResult<(String, MailContent)> {
    Ok((
        required_text(&req.name, "模板名称", NAME_MAX)?,
        clean(req.content, &campaign_variables())?,
    ))
}

pub fn create(state: &AppState, req: SaveTemplateReq) -> AppResult<MailTemplateView> {
    let (name, content) = cleaned(req)?;
    let id = state.mail.repo.insert_template(&name, &content)?;
    require(state, id)
}

pub fn update(state: &AppState, id: i64, req: SaveTemplateReq) -> AppResult<MailTemplateView> {
    let (name, content) = cleaned(req)?;
    require(state, id)?;
    state.mail.repo.update_template(id, &name, &content)?;
    require(state, id)
}

pub fn delete(state: &AppState, id: i64) -> AppResult<()> {
    require(state, id)?;
    state.mail.repo.delete_template(id)
}

fn require(state: &AppState, id: i64) -> AppResult<MailTemplateView> {
    state
        .mail
        .repo
        .custom_templates()?
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| AppError::not_found("模板不存在"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_texts_only_use_their_variables() {
        for mail in SYSTEM_MAILS {
            clean(mail.built_in(), &mail.variables()).unwrap();
        }
        let content = MailContent {
            subject: "x".into(),
            body: "{{code}}".into(),
            format: MailFormat::Text,
        };
        let err = clean(content, &campaign_variables()).unwrap_err();
        assert_eq!(err.to_string(), "这封邮件不支持变量 {{code}}");
    }
}
