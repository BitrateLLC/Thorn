use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct PanelConfig {
    pub bind: String,
    pub db_path: PathBuf,
    pub static_dir: Option<PathBuf>,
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

        Self {
            bind,
            db_path,
            static_dir,
        }
    }
}
