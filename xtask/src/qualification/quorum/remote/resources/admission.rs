// SPDX-License-Identifier: BSD-2-Clause
//! Confirm both source services still have authority after leader loss.
use super::*;

fn parse(text: &str) -> Result<(u64, u64, u64)> {
    let [epoch, age, lost]: [u64; 3] = text
        .split_ascii_whitespace()
        .map(str::parse)
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| anyhow::anyhow!("wrong source contact length"))?;
    ensure!(
        text == format!("{epoch} {age} {lost}\n")
            && epoch <= 1
            && lost <= 1
            && (epoch == 0 || (age < 2000 && lost == 0)),
        "invalid source contact"
    );
    Ok((epoch, age, lost))
}

pub(super) fn check(
    run: &Run,
    nodes: [&Machine; 2],
    voters: &mut [Process],
    first: &str,
) -> Result<Option<Value>> {
    let cut = std::env::var("AOS_RESOURCE_INTERRUPT").as_deref() == Ok("admission");
    if cut {
        let child = &mut voters[usize::from(first == "network")].0;
        child.kill()?;
        ensure!(child.wait()?.signal() == Some(libc::SIGKILL));
        run.event(json!({"phase":"admission-cut","role":first}))?;
        sleep(Duration::from_millis(2300));
    }
    let mut denied = Vec::new();
    for node in nodes {
        let name = format!("{}-source-contact", node.role);
        run.launch_query(node.ssh().arg("/bin/aos-custody source-contact"), &name)?
            .finish(10)?;
        let (epoch, age, lost) = parse(&fs::read_to_string(run.dir.join(format!("{name}.log")))?)?;
        run.event(json!({"phase":"source-contact","role":node.role,"epoch":epoch,"max_age_ms":age,"quorum_expired":lost==1}))?;
        if epoch == 0 {
            denied.push(node.role.as_str());
            if cut {
                ensure!(lost == 1 && age >= 2000 && status(run, node, "inhibited-source")?[0] == 0);
            }
        }
    }
    ensure!(!run.dir.join("transfer.log").try_exists()?);
    if cut {
        ensure!(
            denied == [first],
            "unexpected inhibited services {denied:?}"
        );
        let report = json!({"phase":"source-withheld","denied":denied,"guest_launched":false});
        run.event(report.clone())?;
        return Ok(Some(report));
    }
    ensure!(
        denied.is_empty(),
        "source contact inhibited after election on {denied:?}"
    );
    Ok(None)
}

#[test]
fn strict_source_contact() -> Result<()> {
    assert_eq!(parse("1 1999 0\n")?, (1, 1999, 0));
    assert_eq!(parse("0 2000 1\n")?, (0, 2000, 1));
    for bad in [
        "1 2000 0\n",
        "1 100 1\n",
        "2 10 0\n",
        "0 3 2\n",
        "1 10 0",
        "1 1 0 1\n",
        "1  10 0\n",
    ] {
        assert!(parse(bad).is_err());
    }
    Ok(())
}
