//! Settings forms that integrations declare (payment gateways, sign-in providers): the
//! fields they need, and the rule for secrets the browser never gets back.

use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    Text,
    /// 密钥：不会回传给浏览器，留空保存表示不修改。
    Secret,
    Url,
    Textarea,
    Select,
}

#[derive(Debug, Clone, Serialize)]
pub struct FieldOption {
    pub value: &'static str,
    pub label: &'static str,
}

/// A setting a pluggable integration declares; the settings page builds its form from these.
#[derive(Debug, Clone, Serialize)]
pub struct FieldSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub required: bool,
    pub placeholder: &'static str,
    pub help: &'static str,
    pub default: &'static str,
    pub options: Vec<FieldOption>,
}

impl FieldSpec {
    fn new(key: &'static str, label: &'static str, kind: FieldKind) -> Self {
        Self {
            key,
            label,
            kind,
            required: false,
            placeholder: "",
            help: "",
            default: "",
            options: Vec::new(),
        }
    }
    pub fn text(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Text)
    }
    pub fn secret(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Secret)
    }
    pub fn url(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Url)
    }
    pub fn textarea(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Textarea)
    }
    pub fn select(
        key: &'static str,
        label: &'static str,
        options: &[(&'static str, &'static str)],
    ) -> Self {
        let mut f = Self::new(key, label, FieldKind::Select);
        f.options = options
            .iter()
            .map(|&(value, label)| FieldOption { value, label })
            .collect();
        f.default = options.first().map_or("", |o| o.0);
        f
    }
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
    pub fn placeholder(mut self, v: &'static str) -> Self {
        self.placeholder = v;
        self
    }
    pub fn help(mut self, v: &'static str) -> Self {
        self.help = v;
        self
    }
    pub fn default_value(mut self, v: &'static str) -> Self {
        self.default = v;
        self
    }
}

/// Fills in secrets left blank from `stored`, so the browser can save a form without
/// knowing them. Not when an address field changed: the secret could then be sent to a
/// server it was never meant for. `who` names the integration in the error.
pub fn keep_secrets(
    fields: &[FieldSpec],
    who: &str,
    stored: Option<&BTreeMap<String, String>>,
    config: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let get = |m: &BTreeMap<String, String>, k: &str| {
        m.get(k).map(|v| v.trim().to_string()).unwrap_or_default()
    };
    let moved = stored.is_some_and(|old| {
        fields
            .iter()
            .filter(|f| f.kind == FieldKind::Url)
            .any(|f| get(old, f.key) != get(config, f.key))
    });
    for f in fields.iter().filter(|f| f.kind == FieldKind::Secret) {
        if !get(config, f.key).is_empty() {
            continue;
        }
        let kept = stored.map(|old| get(old, f.key)).unwrap_or_default();
        if kept.is_empty() {
            continue;
        }
        if moved {
            return Err(format!("{who}：改了地址后，请重新填写{}", f.label));
        }
        config.insert(f.key.to_string(), kept);
    }
    Ok(())
}

/// Checks required fields and select values. Secrets must be filled in by now.
pub fn check_fields(
    fields: &[FieldSpec],
    who: &str,
    config: &BTreeMap<String, String>,
) -> Result<(), String> {
    for f in fields {
        let v = config.get(f.key).map(|v| v.trim()).unwrap_or("");
        if f.required && v.is_empty() {
            return Err(format!("{who}：请填写{}", f.label));
        }
        if f.kind == FieldKind::Select && !v.is_empty() && !f.options.iter().any(|o| o.value == v) {
            return Err(format!("{who}：{}的取值不对", f.label));
        }
        if f.kind == FieldKind::Url && !v.is_empty() && !is_http_url(v) {
            return Err(format!("{who}：{}要以 http:// 或 https:// 开头", f.label));
        }
    }
    Ok(())
}

pub fn is_http_url(s: &str) -> bool {
    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"));
    rest.is_some_and(|r| !r.is_empty() && !r.starts_with('/') && !r.contains(char::is_whitespace))
}
