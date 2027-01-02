// SPDX-License-Identifier: BSD-2-Clause
//! Diagnostic only. Guest memory callbacks bound the progress window.
use super::*;
use std::io::Read;

fn trace(dir: &Path) -> Result<String> {
    let raw = dir.join("stores.txt");
    let archive = dir.join("stores.txt.gz");
    ensure!(raw.try_exists()? != archive.try_exists()?);
    let mut text = String::new();
    let limit = 16 << 20;
    if raw.try_exists()? {
        saved::regular(&raw)?
            .take(limit + 1)
            .read_to_string(&mut text)?;
    } else {
        let mut bytes = Vec::new();
        saved::regular(&archive)?
            .take(limit + 1)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= limit as usize);
        let mut reader = flate2::bufread::GzDecoder::new(bytes.as_slice());
        (&mut reader).take(limit + 1).read_to_string(&mut text)?;
        ensure!(reader.get_ref().is_empty());
    }
    ensure!(text.len() <= limit as usize);
    Ok(text)
}

#[derive(Clone, Copy)]
struct Stamp {
    wall: u64,
    cpu: u64,
    idle: u64,
}
impl Stamp {
    fn since(self, start: Self) -> Result<[u64; 3]> {
        ensure!(self.wall >= start.wall && self.cpu >= start.cpu && self.idle >= start.idle);
        let wall = self.wall - start.wall;
        let idle = self.idle - start.idle;
        ensure!(idle <= wall);
        Ok([wall, self.cpu - start.cpu, idle])
    }
}

#[derive(Default)]
struct Group {
    count: u64,
    wall: u64,
    cpu: u64,
    idle: u64,
    longest: u64,
    long: u64,
    long_wall: u64,
    long_idle: u64,
    long_cpu: u64,
    short_samples: Vec<u64>,
}

impl Group {
    fn add(&mut self, [wall, cpu, idle]: [u64; 3]) {
        self.count += 1;
        self.wall += wall;
        self.cpu += cpu;
        self.idle += idle;
        self.longest = self.longest.max(wall);
        if wall >= 1_000_000 {
            self.long += 1;
            self.long_wall += wall;
            self.long_idle += idle;
            self.long_cpu += cpu;
        } else {
            self.short_samples.push(wall);
        }
    }
    fn report(&mut self) -> Value {
        self.short_samples.sort_unstable();
        let samples = &self.short_samples;
        let median_twice = if samples.is_empty() {
            None
        } else {
            Some(samples[(samples.len() - 1) / 2] + samples[samples.len() / 2])
        };
        json!({"n":self.count,"wall_ns":self.wall,"cpu_ns":self.cpu,"idle_ns":self.idle,
            "max_ns":self.longest,"long":self.long,"long_ns":self.long_wall,"long_idle_ns":self.long_idle,"long_cpu_ns":self.long_cpu,"short_median_twice_ns":median_twice})
    }
}

fn analyze(text: &str, wire: &[u8], job: &Value) -> Result<Value> {
    ensure!(wire.len() == 234 && text.ends_with('\n'));
    let mut lines = text.lines();
    let header = lines
        .next()
        .context("probe header")?
        .split_whitespace()
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()?;
    ensure!(
        header.len() == 3
            && header[0] > 1
            && header[1] > 1
            && header[0] == job["arm_pid"]
            && header[1] == job["before"]["tid"]
            && header[1] == job["after"]["tid"]
            && header[2] <= 131072
    );
    let (mut worker, mut denied, mut reads, mut seen) = (0u64, 0u64, 0usize, 0u64);
    let mut previous = None;
    let mut start = None;
    let mut window = None;
    let (mut call, mut reply, mut edges, mut total) = (
        Group::default(),
        Group::default(),
        Group::default(),
        Group::default(),
    );
    for line in lines {
        let mut fields = line.split_whitespace();
        let kind = fields.next().context("missing site")?;
        let mut number =
            || -> Result<u64> { Ok(fields.next().context("missing number")?.parse()?) };
        let value = number()?;
        let stamp = Stamp {
            wall: number()?,
            cpu: number()?,
            idle: number()?,
        };
        ensure!(fields.next().is_none() && reads < 6);
        seen += 1;
        if let Some((last, prior)) = previous {
            let delta = stamp.since(prior)?;
            if reads == 3 {
                total.add(delta);
                match (last, kind) {
                    ("W", "D") => call.add(delta),
                    ("D", "W") => reply.add(delta),
                    ("R", _) | (_, "R") => edges.add(delta),
                    _ => anyhow::bail!("nonalternating stores"),
                }
            }
        }
        match kind {
            "W" => {
                worker += 1;
                ensure!(value == worker && denied == worker + 3);
            }
            "D" => {
                denied += 1;
                ensure!(value == denied && denied <= worker + 4);
            }
            "R" => {
                let offset = 39 * reads;
                let word = |i: usize| {
                    u64::from_le_bytes(wire[offset + i..offset + i + 8].try_into().unwrap())
                };
                ensure!(
                    value == worker && worker == word(6) && denied == word(22),
                    "wire mismatch at {reads}"
                );
                reads += 1;
                if reads == 3 {
                    start = Some(stamp)
                }
                if reads == 4 {
                    window = Some(stamp.since(start.context("no start")?)?)
                }
            }
            _ => anyhow::bail!("unknown probe site"),
        }
        previous = Some((kind, stamp));
    }
    ensure!(
        seen == header[2]
            && reads == 6
            && edges.count == 2
            && window == Some([total.wall, total.cpu, total.idle])
    );
    Ok(
        json!({"events":seen,"worker":worker,"denied":denied,"window":total.report(),
        "worker_to_denial":call.report(),"denial_to_worker":reply.report(),"edges":edges.report()}),
    )
}

pub(super) fn report(dir: &Path) -> Result<Value> {
    let job = serde_json::from_slice(&fs::read(dir.join("arm-submission.json"))?)?;
    analyze(&trace(dir)?, &fs::read(dir.join("control.tx"))?, &job)
}

#[test]
#[ignore = "requires eight completed launches"]
fn summarize() -> Result<()> {
    let root = PathBuf::from(env::var("MGMT_RESULT")?);
    let result = evaluate(&root, "stores")?;
    fs::write(
        root.join("observations.json"),
        serde_json::to_vec_pretty(&result)?,
    )?;
    Ok(())
}

#[test]
fn replay_store_windows() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/arm-progress-stores");
    let root = base.join("live");
    let mut managers = std::collections::BTreeSet::new();
    for series in ["live", "performance"] {
        let path = base.join(series);
        let observed = evaluate(&path, "stores")?;
        ensure!(
            observed
                == serde_json::from_slice::<Value>(&fs::read(path.join("observations.json"))?)?
        );
        ensure!(observed.get("passed").is_none());
        for row in observed["rows"].as_array().context("rows")? {
            ensure!(managers.insert(row["manager"].as_str().context("manager")?.to_owned()));
        }
    }
    ensure!(managers.len() == 16);
    let dir = root.join("2-stores");
    let job = serde_json::from_slice(&fs::read(dir.join("arm-submission.json"))?)?;
    let text = trace(&dir)?;
    let mut wire = fs::read(dir.join("control.tx"))?;
    let parse = |s: &str| analyze(s, &wire, &job);
    parse(&text)?;
    for (case, s) in [
        text.replacen("D 1 ", "D 2 ", 1),
        text.replacen("W 1 ", "W 0 ", 1),
        text.replacen("R 0 ", "R 1 ", 1),
        text.replacen("W 1 ", "D 1 ", 1),
        text.replacen(' ', "0 ", 1),
        format!("{text}D 99 10 10 10\n"),
        text[..text.len() - 1].to_string(),
        trace(&root.join("3-stores"))?,
    ]
    .into_iter()
    .enumerate()
    {
        ensure!(parse(&s).is_err(), "accepted mutation {case}");
    }
    for offset in [6, 22] {
        wire[3 * 39 + offset] ^= 1;
        wire[3 * 39 + 38] ^= 1;
        ensure!(analyze(&text, &wire, &job).is_err());
        wire[3 * 39 + offset] ^= 1;
        wire[3 * 39 + 38] ^= 1;
    }
    Ok(())
}

#[test]
fn store_window_edges() -> Result<()> {
    let mut group = Group::default();
    for wall in [999_999, 1_000_000, 1_000_001, 5] {
        group.add([wall, 2, 1]);
    }
    let report = group.report();
    ensure!(
        report["short_median_twice_ns"] == 1_000_004
            && report["long"] == 2
            && report["long_ns"] == 2_000_001
            && report["long_idle_ns"] == 2
            && report["long_cpu_ns"] == 4
    );
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/arm-progress-stores/pilot");
    let result = super::measurement(&root, "stores")?;
    ensure!(result == serde_json::from_slice::<Value>(&fs::read(root.join("result.json"))?)?);
    ensure!(self::report(&root)?["events"] == 10661);
    let tmp = tempfile::tempdir()?;
    let archive = tmp.path().join("stores.txt.gz");
    let bytes = fs::read(root.join("stores.txt.gz"))?;
    fs::write(&archive, &bytes[..bytes.len() - 1])?;
    ensure!(trace(tmp.path()).is_err());
    fs::write(&archive, [bytes.as_slice(), bytes.as_slice()].concat())?;
    ensure!(trace(tmp.path()).is_err());
    Ok(())
}
