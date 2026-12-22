// SPDX-License-Identifier: BSD-2-Clause
//! Narrow entry points for the packaged Linux lab. Children re-exec this
//! binary, including controller and gateway roles with cleared environments.
use super::{Args, Suite};
use anyhow::{bail, ensure, Result};
use clap::Parser;

const DESKTOP: &str = "03704bb5fb38f25da1fc89b69dde0ed09d52220896b03f57f18f90e8473f01d6";
const CAPACITY: &[&str] = &[
    "--profile",
    "buildroot.toml",
    "--placement",
    "default",
    "--print-ram-size",
];

#[derive(Parser)]
struct Capacity {
    #[command(flatten)]
    args: crate::GuestProfileArgs,
}

fn scenario(name: &str, mode: Option<&str>, disk: Option<&str>) -> Result<Args> {
    let suite = match name {
        "arm-authority" => Suite::ArmAuthority,
        "arm-reconcile" => Suite::ArmReconcile,
        "arm-fence" => Suite::ArmFence,
        "arm-cleanup" => Suite::ArmCleanup,
        "cluster-nodes" => Suite::ClusterNodes,
        "cluster-gateways" => Suite::ClusterGateways,
        "cluster-guest-io" => Suite::ClusterGuestIo,
        "cluster-guest-recover" => Suite::ClusterGuestRecover,
        _ => bail!("unsupported disk lab suite"),
    };
    ensure!(mode == Some("1"), "disk lab mode required");
    if !super::portable_worker(suite) {
        ensure!(disk == Some(DESKTOP), "unapproved desktop identity");
    }
    Ok(Args { suite })
}

pub fn dispatch() -> Result<()> {
    let argv: Vec<_> = std::env::args_os()
        .skip(1)
        .map(|a| {
            a.into_string()
                .map_err(|_| anyhow::anyhow!("invalid lab argument"))
        })
        .collect::<Result<_>>()?;
    let args: Vec<_> = argv.iter().map(String::as_str).collect();
    match args.as_slice() {
        [role @ ("qualify" | "qualification-guard" | "qualification-inner"), name] => {
            let request = scenario(
                name,
                std::env::var("AOS_PORTABLE_LAB").ok().as_deref(),
                std::env::var("PC99_INSTALLED_SHA256").ok().as_deref(),
            )?;
            ensure!(super::portable(request.suite)?, "portable disks required");
            match *role {
                "qualify" => super::run(request),
                "qualification-guard" => super::guard(request),
                _ => super::inner(request),
            }
        }
        ["qualification-arm-operator"] => super::arm_operator(),
        ["qualification-controller"] => super::controller(),
        ["qualification-gateway"] => super::gateway(),
        ["qualification-recovery-client", config, rest @ ..] => super::recovery_client(
            (*config).into(),
            rest.iter().map(|s| s.to_string()).collect(),
        ),
        ["guest-profile", query @ ..] if query == CAPACITY => {
            let capacity = Capacity::try_parse_from(args)?;
            crate::cmd_guest_profile::run(&capacity.args)
        }
        _ => bail!("unsupported disk lab command"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_lab_identity_and_scope() {
        for suite in [
            "cluster-nodes",
            "cluster-gateways",
            "cluster-guest-io",
            "cluster-guest-recover",
        ] {
            assert!(scenario(suite, Some("1"), Some(DESKTOP)).is_ok());
            assert!(scenario(suite, None, Some(DESKTOP)).is_err());
            assert!(scenario(suite, Some("1"), Some(&"0".repeat(64))).is_err());
        }
        for name in ["arm-authority", "arm-reconcile", "arm-fence", "arm-cleanup"] {
            assert!(scenario(name, Some("1"), None).is_ok());
            assert!(scenario(name, None, None).is_err());
        }
        assert!(scenario("arm-admission", Some("1"), None).is_err());
        assert!(scenario("arm", Some("1"), Some(DESKTOP)).is_err());
    }
}
