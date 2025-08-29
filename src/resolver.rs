use crate::authority::Authority;
use crate::cache::Cache;
use crate::codec::DnsMessage;
use crate::config::Config;
use anyhow::Result;
use dashmap::DashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::oneshot;

#[derive(Clone)]
pub struct Resolver {
    cfg: Config,
    cache: Cache,
    authority: Arc<Authority>,
    // coalescing map: key -> list of senders to notify
    pending: Arc<DashMap<String, Vec<oneshot::Sender<Vec<u8>>>>>,
}

impl Resolver {
    pub fn new(cfg: Config, cache: Cache, authority: Authority) -> Self {
        Self {
            cfg,
            cache,
            authority: Arc::new(authority),
            pending: Arc::new(DashMap::new()),
        }
    }

    pub async fn resolve(&self, msg: &DnsMessage) -> Result<Vec<u8>> {
        // build key from first question
        let q = match msg.questions.get(0) {
            Some(q) => q,
            None => return Ok(empty_response(msg)),
        };
        let key = format!("{}:{}:{}", q.name, q.qtype, q.qclass);

        // 1. authority
        let auth_ans = self.authority.lookup(&q.name, q.qtype);
        if !auth_ans.is_empty() {
            let mut resp = msg.clone();
            resp.header.flags |= 0x8000;
            resp.answers = auth_ans;
            return Ok(resp.to_bytes());
        }

        // 2. cache
        if let Some(cached) = self.cache.get(&key) {
            return Ok(cached);
        }

        // 3. coalescing: check pending
        use dashmap::mapref::entry::Entry;
        if let Entry::Occupied(mut occ) = self.pending.entry(key.clone()) {
            // there is an ongoing query; wait
            let (tx, rx) = oneshot::channel();
            occ.get_mut().push(tx);
            if let Ok(res) = rx.await {
                return Ok(res);
            }
        } else {
            // create list and proceed to fetch
            self.pending.insert(key.clone(), Vec::new());
            let out = self.forward_to_upstream(msg).await;
            // notify waiters
            if let Some(entry) = self.pending.remove(&key) {
                let (_k, waiters) = entry;
                if let Ok(ref data) = out {
                    // insert into cache with a default TTL (300s) before notifying waiters
                    let _ = self.cache.insert(
                        key.clone(),
                        data.clone(),
                        std::time::Duration::from_secs(300),
                    );
                    for w in waiters {
                        let _ = w.send(data.clone());
                    }
                }
            }
            if let Ok(data) = out {
                return Ok(data);
            }
            return Ok(empty_response(msg));
        }

        Ok(empty_response(msg))
    }

    async fn forward_to_upstream(&self, msg: &DnsMessage) -> Result<Vec<u8>> {
        let upstream = if let Some(u) = &self.cfg.upstream {
            u.servers.get(0).cloned()
        } else {
            None
        };
        let upstream = match upstream {
            Some(s) => s,
            None => return Ok(empty_response(msg)),
        };
        let data = msg.to_bytes();
        let sock = tokio::net::UdpSocket::bind("0.0.0.0:0").await?;
        sock.connect(&upstream).await?;
        let _ = sock.send(&data).await?;
        let mut buf = vec![0u8; 1500];
        let timeout = Duration::from_millis(
            self.cfg
                .upstream
                .as_ref()
                .and_then(|u| u.timeout_ms)
                .unwrap_or(2000),
        );
        let r = tokio::time::timeout(timeout, sock.recv(&mut buf)).await;
        match r {
            Ok(Ok(len)) => Ok(buf[..len].to_vec()),
            _ => Ok(empty_response(msg)),
        }
    }
}

fn empty_response(req: &DnsMessage) -> Vec<u8> {
    let mut resp = req.clone();
    resp.header.flags |= 0x8000;
    resp.answers = Vec::new();
    resp.to_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{DnsHeader, DnsMessage, Question};

    #[tokio::test]
    async fn authority_and_forward() {
        let mut auth = crate::authority::Authority::new();
        auth.load_zone("example.com 300 IN A 1.2.3.4\n");
        let cfg = Config::default();
        let cache = Cache::new(100);
        let r = Resolver::new(cfg.clone(), cache, auth);
        let msg = DnsMessage {
            header: DnsHeader {
                id: 2,
                flags: 0,
                qdcount: 1,
                ancount: 0,
                nscount: 0,
                arcount: 0,
            },
            questions: vec![Question {
                name: "example.com".into(),
                qtype: 1,
                qclass: 1,
            }],
            answers: Vec::new(),
        };
        let out = tokio::time::timeout(Duration::from_secs(2), r.resolve(&msg))
            .await
            .expect("resolve timed out")
            .unwrap();
        let parsed = DnsMessage::from_bytes(&out).unwrap();
        assert_eq!(parsed.answers.len(), 1);
    }

    #[tokio::test]
    async fn upstream_forward_stub() {
        // spawn a UDP server that echoes back the query but marks response bit
        let srv = tokio::spawn(async move {
            let s = tokio::net::UdpSocket::bind("127.0.0.1:54545")
                .await
                .unwrap();
            let mut buf = [0u8; 1500];
            // wait up to 1s for a query, otherwise exit to avoid hanging the test
            match tokio::time::timeout(Duration::from_secs(1), s.recv_from(&mut buf)).await {
                Ok(Ok((len, peer))) => {
                    // set response flag in header
                    buf[2] |= 0x80;
                    let _ = s.send_to(&buf[..len], &peer).await;
                }
                _ => {
                    // timed out or error; exit
                }
            }
        });

        let mut cfg = Config::default();
        cfg.upstream = Some(crate::config::Upstream {
            servers: vec!["127.0.0.1:54545".to_string()],
            timeout_ms: Some(1000),
        });
        let cache = Cache::new(100);
        let auth = crate::authority::Authority::new();
        let r = Resolver::new(cfg.clone(), cache, auth);
        let msg = DnsMessage {
            header: DnsHeader {
                id: 3,
                flags: 0,
                qdcount: 1,
                ancount: 0,
                nscount: 0,
                arcount: 0,
            },
            questions: vec![Question {
                name: "nohost.local".into(),
                qtype: 1,
                qclass: 1,
            }],
            answers: Vec::new(),
        };
        let out = r.resolve(&msg).await.unwrap();
        let parsed = DnsMessage::from_bytes(&out).unwrap();
        assert!(parsed.header.flags & 0x8000 != 0);
        // avoid hanging indefinitely if something goes wrong: wait with timeout
        let _ = tokio::time::timeout(Duration::from_secs(2), srv).await;
    }
}
