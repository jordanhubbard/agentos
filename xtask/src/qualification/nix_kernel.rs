// SPDX-License-Identifier: BSD-2-Clause
//! Two offline NixOS generations on one disposable EFI disk.
use super::*;
pub(super) const BASE: &str =
    "/nix/store/s8nqsd4bfda9abfzrlab9q6wrsa1aslk-nixos-system-aos-nixos-26.05.16147.048a61b1bf7f";
pub(super) const NEXT: &str =
    "/nix/store/9ilkla1fcbnx69x0xbfl2l8xpncfd8s4-nixos-system-aos-nixos-26.05.16147.048a61b1bf7f";
const KERNEL: &str = "b4a3687871165162f0f222cb006312483e65860fe5c9cf845d62af9afef53be1";
const INITRD: &str = "06952967f298d47f3c9391031d3db728b7ec8b18097da7ba43a5d1335a4fcdc8";
pub(in super::super) fn enabled() -> bool {
    std::env::var_os("AOS_TEST_NIXOS_KERNEL").is_some()
}

#[cfg(target_os = "linux")]
pub(super) fn build(run: &Run, dir: &Path, config: &str) -> Result<()> {
    let next = config.replace("{ ... }:", "{ pkgs, ... }:").replace(
        "boot.kernelParams",
        "boot.kernelPackages = pkgs.linuxPackages_latest; boot.kernelParams",
    );
    fs::write(dir.join("configuration.nix"), &next)?;
    run.step(
        "generation",
        nixos_root::sandbox(dir, true).args([
            "/bin/nix-build",
            "/nixpkgs/nixos",
            "-A",
            "system",
            "--no-out-link",
        ]),
        1800,
    )?;
    ensure!(
        fs::read_to_string(run.dir.join("generation.log"))?
            .lines()
            .last()
            == Some(NEXT),
        "unexpected NixOS generation"
    );
    fs::write(dir.join("configuration.nix"), config)?;
    fs::write(run.dir.join("candidate.nix"), next)?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub(super) fn install(
    run: &Run,
    dir: &Path,
    guest: &Path,
    keys: &Path,
    public: &str,
) -> Result<()> {
    use nixos_root::sandbox;
    use std::os::unix::fs::symlink;
    run.step(
        "sign-next",
        sandbox(dir, false).arg("--ro-bind").arg(keys).args([
            "/sign",
            "/bin/nix",
            "--extra-experimental-features",
            "nix-command",
            "store",
            "sign",
            "--recursive",
            "--key-file",
            "/sign/private",
            NEXT,
        ]),
        180,
    )?;
    run.step(
        "install-next",
        sandbox(dir, false).arg("--bind").arg(guest).args([
            "/guest",
            "/bin/nix",
            "--extra-experimental-features",
            "nix-command",
            "--extra-trusted-public-keys",
            public.trim(),
            "copy",
            "--to",
            "/guest",
            NEXT,
        ]),
        300,
    )?;
    let closure = output(sandbox(dir, false).arg("--bind").arg(guest).args([
        "/guest",
        "/bin/nix-store",
        "--store",
        "/guest",
        "-qR",
        NEXT,
    ]))?;
    ensure!(
        closure.lines().count() == 536 && closure.lines().any(|s| s == NEXT),
        "missing candidate closure"
    );
    fs::write(run.dir.join("next-closure.txt"), closure)?;
    symlink(NEXT, guest.join("nix/var/nix/profiles/system-2-link"))?;
    fs::copy(
        run.dir.join("candidate.nix"),
        guest.join("etc/nixos/candidate.nix"),
    )?;
    for (name, hash) in [("kernel", KERNEL), ("initrd", INITRD)] {
        let target = format!("{name}-next");
        run.step(
            &target,
            sandbox(dir, false)
                .arg("--bind")
                .arg(guest.join("boot"))
                .args([
                    "/boot",
                    "/bin/cp",
                    "-L",
                    &format!("{NEXT}/{name}"),
                    &format!("/boot/{target}"),
                ]),
            30,
        )?;
        ensure!(
            sha256_file(&guest.join("boot").join(&target))? == hash,
            "wrong {target}"
        );
    }
    run.event(json!({"next_system":NEXT,"kernel":KERNEL,"initrd":INITRD,"paths":536}))
}

fn expected(stage: &str) -> Result<(&'static str, &'static str)> {
    match stage {
        "session" | "rollback" => Ok(("6.18.68", BASE)),
        "restart" => Ok(("7.3.9", NEXT)),
        _ => bail!("invalid NixOS generation stage"),
    }
}

pub(in super::super) fn prove(
    stage: &str,
    key: &Path,
    port: u16,
    known: &Path,
    deadline: Instant,
) -> Result<()> {
    let (version, system) = expected(stage)?;
    let mut cmd = format!(
        r#"set -eu
p=/nix/var/nix/profiles/system
test "$(uname -r)" = {version}
test "$(readlink -f /run/current-system)" = {system}
test "$(readlink -f "$p")" = {system}
test "$(readlink -f "$p-2-link")" = {NEXT}
echo '{KERNEL}  /boot/kernel-next' | sha256sum -c -
echo '{INITRD}  /boot/initrd-next' | sha256sum -c -
"#
    );
    match stage {
        "session" => cmd.push_str(
            r#"test ! -e /boot/aos-new
if nix-env --profile "$p" --switch-generation 99; then exit 1; fi
test "$(readlink "$p")" = system-1-link
echo missing-generation-refused
nix-env --profile "$p" --switch-generation 2
test "$(readlink "$p")" = system-2-link
printf '%s\n' 2 >/boot/aos-next
sync
mv /boot/aos-next /boot/aos-new
"#,
        ),
        "restart" => cmd.push_str(
            r#"grep -Fx 2 /boot/aos-new
nix-env --profile "$p" --switch-generation 1
test "$(readlink "$p")" = system-1-link
rm /boot/aos-new
"#,
        ),
        _ => cmd.push_str("test ! -e /boot/aos-new\n"),
    }
    cmd.push_str(&format!(
        "sync\necho verified-generation {version} {system}"
    ));
    let child = super::super::seeded_ssh_command(key, port, known, "root")
        .arg(cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let result =
        super::super::wait_ssh_probe(child, deadline.saturating_duration_since(Instant::now()))?;
    let out = String::from_utf8(result.stdout)?;
    println!("NixOS stage {stage} {out}");
    ensure!(
        result.status.success()
            && out.lines().last()
                == Some(format!("verified-generation {version} {system}").as_str()),
        "generation {stage} failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(())
}

pub(super) fn verify(run: &Run, stage: &str, log: &str) -> Result<()> {
    let (version, system) = expected(stage)?;
    let text = fs::read_to_string(run.dir.join(format!("{stage}.console")))?;
    ensure!(
        text.contains(&format!("Linux version {version} "))
            && text.contains(&format!("init={system}/init"))
            && log.contains(&format!("verified-generation {version} {system}"))
            && (stage != "session" || log.contains("missing-generation-refused")),
        "wrong NixOS boot"
    );
    run.event(json!({"generation":stage,"kernel":version,"system":system}))
}
