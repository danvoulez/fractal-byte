//! App registry config file (config/apps.yaml) — read/write/query.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Root config structure.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppRegistry {
    #[serde(default)]
    pub apps: Vec<AppConfig>,
}

/// A registered application.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub cors_origins: Vec<String>,
    #[serde(default)]
    pub rate_limit: Option<RateLimitConfig>,
    #[serde(default)]
    pub tenants: Vec<TenantConfig>,
}

/// Rate limit overrides.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimitConfig {
    #[serde(default = "default_rpm")]
    pub rpm: u32,
    #[serde(default = "default_burst")]
    pub burst: u32,
}

fn default_rpm() -> u32 { 100 }
fn default_burst() -> u32 { 50 }

/// A tenant within an app.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TenantConfig {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub cors_origins: Vec<String>,
    #[serde(default)]
    pub rate_limit: Option<RateLimitConfig>,
    #[serde(default)]
    pub clients: Vec<ClientConfig>,
}

/// A client (bearer token holder) within a tenant.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientConfig {
    pub id: String,
    pub token: String,
    #[serde(default)]
    pub allowed_kids: Vec<String>,
    #[serde(default)]
    pub note: String,
}

impl AppRegistry {
    /// Load from a YAML file. Returns empty registry if file doesn't exist.
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self { apps: vec![] });
        }
        let content = fs::read_to_string(path)
            .map_err(|e| format!("read {}: {e}", path.display()))?;
        serde_yaml::from_str(&content)
            .map_err(|e| format!("parse {}: {e}", path.display()))
    }

    /// Save to a YAML file.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create dir {}: {e}", parent.display()))?;
        }
        let content = serde_yaml::to_string(self)
            .map_err(|e| format!("serialize: {e}"))?;
        fs::write(path, content)
            .map_err(|e| format!("write {}: {e}", path.display()))
    }

    /// Find an app by ID.
    pub fn find_app(&self, app_id: &str) -> Option<&AppConfig> {
        self.apps.iter().find(|a| a.id == app_id)
    }

    /// Find an app by ID (mutable).
    pub fn find_app_mut(&mut self, app_id: &str) -> Option<&mut AppConfig> {
        self.apps.iter_mut().find(|a| a.id == app_id)
    }
}

impl AppConfig {
    /// Find a tenant by ID.
    pub fn find_tenant(&self, tenant_id: &str) -> Option<&TenantConfig> {
        self.tenants.iter().find(|t| t.id == tenant_id)
    }

    /// Find a tenant by ID (mutable).
    pub fn find_tenant_mut(&mut self, tenant_id: &str) -> Option<&mut TenantConfig> {
        self.tenants.iter_mut().find(|t| t.id == tenant_id)
    }
}

impl TenantConfig {
    /// Find a client by ID.
    pub fn find_client(&self, client_id: &str) -> Option<&ClientConfig> {
        self.clients.iter().find(|c| c.id == client_id)
    }
}

/// Default config file path relative to project root.
#[allow(dead_code)]
pub fn default_config_path() -> PathBuf {
    PathBuf::from("config/apps.yaml")
}

/// Generate a random bearer token.
pub fn generate_token() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: [u8; 24] = rng.gen();
    format!("ubl-{}", hex::encode(bytes))
}
