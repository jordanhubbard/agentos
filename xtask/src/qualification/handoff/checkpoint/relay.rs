// QEMU 10.2 net/stream_data.c prefixes each Ethernet frame with htonl(size).
// One observer per private stream. No shared queue, locks or file I/O.
use serde::Serialize;
use std::{
    io::{self, Read},
    time::Instant,
};

const LIMIT: usize = 128;
// Guest uptime samples bracket sha256sum and the callback transaction.
// They are not on the relay's monotonic time base.
pub(super) fn guest_clock(output: &str, id: &str, before: f64) -> anyhow::Result<[f64; 3]> {
    use anyhow::{ensure, Context};
    let prefix = format!("clock-{id} ");
    let mut lines = output
        .lines()
        .filter_map(|l| l.trim().strip_prefix(&prefix));
    let line = lines.next().context("missing guest HTTP clock")?;
    ensure!(lines.next().is_none(), "duplicate guest HTTP clock");
    let mut fields = line.split_whitespace();
    let mut times = [0.; 3];
    let mut last = before;
    for value in &mut times {
        let next = fields
            .next()
            .context("missing HTTP timestamp")?
            .parse::<f64>()?;
        ensure!(next.is_finite() && next >= last, "invalid HTTP guest clock");
        *value = next;
        last = next;
    }
    ensure!(
        fields.next() == Some("END-http") && fields.next().is_none(),
        "bad HTTP clock terminator"
    );
    Ok(times)
}

#[derive(Serialize, Debug)]
pub(super) struct Sample {
    pub us: u128,
    pub service: u16,
    pub flags: u8,
    pub bytes: usize,
}

#[derive(Default, Serialize)]
pub(super) struct Trace {
    pub samples: Vec<Sample>,
    pub filtered: u64,
    pub omitted: u64,
    pub invalid: bool,
    pub partial: bool,
}

// Relay read boundaries only. An ACK need not acknowledge all bytes.
// Refuse ambiguous volumes, missing milestones and incomplete traces.
pub(super) fn intervals(
    out: &Trace,
    input: &Trace,
    submit: u128,
    expected: usize,
) -> Option<serde_json::Value> {
    if [out, input]
        .iter()
        .any(|t| t.invalid || t.partial || t.omitted != 0)
    {
        return None;
    }
    let mut data = input
        .samples
        .iter()
        .filter(|s| s.service == 80 && s.bytes != 0);
    if data.clone().map(|s| s.bytes).sum::<usize>() != expected {
        return None;
    }
    let first = data.next()?.us;
    let last = data.next_back().map_or(first, |s| s.us);
    let ack = out
        .samples
        .iter()
        .find(|s| s.service == 80 && s.flags & 16 != 0 && s.us >= first)?
        .us;
    let syn = out
        .samples
        .iter()
        .find(|s| s.service == 81 && s.flags & 2 != 0)?
        .us;
    let request = out
        .samples
        .iter()
        .find(|s| s.service == 81 && s.bytes != 0)?
        .us;
    if ack > syn {
        return None;
    }
    let reply = input
        .samples
        .iter()
        .find(|s| s.service == 81 && s.bytes != 0 && s.us >= request)?
        .us;
    let fin = out
        .samples
        .iter()
        .find(|s| s.service == 81 && s.flags & 1 != 0 && s.us >= reply)?
        .us;
    Some(serde_json::json!({
        "submit_to_data":first.checked_sub(submit)?,
        "data_span":last.checked_sub(first)?,
        "first_data_to_ack":ack.checked_sub(first)?,
        "last_data_to_syn":syn.checked_sub(last)?,
        "syn_to_request":request.checked_sub(syn)?,
        "request_to_reply":reply-request,
        "reply_to_fin":fin-reply
    }))
}

pub(super) struct Observer {
    length: [u8; 4],
    header: [u8; 54],
    offset: usize,
    pub trace: Trace,
}

fn word(h: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([h[i], h[i + 1]])
}

fn sample(h: &[u8], size: usize, outbound: bool, us: u128) -> Option<Sample> {
    // Only unfragmented IPv4 without IP options on this lab link.
    if size < 54
        || word(h, 12) != 0x0800
        || h[14] != 0x45
        || h[23] != 6
        || word(h, 20) & 0x3fff != 0
    {
        return None;
    }
    let (guest, server, port) = if outbound { (26, 30, 36) } else { (30, 26, 34) };
    let service = word(h, port);
    let total = word(h, 16) as usize;
    let tcp = usize::from(h[46] >> 4) * 4;
    if h[guest..guest + 4] != [10, 0, 2, 15]
        || h[server..server + 4] != [10, 0, 2, 100]
        || !matches!(service, 80 | 81)
        || tcp < 20
        || total < 20 + tcp
        || total + 14 > size
    {
        return None;
    }
    Some(Sample {
        us,
        service,
        flags: h[47],
        bytes: total - 20 - tcp,
    })
}

impl Observer {
    pub fn new() -> Self {
        Self {
            length: [0; 4],
            header: [0; 54],
            offset: 0,
            trace: Trace {
                samples: Vec::with_capacity(LIMIT),
                ..Trace::default()
            },
        }
    }
    fn feed(&mut self, mut data: &[u8], outbound: bool, us: u128) {
        while !data.is_empty() && !self.trace.invalid {
            if self.offset < 4 {
                let n = data.len().min(4 - self.offset);
                self.length[self.offset..self.offset + n].copy_from_slice(&data[..n]);
                self.offset += n;
                data = &data[n..];
                if self.offset < 4 {
                    break;
                }
            }
            let size = u32::from_be_bytes(self.length) as usize;
            if !(14..=65535).contains(&size) {
                self.trace.invalid = true;
                break;
            }
            let pos = self.offset - 4;
            let n = data.len().min(size - pos);
            if pos < 54 {
                let end = (pos + n).min(54);
                self.header[pos..end].copy_from_slice(&data[..end - pos]);
            }
            self.offset += n;
            data = &data[n..];
            if self.offset == size + 4 {
                match sample(&self.header, size, outbound, us) {
                    None => self.trace.filtered += 1,
                    Some(_) if self.trace.samples.len() == LIMIT => self.trace.omitted += 1,
                    Some(s) => self.trace.samples.push(s),
                }
                self.offset = 0;
            }
        }
        self.trace.partial = self.offset != 0;
    }
}

pub(super) struct Tap<R> {
    pub input: R,
    pub observer: Observer,
    pub outbound: bool,
    pub start: Instant,
}

impl<R: Read> Read for Tap<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.input.read(buf)?;
        self.observer
            .feed(&buf[..n], self.outbound, self.start.elapsed().as_micros());
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn attribution_requires_complete_ordered_observations() {
        let point = |us, service, flags, bytes| Sample {
            us,
            service,
            flags,
            bytes,
        };
        let mut input = Trace {
            samples: vec![point(10, 80, 16, 3), point(12, 80, 24, 2)],
            ..Trace::default()
        };
        let mut out = Trace {
            samples: vec![
                point(11, 80, 16, 0),
                point(20, 81, 2, 0),
                point(21, 81, 24, 1),
            ],
            ..Trace::default()
        };
        assert!(intervals(&out, &input, 8, 5).is_none());
        input.samples.push(point(22, 81, 24, 40));
        out.samples.push(point(24, 81, 17, 0));
        let result = intervals(&out, &input, 8, 5).unwrap();
        assert_eq!(result["reply_to_fin"], 2);
        assert_eq!(result["data_span"], 2);
        assert_eq!(result["last_data_to_syn"], 8);
        assert!(intervals(&out, &input, 8, 4).is_none());
        assert!(intervals(&out, &input, 11, 5).is_none());
        input.partial = true;
        assert!(intervals(&out, &input, 8, 5).is_none());
        input.partial = false;
        out.omitted = 1;
        assert!(intervals(&out, &input, 8, 5).is_none());
        out.omitted = 0;
        out.samples.remove(0);
        assert!(intervals(&out, &input, 8, 5).is_none());
    }
    #[test]
    fn guest_clock_requires_instance_and_order() {
        let valid = "clock-ok 1.01 1.01 2.02 END-http";
        assert_eq!(guest_clock(valid, "ok", 1.).unwrap(), [1.01, 1.01, 2.02]);
        for bad in [
            "clock-no 1 2 3 END-http",
            "clock-ok 1 2 1 END-http",
            "clock-ok 1 NaN 2 END-http",
            "clock-ok 0 1 2 END-http",
            "clock-ok 1 2 3",
            &format!("{valid}\n{valid}"),
        ] {
            assert!(guest_clock(bad, "ok", 1.).is_err());
        }
    }
    fn packet() -> Vec<u8> {
        let mut p = vec![0; 58];
        let h = &mut p[4..];
        h[12..15].copy_from_slice(&[8, 0, 0x45]);
        h[17] = 46;
        h[23] = 6;
        h[26..34].copy_from_slice(&[10, 0, 2, 15, 10, 0, 2, 100]);
        h[37] = 81;
        h[46] = 0x50;
        h[47] = 24;
        p.extend_from_slice(b"secret");
        p[3] = 60;
        p
    }

    #[test]
    fn fragmented_coalesced_and_scoped() {
        let p = packet();
        for split in 1..p.len() {
            let mut o = Observer::new();
            o.feed(&p[..split], true, 1);
            assert!(o.trace.partial);
            o.feed(&[&p[split..], &p].concat(), true, 2);
            assert!(!o.trace.partial);
            assert_eq!(o.trace.samples.len(), 2);
            assert!(o
                .trace
                .samples
                .iter()
                .all(|s| s.us == 2 && s.bytes == 6 && s.service == 81 && s.flags == 24));
            assert!(!serde_json::to_string(&o.trace).unwrap().contains("secret"));
        }
        let mut o = Observer::new();
        o.feed(&p, false, 3);
        for (i, v) in [
            (26, 11),
            (33, 101),
            (37, 82),
            (20, 32),
            (46, 0xf0),
            (17, 80),
            (14, 0x46),
        ] {
            let mut other = p.clone();
            other[4 + i] = v;
            o.feed(&other, true, 4);
        }
        assert_eq!(o.trace.filtered, 8);
        assert!(o.trace.samples.is_empty());
    }

    #[test]
    fn overflow_or_bad_length_never_blocks_forwarding() {
        for bad in [false, true] {
            let mut stream = packet().repeat(LIMIT + 3);
            if bad {
                stream[..4].fill(255);
            }
            let mut tap = Tap {
                input: &stream[..],
                observer: Observer::new(),
                outbound: true,
                start: Instant::now(),
            };
            let mut got = vec![];
            io::copy(&mut tap, &mut got).unwrap();
            assert_eq!(got, stream);
            let trace = tap.observer.trace;
            assert_eq!(trace.invalid, bad);
            assert_eq!(trace.samples.len(), if bad { 0 } else { LIMIT });
            assert_eq!(trace.omitted, if bad { 0 } else { 3 });
        }
    }
}
