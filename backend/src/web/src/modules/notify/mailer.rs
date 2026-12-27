//! SMTP delivery over rustls (ring) with the bundled Mozilla root certificates.

use super::contracts::{MailSecurity, MailSettings};
use lettre::message::header::{ContentType, HeaderName, HeaderValue};
use lettre::message::{Mailbox, Message, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use std::time::Duration;

const SMTP_TIMEOUT: Duration = Duration::from_secs(20);

/// Checks the parts of the settings needed to send, in words for the settings page.
pub fn validate(cfg: &MailSettings) -> Result<(), String> {
    if cfg.host.trim().is_empty() {
        return Err("请填写 SMTP 主机".into());
    }
    if cfg.port == 0 {
        return Err("SMTP 端口无效".into());
    }
    sender(cfg)?;
    Ok(())
}

fn sender(cfg: &MailSettings) -> Result<Mailbox, String> {
    let address = cfg.from_address.trim();
    if address.is_empty() {
        return Err("请填写发件人地址".into());
    }
    let address = address
        .parse()
        .map_err(|_| format!("发件人地址「{address}」格式不正确"))?;
    let name = cfg.from_name.trim();
    Ok(Mailbox::new(
        (!name.is_empty()).then(|| name.to_string()),
        address,
    ))
}

pub enum Body {
    Text(String),
    /// `text` is the same for programs that do not show HTML.
    Html {
        html: String,
        text: String,
    },
}

pub struct Outgoing {
    pub to: String,
    pub subject: String,
    pub body: Body,
    /// Address for the unsubscribe button of mail programs (RFC 8058).
    pub unsubscribe: Option<String>,
}

pub async fn send(cfg: &MailSettings, mail: Outgoing) -> Result<(), String> {
    validate(cfg)?;
    let to = &mail.to;
    let to: Mailbox = to
        .trim()
        .parse()
        .map_err(|_| format!("收件地址「{}」格式不正确", to.trim()))?;
    let mut message = Message::builder()
        .from(sender(cfg)?)
        .to(to)
        .subject(mail.subject);
    if let Some(url) = mail.unsubscribe {
        for (name, value) in [
            ("List-Unsubscribe", format!("<{url}>")),
            (
                "List-Unsubscribe-Post",
                "List-Unsubscribe=One-Click".to_string(),
            ),
        ] {
            let name = HeaderName::new_from_ascii_str(name);
            message = message.raw_header(HeaderValue::new(name, value));
        }
    }
    let message = match mail.body {
        Body::Text(text) => message.header(ContentType::TEXT_PLAIN).body(text),
        Body::Html { html, text } => {
            message.multipart(MultiPart::alternative_plain_html(text, html))
        }
    }
    .map_err(|e| format!("邮件内容无效: {e}"))?;

    let host = cfg.host.trim();
    let builder = match cfg.security {
        MailSecurity::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(host),
        MailSecurity::Starttls => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host),
        MailSecurity::None => Ok(AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(
            host,
        )),
    }
    .map_err(|e| format!("SMTP 主机无效: {}", error_chain(&e)))?;
    let mut builder = builder.port(cfg.port).timeout(Some(SMTP_TIMEOUT));
    if !cfg.username.trim().is_empty() {
        builder = builder.credentials(Credentials::new(
            cfg.username.trim().to_string(),
            cfg.password.clone(),
        ));
    }
    builder
        .build()
        .send(message)
        .await
        .map(|_| ())
        .map_err(|e| error_chain(&e))
}

/// lettre's top-level errors are terse ("Connection error"); the causes say what happened.
fn error_chain(err: &dyn std::error::Error) -> String {
    let mut out = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        let text = cause.to_string();
        if !out.contains(&text) {
            out.push_str(": ");
            out.push_str(&text);
        }
        source = cause.source();
    }
    out
}
