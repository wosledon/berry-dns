use serde::Deserialize;

#[derive(Debug, Deserialize, Clone)]
pub struct Upstream {
    pub servers: Vec<String>,
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct CacheConfig {
    pub size: Option<usize>,
    pub enable_negative: Option<bool>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub bind: Vec<String>,
    pub upstream: Option<Upstream>,
    pub authority: Option<serde_json::Value>,
    pub cache: Option<CacheConfig>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind: vec!["127.0.0.1:5353".to_string()],
            upstream: Some(Upstream { servers: vec!["8.8.8.8:53".to_string()], timeout_ms: Some(2000) }),
            authority: None,
            cache: Some(CacheConfig { size: Some(10000), enable_negative: Some(true) }),
        }
    }
}
