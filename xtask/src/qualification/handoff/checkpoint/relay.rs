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

#[derive(Serialize)]
pub(super) struct Sample {
    pub us: u128,
    pub service: u16,
    pub flags: u8,
    pub bytes: usize,
    #[serde(skip)]
    client: u16,
    #[serde(skip)]
    seq: u32,
    #[serde(skip)]
    ack: u32,
}

#[derive(Default, Serialize)]
pub(super) struct Trace {
    pub samples: Vec<Sample>,
    pub filtered: u64,
    pub omitted: u64,
    pub invalid: bool,
    pub partial: bool,
    #[serde(skip)]
    dropped: Option<usize>,
}

// Only for failed attribution. The first observed segment need not
// be the lowest. Anchor at the lowest sequence in the small lab flow.
// Repeated sequence space says nothing about payload equality.
pub(super) fn download_ranges(
    out: &Trace,
    input: &Trace,
    expected: usize,
) -> Option<serde_json::Value> {
    if [out, input]
        .iter()
        .any(|t| t.invalid || t.partial || t.omitted != 0 || t.samples.len() > LIMIT)
    {
        return None;
    }
    let data = input
        .samples
        .iter()
        .filter(|s| s.service == 80 && s.bytes != 0);
    let first = data.clone().next()?;
    if first.client == 0
        || input
            .samples
            .iter()
            .chain(&out.samples)
            .filter(|s| s.service == 80)
            .any(|s| s.client != first.client || s.flags & 0x16 != 0x10)
    {
        return None;
    }
    // Each observation spans at most one IPv4 packet. Reject unrelated
    // sequence space before computing a distance or recording any offsets.
    let offset = |seq: u32| {
        let delta = i64::from(seq.wrapping_sub(first.seq) as i32);
        (delta.abs() <= (LIMIT * 65535) as i64).then_some(delta)
    };
    let base = data
        .clone()
        .map(|s| offset(s.seq))
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .min()?;
    let mut segments = Vec::new();
    let mut wire = 0;
    for s in data {
        let start = offset(s.seq)? - base;
        let bytes = i64::from(u16::try_from(s.bytes).ok()?);
        segments.push((start, start + bytes));
        wire += bytes;
    }
    let mut acks = Vec::new();
    for s in out.samples.iter().filter(|s| s.service == 80) {
        acks.push(offset(s.ack)? - base);
    }
    let mut ordered = segments.clone();
    ordered.sort_unstable();
    let (mut end, mut unique) = (0, 0);
    for (lo, hi) in ordered {
        unique += (hi - end.max(lo)).max(0);
        end = end.max(hi);
    }
    Some(
        serde_json::json!({"segments":segments,"acks":acks,"expected":expected,
        "wire":wire,"unique":unique,"repeated":wire-unique,"internal_gaps":end-unique}),
    )
}

// The split response is already established. Accept only the simple
// lab case with no server FIN, no reset and no retransmitted data.
// Refuse ambiguous flows without dropping the original coarse trace.
fn download_tail(out: &Trace, input: &Trace, last: u128, syn: u128) -> Option<serde_json::Value> {
    let mut data = input.samples.iter().filter(|s| s.service == 80);
    let first = data.clone().find(|s| s.bytes != 0)?;
    let client = first.client;
    let mut end = first.seq;
    if client == 0
        || data.any(|s| {
            if s.client != client || s.flags & 7 != 0 {
                return true;
            }
            if s.bytes == 0 {
                return false;
            }
            if s.seq != end {
                return true;
            }
            end = end.wrapping_add(s.bytes as u32);
            false
        })
    {
        return None;
    }
    let mut covered = None;
    let mut closed = None;
    let mut retried = None;
    for s in out.samples.iter().filter(|s| s.service == 80) {
        if s.client != client || s.flags & 0x16 != 0x10 || s.bytes != 0 {
            return None;
        }
        if s.ack == end {
            if s.us < last {
                return None;
            }
            covered.get_or_insert(s.us);
        } else if covered.is_some() || s.ack.wrapping_sub(first.seq) > end.wrapping_sub(first.seq) {
            return None;
        }
        if s.flags & 1 != 0 {
            covered?;
            if let Some(fin) = closed {
                if retried.is_some() || s.flags != 17 || s.seq != first.ack || s.us <= fin {
                    return None;
                }
                retried = Some(s.us);
            } else {
                closed = Some(s.us);
            }
        }
    }
    let (ack, fin) = (covered?, closed?);
    let mut tail = serde_json::json!({"last_to_ack":ack.checked_sub(last)?,
        "ack_to_fin":fin.checked_sub(ack)?,"fin_to_syn":syn.checked_sub(fin)?});
    if retried.is_some() || input.dropped.is_some() {
        let retry = retried?;
        let mut count = 0;
        for s in out.samples.iter().filter(|s| s.service == 80) {
            if s.seq != first.ack || !(s.flags == 17 || (count == 0 && s.flags == 16)) {
                return None;
            }
            count += usize::from(s.flags == 17);
        }
        let mut replies = input
            .samples
            .iter()
            .enumerate()
            .filter(|(_, s)| s.service == 80 && s.us >= fin);
        let (i, a) = replies.next()?;
        let (_, b) = replies.next()?;
        if replies.next().is_some()
            || input.dropped.is_some_and(|d| d != i)
            || !(fin <= a.us && a.us < retry && retry <= b.us && b.us <= syn)
            || [a, b].iter().any(|s| {
                s.flags != 16 || s.bytes != 0 || s.seq != end || s.ack != first.ack.wrapping_add(1)
            })
        {
            return None;
        }
        tail["fin_retry_us"] = serde_json::json!(retry - fin);
        tail["fin_ack_dropped"] = serde_json::json!(input.dropped.is_some());
    }
    Some(tail)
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
        "download_tail":download_tail(out,input,last,syn),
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
        client: word(h, if outbound { 34 } else { 36 }),
        seq: u32::from_be_bytes(h[38..42].try_into().ok()?),
        ack: u32::from_be_bytes(h[42..46].try_into().ok()?),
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

// Fault trial only. Keep ordinary relay reads and timestamps unchanged.
// Observe before filtering. Match only the empty ACK consuming the
// client's FIN sequence after the retained response data.
pub(super) fn drop_fin_ack(
    mut input: impl Read,
    mut output: impl io::Write,
    observer: &mut Observer,
    start: Instant,
) -> io::Result<()> {
    let mut frame = vec![0; 65539];
    let mut last = None;
    loop {
        if input.read(&mut frame[..1])? == 0 {
            return Ok(());
        }
        input.read_exact(&mut frame[1..4])?;
        let size = u32::from_be_bytes(frame[..4].try_into().unwrap()) as usize;
        if !(14..=65535).contains(&size) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let frame = &mut frame[..size + 4];
        input.read_exact(&mut frame[4..])?;
        let index = observer.trace.samples.len();
        observer.feed(frame, false, start.elapsed().as_micros());
        if let Some(s) = observer
            .trace
            .samples
            .get(index)
            .filter(|s| s.service == 80)
        {
            if s.bytes != 0 {
                last = Some((
                    s.client,
                    s.seq.wrapping_add(s.bytes as u32),
                    s.ack.wrapping_add(1),
                ));
            } else if observer.trace.dropped.is_none()
                && s.flags == 16
                && last == Some((s.client, s.seq, s.ack))
            {
                observer.trace.dropped = Some(index);
                continue;
            }
        }
        output.write_all(frame)?;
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
    fn report_ranges_without_accepting_ambiguous_data() {
        let point = |seq, bytes| Sample {
            us: 12,
            service: 80,
            flags: 16,
            bytes,
            client: 49152,
            seq,
            ack: 6,
        };
        let mut input = Trace {
            samples: vec![
                point(1, 3),
                point(u32::MAX - 1, 4),
                point(1, 3),
                point(5, 1),
            ],
            ..Trace::default()
        };
        let mut out = Trace {
            samples: vec![point(22, 0)],
            ..Trace::default()
        };
        assert_eq!(
            download_ranges(&out, &input, 8).unwrap(),
            serde_json::json!({
                "segments":[[3,6],[0,4],[3,6],[7,8]], "acks":[8],
                "expected":8,"wire":11,"unique":7,"repeated":4,"internal_gaps":1
            })
        );
        assert!(intervals(&out, &input, 1, 8).is_none());
        out.samples[0].ack = 1 << 31;
        assert!(download_ranges(&out, &input, 8).is_none());
        out.samples[0].ack = 6;
        input.partial = true;
        assert!(download_ranges(&out, &input, 8).is_none());
        input.partial = false;
        out.omitted = 1;
        assert!(download_ranges(&out, &input, 8).is_none());
        out.omitted = 0;
        input.samples[1].client += 1;
        assert!(download_ranges(&out, &input, 8).is_none());
    }
    #[test]
    fn attribution_requires_complete_ordered_observations() {
        let point = |us, service, flags, bytes| Sample {
            us,
            service,
            flags,
            bytes,
            client: 0,
            seq: 0,
            ack: 0,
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
    fn cumulative_ack_wrap_and_redaction() {
        let mut input = Observer::new();
        let mut out = Observer::new();
        let mut data = packet();
        let h = &mut data[4..];
        h[26..34].copy_from_slice(&[10, 0, 2, 100, 10, 0, 2, 15]);
        h[34..38].copy_from_slice(&[0, 80, 0xab, 0xcd]);
        h[38..42].copy_from_slice(&(u32::MAX - 2).to_be_bytes());
        input.feed(&data, false, 10);
        data[42..46].copy_from_slice(&3u32.to_be_bytes());
        input.feed(&data, false, 12);
        let mut ack = packet();
        ack.truncate(58);
        ack[3] = 54;
        let h = &mut ack[4..];
        h[17] = 40;
        h[34..38].copy_from_slice(&[0xab, 0xcd, 0, 80]);
        h[47] = 16;
        h[42..46].copy_from_slice(&3u32.to_be_bytes());
        out.feed(&ack, true, 11);
        ack[46..50].copy_from_slice(&9u32.to_be_bytes());
        out.feed(&ack, true, 13);
        assert!(download_tail(&out.trace, &input.trace, 12, 20).is_none());
        ack[51] = 17;
        out.feed(&ack, true, 15);
        let tail = |a: &Observer, b: &Observer| download_tail(&a.trace, &b.trace, 12, 20);
        assert_eq!(
            tail(&out, &input).unwrap(),
            serde_json::json!({"last_to_ack":1,"ack_to_fin":2,"fin_to_syn":5})
        );
        let serialized = serde_json::to_value(&out.trace).unwrap();
        assert_eq!(
            serialized["samples"][1],
            serde_json::json!({"flags":16,"bytes":0,"service":80,"us":13})
        );
        for seq in [2, 4, u32::MAX - 2] {
            input.trace.samples[1].seq = seq;
            assert!(tail(&out, &input).is_none());
        }
        input.trace.samples[1].seq = 3;
        out.trace.samples[2].client += 1;
        assert!(tail(&out, &input).is_none());
        out.trace.samples[2].client -= 1;
        out.trace.samples[2].ack = 8;
        assert!(tail(&out, &input).is_none());
        out.trace.samples[2].ack = 9;
        out.trace.samples[1].flags = 17;
        assert!(tail(&out, &input).is_none());
        out.trace.samples[1].flags = 16;
        out.trace.samples[1].us = 11;
        assert!(tail(&out, &input).is_none());
    }

    #[test]
    fn repeated_fin_needs_two_matching_replies() {
        let point = |us, flags, bytes, seq, ack| Sample {
            us,
            flags,
            bytes,
            seq,
            ack,
            service: 80,
            client: 123,
        };
        let mut input = Trace {
            samples: vec![
                point(1, 24, 6, u32::MAX - 2, u32::MAX),
                point(3, 16, 0, 3, 0),
                point(6, 16, 0, 3, 0),
            ],
            dropped: Some(1),
            ..Trace::default()
        };
        let mut out = Trace {
            samples: vec![point(2, 17, 0, u32::MAX, 3), point(5, 17, 0, u32::MAX, 3)],
            ..Trace::default()
        };
        let tail = |a: &Trace, b: &Trace| download_tail(a, b, 1, 8);
        let proof = tail(&out, &input).unwrap();
        assert_eq!(proof["fin_retry_us"], 3);
        assert_eq!(proof["fin_ack_dropped"], true);
        input.dropped = None;
        assert_eq!(tail(&out, &input).unwrap()["fin_ack_dropped"], false);
        input.dropped = Some(2);
        assert!(tail(&out, &input).is_none());
        input.dropped = Some(1);
        for bad in [
            point(5, 17, 0, 0, 3),
            point(5, 17, 0, u32::MAX, 4),
            point(5, 21, 0, u32::MAX, 3),
            point(5, 17, 1, u32::MAX, 3),
            point(3, 17, 0, u32::MAX, 3),
        ] {
            out.samples[1] = bad;
            assert!(tail(&out, &input).is_none());
        }
        out.samples[1] = point(5, 17, 0, u32::MAX, 3);
        out.samples[1].client = 124;
        assert!(tail(&out, &input).is_none());
        out.samples[1].client = 123;
        input.samples[2].ack = 1;
        assert!(tail(&out, &input).is_none());
        input.samples.pop();
        assert!(tail(&out, &input).is_none());
    }

    #[test]
    fn drop_only_first_covering_server_ack() {
        let mut data = packet();
        let h = &mut data[4..];
        h[26..34].copy_from_slice(&[10, 0, 2, 100, 10, 0, 2, 15]);
        h[34..38].copy_from_slice(&[0, 80, 0xab, 0xcd]);
        h[42..46].copy_from_slice(&u32::MAX.to_be_bytes());
        let mut ack = data[..58].to_vec();
        ack[3] = 54;
        ack[21] = 40;
        ack[42..46].copy_from_slice(&6u32.to_be_bytes());
        ack[46..50].copy_from_slice(&0u32.to_be_bytes());
        ack[51] = 16;
        let mut unrelated = ack.clone();
        unrelated[41] ^= 1;
        let stream = [&data[..], &unrelated, &ack, &ack].concat();
        let mut observer = Observer::new();
        let mut got = vec![];
        drop_fin_ack(
            io::BufReader::with_capacity(1, &stream[..]),
            &mut got,
            &mut observer,
            Instant::now(),
        )
        .unwrap();
        assert_eq!(got, [&data[..], &unrelated, &ack].concat());
        assert_eq!(observer.trace.dropped, Some(2));
        assert_eq!(observer.trace.samples.len(), 4);
        assert!(drop_fin_ack(
            &stream[..stream.len() - 1],
            io::sink(),
            &mut Observer::new(),
            Instant::now()
        )
        .is_err());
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
