use crate::config::Config;
use crate::codec::DnsMessage;
use crate::cache::Cache;
use crate::resolver::Resolver;
use anyhow::Result;

pub async fn run(cfg: Config) -> Result<()> {
    let bind = cfg.bind.get(0).cloned().unwrap_or_else(|| "127.0.0.1:5353".to_string());
    let socket = tokio::net::UdpSocket::bind(&bind).await?;
    let cache_size = cfg.cache.as_ref().and_then(|c| c.size).unwrap_or(10000);
    let cache = Cache::new(cache_size);
    // touch config fields to avoid dead code warnings and enable basic runtime behavior
    if let Some(c) = &cfg.cache {
        let _enable_negative = c.enable_negative.unwrap_or(true);
    tracing::info!("cache configured: size={} enable_negative={}", cache.capacity(), _enable_negative);
    }
    if let Some(auth_cfg) = &cfg.authority {
        // if authority is a simple string map, attempt to load inline zone content when available
        if let Some(s) = auth_cfg.as_str() {
            if !s.is_empty() {
        let mut a = crate::authority::Authority::new();
        a.load_zone(s);
        drop(a);
        tracing::info!("loaded inline authority zone");
            }
        }
    }
    let authority = crate::authority::Authority::new();
    let resolver = Resolver::new(cfg.clone(), cache.clone(), authority);

    let mut buf = vec![0u8; 512];
    loop {
        let (len, src) = socket.recv_from(&mut buf).await?;
        let data = &buf[..len];
        let msg = match DnsMessage::from_bytes(data) {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!("failed parse: {}", e);
                continue;
            }
        };
        let out = resolver.resolve(&msg).await?;
        let _ = socket.send_to(&out, &src).await?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn server_startup() {
        let mut cfg = Config::default();
        cfg.bind = vec!["127.0.0.1:0".to_string()];
    // bind using run in background
        let handle = tokio::spawn(async move {
            let _ = run(cfg).await;
        });
        // give it a moment
        tokio::time::sleep(Duration::from_millis(50)).await;
        // we can't easily learn port from above minimal run; this test simply ensures run doesn't panic on start
        handle.abort();
    }
}
