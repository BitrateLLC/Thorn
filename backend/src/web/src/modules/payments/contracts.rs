use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 管理员配置的一个支付渠道（含密钥，只存服务端）。
///
/// 同一种网关可以配多个渠道，例如两个易支付渠道分别走支付宝和微信。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentChannel {
    /// 渠道代码：订单里的 `payment_provider`，也是回调地址的最后一段。
    pub code: String,
    /// 网关类型，对应 [`super::gateway::GatewayMeta::kind`]。
    pub kind: String,
    /// 显示给用户的名称。
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub enabled: bool,
    /// 网关字段，键为 [`FieldSpec::key`]。
    #[serde(default)]
    pub config: BTreeMap<String, String>,
}

impl PaymentChannel {
    pub fn get(&self, key: &str) -> &str {
        self.config.get(key).map(|v| v.trim()).unwrap_or("")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PaymentSettings {
    /// 面板对外的地址，例如 `https://panel.example.com`。
    /// 支付完成后的跳转地址和支付回调地址都由它拼出来。
    pub public_url: String,
    /// 按顺序显示在用户的下单页。
    pub channels: Vec<PaymentChannel>,
}

impl Default for PaymentSettings {
    fn default() -> Self {
        Self {
            public_url: String::new(),
            channels: vec![PaymentChannel {
                code: "manual".into(),
                kind: "manual".into(),
                name: "人工确认".into(),
                description: String::new(),
                enabled: true,
                config: BTreeMap::new(),
            }],
        }
    }
}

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

/// 网关声明的配置字段，设置页按它生成表单。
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

/// 一种网关的说明，设置页据此列出可添加的支付方式。
#[derive(Debug, Clone, Serialize)]
pub struct GatewayMeta {
    pub kind: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub docs_url: &'static str,
    /// 需要支付平台回调本面板（因此必须填写站点公网地址）。
    pub uses_webhook: bool,
    /// 配置回调时的提示，例如要在对方后台勾选哪些事件。
    pub webhook_help: &'static str,
    /// 只支持这些货币；为空表示不限。
    pub currencies: Vec<&'static str>,
    pub fields: Vec<FieldSpec>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PaymentChannelView {
    pub code: String,
    pub kind: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    /// 非密钥字段。
    pub config: BTreeMap<String, String>,
    /// 已保存了值的密钥字段。
    pub secrets_set: Vec<String>,
    /// 需要填到支付平台后台的回调地址；未填站点地址或网关不需要回调时为空。
    pub webhook_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PaymentSettingsView {
    pub public_url: String,
    pub channels: Vec<PaymentChannelView>,
    pub gateways: Vec<GatewayMeta>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct UpdatePaymentSettingsReq {
    pub public_url: String,
    pub channels: Vec<PaymentChannel>,
}
