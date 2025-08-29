use bytes::{Buf, BufMut, BytesMut};

// Very small subset codec: parse header and question with A type only for tests.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsHeader {
    pub id: u16,
    pub flags: u16,
    pub qdcount: u16,
    pub ancount: u16,
    pub nscount: u16,
    pub arcount: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub name: String,
    pub qtype: u16,
    pub qclass: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceRecord {
    pub name: String,
    pub rtype: u16,
    pub rclass: u16,
    pub ttl: u32,
    pub rdata: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsMessage {
    pub header: DnsHeader,
    pub questions: Vec<Question>,
    pub answers: Vec<ResourceRecord>,
}

impl DnsMessage {
    pub fn from_bytes(buf: &[u8]) -> anyhow::Result<Self> {
        let mut b = BytesMut::from(buf);
        if b.len() < 12 { return Err(anyhow::anyhow!("buffer too small")); }
        let id = b.get_u16();
        let flags = b.get_u16();
        let qdcount = b.get_u16();
        let ancount = b.get_u16();
        let nscount = b.get_u16();
        let arcount = b.get_u16();
        let mut questions = Vec::new();
        for _ in 0..qdcount {
            let name = parse_name(&mut b)?;
            let qtype = b.get_u16();
            let qclass = b.get_u16();
            questions.push(Question { name, qtype, qclass });
        }
        let mut answers = Vec::new();
        for _ in 0..ancount {
            let name = parse_name(&mut b)?;
            let rtype = b.get_u16();
            let rclass = b.get_u16();
            let ttl = b.get_u32();
            let rdlen = b.get_u16();
            if b.remaining() < rdlen as usize { return Err(anyhow::anyhow!("rdata truncated")); }
            let rdata = b.split_to(rdlen as usize).to_vec();
            answers.push(ResourceRecord { name, rtype, rclass, ttl, rdata });
        }
    Ok(DnsMessage { header: DnsHeader { id, flags, qdcount, ancount, nscount, arcount }, questions, answers })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = BytesMut::with_capacity(128);
        buf.put_u16(self.header.id);
        buf.put_u16(self.header.flags);
        buf.put_u16(self.header.qdcount);
        buf.put_u16(self.answers.len() as u16); // ancount
        buf.put_u16(0); // nscount
        buf.put_u16(0); // arcount
        for q in &self.questions {
            write_name(&mut buf, &q.name);
            buf.put_u16(q.qtype);
            buf.put_u16(q.qclass);
        }
        for a in &self.answers {
            write_name(&mut buf, &a.name);
            buf.put_u16(a.rtype);
            buf.put_u16(a.rclass);
            buf.put_u32(a.ttl);
            buf.put_u16(a.rdata.len() as u16);
            buf.put_slice(&a.rdata);
        }
        buf.to_vec()
    }
}

fn parse_name(buf: &mut BytesMut) -> anyhow::Result<String> {
    let mut labels = Vec::new();
    loop {
        if !buf.has_remaining() { return Err(anyhow::anyhow!("unexpected end")); }
        let len = buf.get_u8();
        if len == 0 { break; }
        if len & 0b1100_0000 == 0b1100_0000 {
            return Err(anyhow::anyhow!("pointer/compression not supported in tiny codec"));
        }
        if buf.remaining() < len as usize { return Err(anyhow::anyhow!("label truncated")); }
        let bytes = buf.split_to(len as usize);
        labels.push(String::from_utf8(bytes.to_vec())?);
    }
    Ok(labels.join("."))
}

fn write_name(buf: &mut BytesMut, name: &str) {
    for label in name.split('.') {
        buf.put_u8(label.len() as u8);
        buf.put_slice(label.as_bytes());
    }
    buf.put_u8(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_question() {
        let msg = DnsMessage {
            header: DnsHeader { id: 0x1234, flags: 0, qdcount: 1, ancount: 0, nscount: 0, arcount: 0 },
            questions: vec![Question { name: "example.com".into(), qtype: 1, qclass: 1 }],
            answers: Vec::new(),
        };
        let data = msg.to_bytes();
        let parsed = DnsMessage::from_bytes(&data).unwrap();
        assert_eq!(parsed.header.id, 0x1234);
        assert_eq!(parsed.questions.len(), 1);
        assert_eq!(parsed.questions[0].name, "example.com");
    }
}
