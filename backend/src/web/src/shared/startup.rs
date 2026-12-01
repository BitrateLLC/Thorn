use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct PanelConfig {
    pub bind: String,
    pub db_path: PathBuf,
    pub static_dir: Option<PathBuf>,
    pub trust_proxy: bool,
    pub allow_register: bool,
}

impl PanelConfig {
    pub fn from_env() -> Self {
        let bind = std::env::var("THORN_BIND").unwrap_or_else(|_| "0.0.0.0:8080".to_string());
        let db_path = std::env::var("THORN_DB_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("data/thorn.db"));
        let static_dir = std::env::var("THORN_STATIC_DIR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        let trust_proxy = env_bool("THORN_TRUST_PROXY", false);
        let allow_register = env_bool("THORN_ALLOW_REGISTER", false);

        Self {
            bind,
            db_path,
            static_dir,
            trust_proxy,
            allow_register,
        }
    }
}

pub fn env_bool(key: &str, default: bool) -> bool {
    match std::env::var(key) {
        Ok(val) => match val.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => default,
        },
        Err(_) => default,
    }
}
