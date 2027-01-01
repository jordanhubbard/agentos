use clap::{Parser, Subcommand};
use xtask::{
    cmd_ci_matrix, cmd_extract_freebsd_file, cmd_fault_inject, cmd_fetch_guest, cmd_gen_abi,
    cmd_gen_caps, cmd_gen_channels, cmd_gen_image, cmd_gen_pd_bundle, cmd_gen_policy,
    cmd_guest_profile, cmd_guest_timing, cmd_host_test, cmd_policy_check, cmd_release,
    cmd_render_deck, cmd_run_tests, cmd_sdk_provenance, cmd_setup, cmd_test, cmd_test_api,
    CiMatrixArgs, ExtractFreebsdFileArgs, FaultInjectArgs, FetchGuestArgs, GenAbiArgs, GenCapsArgs,
    GenChannelsArgs, GenImageArgs, GenPdBundleArgs, GenPolicyArgs, GuestProfileArgs,
    GuestScenarioArgs, GuestTimingCompareArgs, HostTestArgs, PolicyCheckArgs, QemuLaunchArgs,
    ReleaseArgs, RenderDeckArgs, RunTestsArgs, SdkProvenanceArgs, SetupArgs, TestApiArgs, TestArgs,
};

#[derive(Parser)]
#[command(name = "xtask", about = "agentOS workspace task runner")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run an evidence-producing qualification scenario.
    Qualify(cmd_test::qualification::Args),
    /// Prepare paired diagnostic boot media interactively on a Linux host.
    #[cfg(target_os = "linux")]
    InstallMedia,
    /// Replay a capped, nonconvergent and admitted RAM pressure trial.
    #[cfg(target_os = "linux")]
    CheckRamPressure {
        #[arg(required = true, num_args = 3)]
        runs: Vec<std::path::PathBuf>,
    },
    /// Verify a cancelled direct transfer with a held disk write.
    #[cfg(target_os = "linux")]
    CheckFpCancel { run: std::path::PathBuf },
    /// Verify a staged transfer stopped after losing storage and both receivers.
    #[cfg(target_os = "linux")]
    CheckFpLoss { run: std::path::PathBuf },
    /// Replay a mixed soak against a full source revision.
    CheckSoak {
        run: std::path::PathBuf,
        revision: String,
    },
    /// Verify two or more complete, independent v7 recovery matrices.
    #[cfg(target_os = "linux")]
    CheckRecoveryDeadline {
        #[arg(required = true, num_args = 2..)]
        runs: Vec<std::path::PathBuf>,
    },
    /// Check direct v7 transfer receipts and enforce the application deadline.
    #[cfg(target_os = "linux")]
    CheckFpSeries {
        #[arg(required = true, num_args = 3..)]
        runs: Vec<std::path::PathBuf>,
    },
    /// Alternate resource evidence and guest evidence paths for each transfer.
    #[cfg(target_os = "linux")]
    CheckLiveFence {
        /// Compare three default receivers followed by three single-thread receivers.
        #[arg(long)]
        compare_tcg: bool,
        /// Compare three guest36 receivers with three 50 ms block-service receivers.
        #[arg(long, conflicts_with = "compare_tcg")]
        compare_block50: bool,
        #[arg(required = true, num_args = 6..)]
        pairs: Vec<std::path::PathBuf>,
    },
    #[cfg(target_os = "linux")]
    #[command(hide = true)]
    QualificationGuard(cmd_test::qualification::Args),
    #[cfg(target_os = "linux")]
    #[command(hide = true)]
    QualificationInner(cmd_test::qualification::Args),
    #[command(hide = true)]
    QualificationArmOperator,
    #[command(hide = true)]
    QualificationController,
    #[cfg(target_os = "linux")]
    #[command(hide = true)]
    QualificationReconcile,
    #[command(hide = true)]
    QualificationReplica,
    #[command(hide = true)]
    QualificationSupervisor,
    #[cfg(target_os = "linux")]
    #[command(hide = true)]
    QualificationBroker,
    #[cfg(target_os = "linux")]
    #[command(hide = true)]
    QualificationGateway,
    #[cfg(target_os = "linux")]
    #[command(hide = true)]
    QualificationColdBoot,
    #[cfg(target_os = "linux")]
    #[command(hide = true)]
    QualificationMonitor,
    #[cfg(target_os = "linux")]
    #[command(hide = true)]
    QualificationInstalledNode,
    #[cfg(target_os = "linux")]
    #[command(hide = true)]
    QualificationRotationIssuer,
    #[cfg(target_os = "linux")]
    #[command(hide = true)]
    QualificationFenceOperator {
        #[arg(long)]
        resume: bool,
    },
    #[cfg(target_os = "linux")]
    #[command(hide = true)]
    QualificationRecoveryClient { config: String, args: Vec<String> },
    /// Verify a running guest through a functional interactive SSH session.
    GuestSession(xtask::guest_session::GuestSessionArgs),
    /// Compile and run host-side TAP test suites (API + integration)
    Test(HostTestArgs),
    /// Build the seL4 image and run a QEMU boot test
    #[command(name = "qemu-test")]
    QemuTest(TestArgs),
    /// Build and launch QEMU interactively from profile or scenario data.
    #[command(name = "qemu-launch")]
    QemuLaunch(QemuLaunchArgs),
    /// Run fault injection tests
    FaultInject(FaultInjectArgs),
    /// Set up the development environment
    Setup(SetupArgs),
    /// Execute a guest profile's bounded artifact acquisition recipe
    FetchGuest(FetchGuestArgs),
    /// Seed a fresh ext4 root copy for Debian key-only SSH on the test network.
    SeedGuest(xtask::cmd_seed_guest::SeedGuestArgs),
    /// Build the deterministic Linux x86 userspace qualification initramfs.
    BuildX86Initramfs,
    /// Write and fsync a fresh Intel qualification disk, then verify a cold boot.
    X86Storage {
        #[arg(long, default_value_t = 300)]
        timeout_secs: u64,
    },
    /// Install pinned Arch Linux, reboot it, and retain the qualification evidence.
    X86ArchInstall {
        #[arg(long, default_value_t = 3600)]
        timeout_secs: u64,
        #[arg(long, default_value_t = 12225)]
        ssh_port: u16,
    },
    /// Automated release (version bump + git tag)
    Release(ReleaseArgs),
    /// Render the release presentation and its deterministic QA receipt.
    #[command(name = "render-deck")]
    RenderDeck(RenderDeckArgs),
    /// Run the libvmm CI test matrix
    CiMatrix(CiMatrixArgs),
    /// Compile and run the API test suite only (TAP output)
    TestApi(TestApiArgs),
    /// Build and run the seL4-target TAP test image in QEMU
    #[command(name = "run-tests")]
    RunTests(RunTestsArgs),
    /// Generate (or validate) per-PD ABI tables; fails on opcode/channel collisions
    #[command(name = "gen-abi")]
    GenAbi(GenAbiArgs),
    /// Generate deterministic root-task capability slot layout constants
    #[command(name = "gen-caps")]
    GenCaps(GenCapsArgs),
    /// Generate typed channel IDs from the Microkit system XML
    #[command(name = "gen-channels")]
    GenChannels(GenChannelsArgs),
    /// Compile a text capability policy into its packed binary form
    #[command(name = "gen-policy")]
    GenPolicy(GenPolicyArgs),
    /// Extract one regular file from a FreeBSD UFS2 disk image
    #[command(name = "extract-freebsd-file")]
    ExtractFreebsdFile(ExtractFreebsdFileArgs),
    /// Report the provenance of every vendored external source
    #[command(name = "sdk-provenance")]
    SdkProvenance(SdkProvenanceArgs),
    /// Reject repository-owned files forbidden by the project constitution
    #[command(name = "policy-check")]
    PolicyCheck(PolicyCheckArgs),
    /// Pack ELFs + cap init data into a bootable agentos.img (replaces microkit binary)
    GenImage(GenImageArgs),
    /// Pack PD ELFs into a .pd_bundle blob for embedding into root_task.elf
    #[command(name = "gen-pd-bundle")]
    GenPdBundle(GenPdBundleArgs),
    /// Validate source profiles or compile one bounded target manifest.
    #[command(name = "guest-profile")]
    GuestProfile(GuestProfileArgs),
    /// Resolve a bounded multi-profile host scenario.
    #[command(name = "guest-scenario")]
    GuestScenario(GuestScenarioArgs),
    /// Compare successful Ubuntu and pinned-Debian boot timing receipts.
    #[command(name = "guest-boot-timing-compare")]
    GuestBootTimingCompare(GuestTimingCompareArgs),
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Cmd::Qualify(a) => cmd_test::qualification::run(a),
        #[cfg(target_os = "linux")]
        Cmd::InstallMedia => cmd_test::qualification::install_menu::run(),
        #[cfg(target_os = "linux")]
        Cmd::CheckRamPressure { runs } => cmd_test::qualification::check_ram_pressure(&runs),
        #[cfg(target_os = "linux")]
        Cmd::CheckFpCancel { run } => cmd_test::qualification::check_fp_cancel(&run),
        #[cfg(target_os = "linux")]
        Cmd::CheckFpLoss { run } => cmd_test::qualification::check_fp_loss(&run),
        #[cfg(target_os = "linux")]
        Cmd::CheckRecoveryDeadline { runs } => {
            cmd_test::qualification::check_recovery_deadline(&runs)
        }
        Cmd::CheckSoak { run, revision } => cmd_test::qualification::check_soak(&run, &revision),
        #[cfg(target_os = "linux")]
        Cmd::CheckFpSeries { runs } => cmd_test::qualification::check_fp_series(&runs, false),
        #[cfg(target_os = "linux")]
        Cmd::CheckLiveFence {
            pairs,
            compare_tcg,
            compare_block50,
        } => {
            use cmd_test::qualification::{compare_live, Comparison};
            if compare_block50 {
                compare_live(&pairs, Comparison::Block50)
            } else if compare_tcg {
                compare_live(&pairs, Comparison::Tcg)
            } else {
                cmd_test::qualification::check_fp_series(&pairs, true)
            }
        }
        #[cfg(target_os = "linux")]
        Cmd::QualificationGuard(a) => cmd_test::qualification::guard(a),
        #[cfg(target_os = "linux")]
        Cmd::QualificationInner(a) => cmd_test::qualification::inner(a),
        Cmd::QualificationArmOperator => cmd_test::qualification::arm_operator(),
        Cmd::QualificationController => cmd_test::qualification::controller(),
        #[cfg(target_os = "linux")]
        Cmd::QualificationReconcile => cmd_test::qualification::reconcile(),
        Cmd::QualificationReplica => cmd_test::qualification::receive(),
        Cmd::QualificationSupervisor => cmd_test::qualification::worker(),
        #[cfg(target_os = "linux")]
        Cmd::QualificationBroker => cmd_test::qualification::broker(),
        #[cfg(target_os = "linux")]
        Cmd::QualificationGateway => cmd_test::qualification::gateway(),
        #[cfg(target_os = "linux")]
        Cmd::QualificationColdBoot => cmd_test::qualification::cold_boot(),
        #[cfg(target_os = "linux")]
        Cmd::QualificationMonitor => cmd_test::qualification::monitor(),
        #[cfg(target_os = "linux")]
        Cmd::QualificationInstalledNode => cmd_test::qualification::installed_node(),
        #[cfg(target_os = "linux")]
        Cmd::QualificationRotationIssuer => cmd_test::qualification::rotation_issuer(),
        #[cfg(target_os = "linux")]
        Cmd::QualificationFenceOperator { resume } => {
            cmd_test::qualification::fence_operator(resume)
        }
        #[cfg(target_os = "linux")]
        Cmd::QualificationRecoveryClient { config, args } => {
            cmd_test::qualification::recovery_client(config, args)
        }
        Cmd::GuestSession(a) => xtask::guest_session::run(&a),
        Cmd::Test(a) => cmd_host_test::run(&a),
        Cmd::QemuTest(a) => cmd_test::run(&a),
        Cmd::QemuLaunch(a) => cmd_test::launch(&a),
        Cmd::FaultInject(a) => cmd_fault_inject::run(&a),
        Cmd::Setup(a) => cmd_setup::run(&a),
        Cmd::FetchGuest(a) => cmd_fetch_guest::run(&a),
        Cmd::SeedGuest(a) => xtask::cmd_seed_guest::run(&a),
        Cmd::BuildX86Initramfs => cmd_fetch_guest::build_x86_initramfs(),
        Cmd::X86Storage { timeout_secs } => cmd_test::run_x86_storage(timeout_secs),
        Cmd::X86ArchInstall {
            timeout_secs,
            ssh_port,
        } => cmd_test::run_x86_arch_install(timeout_secs, ssh_port),
        Cmd::Release(a) => cmd_release::run(&a),
        Cmd::RenderDeck(a) => cmd_render_deck::run(&a),
        Cmd::CiMatrix(a) => cmd_ci_matrix::run(&a),
        Cmd::TestApi(a) => cmd_test_api::run(&a),
        Cmd::RunTests(a) => cmd_run_tests::run(&a),
        Cmd::GenAbi(a) => cmd_gen_abi::run(&a),
        Cmd::GenCaps(a) => cmd_gen_caps::run(&a),
        Cmd::GenChannels(a) => cmd_gen_channels::run(&a),
        Cmd::GenPolicy(a) => cmd_gen_policy::run(&a),
        Cmd::ExtractFreebsdFile(a) => cmd_extract_freebsd_file::run(&a),
        Cmd::SdkProvenance(a) => cmd_sdk_provenance::run(&a),
        Cmd::PolicyCheck(a) => cmd_policy_check::run(&a),
        Cmd::GenImage(a) => cmd_gen_image::run(&a),
        Cmd::GenPdBundle(a) => cmd_gen_pd_bundle::run(&a),
        Cmd::GuestProfile(a) => cmd_guest_profile::run(&a),
        Cmd::GuestScenario(a) => xtask::guest_scenario::run(&a),
        Cmd::GuestBootTimingCompare(a) => cmd_guest_timing::run(&a),
    }
}
