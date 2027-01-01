// The shell samples itself with builtins. Waited-child ticks include
// reaped jobs, not the separate, still-running FP witness.
use super::*;

pub(in super::super) fn direct_clock() -> bool {
    std::env::var("AOS_FP_WORKLOAD").as_deref() == Ok("clock")
        && std::env::var("AOS_FP_STAGE").as_deref() == Ok("stop-read")
        && matches!(
            std::env::var("AOS_FP_BACKOFF").as_deref(),
            Ok("context" | "split" | "drain" | "deferred-drain")
        )
        && std::env::var_os("AOS_FP_GATEWAY").is_none()
        && std::env::var_os("AOS_FP_PREBOOT").is_none()
}

pub(in super::super) fn profile() -> Result<Option<String>> {
    if guest_clock::background() {
        ensure!(
            std::env::var_os("AOS_FP_JOB").is_none(),
            "background page timer fixes FP priority"
        );
        return Ok(Some("background-plain".to_owned()));
    }
    let Some(raw) = std::env::var_os("AOS_FP_JOB") else {
        return Ok(None);
    };
    let mode = raw
        .into_string()
        .map_err(|_| anyhow::anyhow!("bad job profile"))?;
    ensure!(
        (matches!(mode.as_str(), "trace" | "background" | "background-plain") && direct_clock())
            || (matches!(mode.as_str(), "trace" | "background" | "background-plain")
                && std::env::var("AOS_FP_GATEWAY").as_deref() == Ok("hold")
                && (std::env::var("AOS_FP_PREBOOT").as_deref() == Ok("direct")
                    || (guest_clock::pages()
                        && mode == "trace"
                        && std::env::var("AOS_FP_PREBOOT").as_deref() == Ok("1")))),
        "job measurement requires direct spare and retained flow or direct clock move"
    );
    Ok(Some(mode))
}

pub(super) fn nice() -> Result<Option<i32>> {
    Ok(profile()?.map(|s| if s == "trace" { 0 } else { 10 }))
}

pub(in super::super) fn traced() -> Result<bool> {
    Ok(matches!(
        profile()?.as_deref(),
        Some("trace" | "background")
    ))
}

pub(in super::super) fn setup(
    node: &mut Node,
    cc: &mut CcClient,
    plan: &HostProfilePlan,
) -> Result<()> {
    // Fields 14-17 and 22 of /proc/self/stat. No command substitution,
    // extra guest process, or per-sample output on the critical path.
    node.challenge(cc,plan,r#"snap() { read -r jp jc x x x x x x x x x x x ju js jcu jcs x x x x jb x </proc/self/stat || return 1; if test -r /proc/self/schedstat; then read -r jr jw jn </proc/self/schedstat || return 1; else jr=-; jw=-; jn=-; fi; jrpt="$jp $jb $ju $js $jcu $jcs $jr $jw $jn"; }; printf 'counter-%s\n' ready"#,"counter-ready")?;
    Ok(())
}

pub(in super::super) const REPORT:&str = " && snap && ja=$jrpt && read a x </proc/uptime && sum=$(sha256sum /tmp/data) && read b x </proc/uptime && snap && jb0=$jrpt \
    && wget -q -O /tmp/response http://10.0.2.100:81/${sum%% *} \
    && read c x </proc/uptime && snap && echo $ja $jb0 $jrpt >/tmp/jobcpu && echo $a $b $c >/tmp/http-times";

fn decode(text: &str, id: &str) -> Result<Value> {
    let prefix = format!("job-{id} ");
    let mut lines = text.lines().filter_map(|l| l.trim().strip_prefix(&prefix));
    let mut words = lines
        .next()
        .context("missing guest CPU record")?
        .split_whitespace();
    ensure!(lines.next().is_none(), "duplicate guest CPU record");
    let mut samples = Vec::new();
    let mut pid = 0;
    let mut born = 0;
    let mut sched = false;
    let mut previous = [0u64; 7];
    let mut changes = Vec::new();
    for i in 0..3 {
        let mut next = || words.next().context("short guest CPU record");
        let who = next()?.parse::<u32>()?;
        let start = next()?.parse::<u64>()?;
        ensure!(
            who > 1 && start > 0 && (i == 0 || (who, start) == (pid, born)),
            "guest CPU identity changed"
        );
        (pid, born) = (who, start);
        let mut row = [0u64; 7];
        for v in &mut row[..4] {
            *v = next()?.parse()?;
        }
        let extra = [next()?, next()?, next()?];
        let available = extra != ["-"; 3];
        ensure!(
            i == 0 || sched == available,
            "inconsistent guest schedstat availability"
        );
        sched = available;
        if sched {
            for (v, s) in row[4..].iter_mut().zip(extra) {
                *v = s.parse()?;
            }
        }
        let width = if sched { 7 } else { 4 };
        if i != 0 {
            let delta = row[..width]
                .iter()
                .zip(previous)
                .map(|(v, p)| v.checked_sub(p).context("guest CPU regression"))
                .collect::<Result<Vec<_>>>()?;
            changes.push(delta);
        }
        samples.push(row[..width].to_vec());
        previous = row;
    }
    ensure!(
        words.next() == Some("END-job") && words.next().is_none(),
        "bad guest CPU terminator"
    );
    Ok(
        json!({"pid":pid,"start_ticks":born,"schedstat":sched,"samples":samples,"digest":changes[0],"callback":changes[1]}),
    )
}

pub(super) fn collect(
    node: &mut Node,
    cc: &mut CcClient,
    plan: &HostProfilePlan,
    id: &str,
) -> Result<Value> {
    let text = node.challenge(
        cc,
        plan,
        r#"read -r rows </tmp/jobcpu && printf 'job-%s %s END-%s\n' "$token" "$rows" job"#,
        "END-job",
    )?;
    decode(&text, id)
}

#[test]
fn require_ordered_job_counters() -> Result<()> {
    let row = "42 33 1 2 3 4 5 6 7";
    let end = "42 33 2 4 4 5 7 9 9";
    let sample = |mid: &str| format!("job-id {row} {mid} {end} END-job");
    let good = sample(row);
    assert_eq!(
        decode(&good, "id")?["callback"],
        json!([1, 2, 1, 1, 2, 3, 2])
    );
    for bad in [
        "43 33",
        "42 34",
        "42 33 1 2 3 4 - - -",
        "42 33 0 2 3 4 5 6 7",
        "42 33 1 2 3 4 5 6 12",
        "42 33 1 2 3 4 - 6 7",
    ] {
        assert!(decode(&sample(bad), "id").is_err());
    }
    for bad in [
        sample("43 33 1 2 3 4 5 6 7"),
        sample("42 34 1 2 3 4 5 6 7"),
        format!("{good}\n{good}"),
        format!("{good} extra"),
    ] {
        assert!(decode(&bad, "id").is_err());
    }
    assert!(decode(&good, "other").is_err());
    let absent = good.replace("5 6 7", "- - -").replace("7 9 9", "- - -");
    assert_eq!(decode(&absent, "id")?["callback"], json!([1, 2, 1, 1]));
    Ok(())
}
