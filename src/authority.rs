use crate::codec::ResourceRecord;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::str::FromStr;

#[derive(Clone, Default)]
pub struct Authority {
    // map name -> list of rr
    map: HashMap<String, Vec<ResourceRecord>>,
}

impl Authority {
    pub fn new() -> Self { Self { map: HashMap::new() } }

    /// Load a very small zone format: lines like `example.com 300 IN A 1.2.3.4`
    pub fn load_zone(&mut self, text: &str) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 5 { continue; }
            let name = parts[0].to_string();
            let ttl = parts[1].parse::<u32>().unwrap_or(300);
            // parts[2] = IN
            let typ = parts[3];
            let rdata = parts[4];
            if typ.eq_ignore_ascii_case("A") {
                if let Ok(ip) = Ipv4Addr::from_str(rdata) {
                    let rr = ResourceRecord { name: name.clone(), rtype: 1, rclass: 1, ttl, rdata: ip.octets().to_vec() };
                    self.map.entry(name).or_default().push(rr);
                }
            }
        }
    }

    pub fn lookup(&self, name: &str, qtype: u16) -> Vec<ResourceRecord> {
        if qtype == 1 {
            if let Some(v) = self.map.get(name) {
                return v.clone();
            }
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_and_lookup() {
        let mut a = Authority::new();
        a.load_zone("example.com 300 IN A 1.2.3.4\n");
        let r = a.lookup("example.com", 1);
        assert_eq!(r.len(), 1);
    }
}
