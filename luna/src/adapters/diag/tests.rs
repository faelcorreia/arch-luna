use super::*;
use crate::core::{BootMode, Gpu, Support};
use std::sync::mpsc;

const VAINFO_INTEL: &str = include_str!("fixtures/vainfo_intel.txt");
const VAINFO_AMD: &str = include_str!("fixtures/vainfo_amd.txt");
const VAINFO_NVIDIA: &str = include_str!("fixtures/vainfo_nvidia.txt");
const VAINFO_NONE: &str = include_str!("fixtures/vainfo_none.txt");
const LSPCI_INTEL: &str = include_str!("fixtures/lspci_intel.txt");
const LSPCI_AMD: &str = include_str!("fixtures/lspci_amd.txt");
const LSPCI_HYBRID: &str = include_str!("fixtures/lspci_hybrid_nvidia.txt");
const MEMINFO: &str = include_str!("fixtures/meminfo.txt");
const CPUINFO: &str = include_str!("fixtures/cpuinfo.txt");
const CMDLINE_VENTOY: &str = include_str!("fixtures/cmdline_ventoy.txt");
const CMDLINE_PXE: &str = include_str!("fixtures/cmdline_pxe.txt");
const CMDLINE_PXE_NFS: &str = include_str!("fixtures/cmdline_pxe_nfs.txt");

fn all(s: Support) -> Decode {
    Decode { h264: s, hevc: s, av1: s }
}

#[test]
fn intel_decodes_all_three_codecs() {
    let d = parse::decode(VAINFO_INTEL);
    assert_eq!(d, Decode { h264: Support::Yes, hevc: Support::Yes, av1: Support::Yes });
}

#[test]
fn amd_without_av1_says_no_for_av1_only() {
    let d = parse::decode(VAINFO_AMD);
    assert_eq!(d, Decode { h264: Support::Yes, hevc: Support::Yes, av1: Support::No });
    assert!(!d.nothing_decodes());
}

#[test]
fn nvidia_through_libva_nvidia_decodes_all_three() {
    assert_eq!(parse::decode(VAINFO_NVIDIA), Decode { h264: Support::Yes, hevc: Support::Yes, av1: Support::Yes });
}

#[test]
fn an_encode_only_entrypoint_is_not_decode() {
    let d = parse::decode("      VAProfileH264Main               : VAEntrypointEncSlice\n");
    assert_eq!(d.h264, Support::No);
}

#[test]
fn a_vainfo_error_means_nothing_decodes() {
    let d = parse::decode(VAINFO_NONE);
    assert_eq!(d, all(Support::No));
    assert!(d.nothing_decodes());
}

#[test]
fn a_failed_vainfo_run_is_no_and_a_missing_one_is_unknown() {
    assert_eq!(decode_of(Err(RunError::Failed("vainfo: exit 1".into()))), all(Support::No));
    assert_eq!(decode_of(Err(RunError::NotFound)), all(Support::Unknown));
    assert_eq!(decode_of(Ok(VAINFO_INTEL.into())), parse::decode(VAINFO_INTEL));
}

#[test]
fn lspci_intel_gives_the_one_gpu_with_its_driver() {
    assert_eq!(
        parse::gpus(LSPCI_INTEL),
        vec![Gpu { name: "Intel Corporation Alder Lake-P GT2 [Iris Xe Graphics]".into(), driver: "i915".into() }]
    );
}

#[test]
fn lspci_amd_skips_the_audio_device_and_the_bridge() {
    assert_eq!(parse::gpus(LSPCI_AMD), vec![Gpu { name: "Advanced Micro Devices, Inc. [AMD/ATI] Renoir".into(), driver: "amdgpu".into() }]);
}

#[test]
fn lspci_hybrid_gives_both_gpus_with_their_drivers() {
    let gpus = parse::gpus(LSPCI_HYBRID);
    assert_eq!(gpus.len(), 2);
    assert_eq!((gpus[0].driver.as_str(), gpus[1].driver.as_str()), ("i915", "nvidia"));
    assert_eq!(gpus[1].name, "NVIDIA Corporation GA107M [GeForce RTX 3050 Mobile]");
}

#[test]
fn memory_is_read_in_mib_from_total_and_available() {
    assert_eq!(parse::memory(MEMINFO), (Some(15864), Some(12056)));
    assert_eq!(parse::memory("garbage"), (None, None));
}

#[test]
fn cpu_is_the_first_model_name() {
    assert_eq!(parse::cpu(CPUINFO), "11th Gen Intel(R) Core(TM) i7-1165G7 @ 2.80GHz");
    assert_eq!(parse::cpu(""), "");
}

#[test]
fn boot_mode_from_the_node_and_the_command_line() {
    // Ventoy: the node decides, whatever the command line holds.
    assert_eq!(parse::boot_mode(CMDLINE_VENTOY, true), BootMode::Ventoy);
    assert_eq!(parse::boot_mode(CMDLINE_VENTOY, false), BootMode::Unknown);
    assert_eq!(parse::boot_mode(CMDLINE_PXE, false), BootMode::Pxe);
    assert_eq!(parse::boot_mode(CMDLINE_PXE_NFS, false), BootMode::Pxe);
    assert_eq!(parse::boot_mode("BOOT_IMAGE=/vmlinuz quiet", false), BootMode::Unknown);
    assert_eq!(parse::boot_mode("", false), BootMode::Unknown);
}

#[test]
fn the_boot_mode_file_reads_the_command_line_and_the_node_path() {
    let dir = std::env::temp_dir().join(format!("luna-diag-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cmdline = dir.join("cmdline");
    std::fs::write(&cmdline, CMDLINE_PXE).unwrap();
    let absent = dir.join("no-such-node");
    assert_eq!(boot_mode(&cmdline, &absent), BootMode::Pxe);
    // A path that exists stands in for Ventoy's node.
    assert_eq!(boot_mode(&cmdline, &cmdline), BootMode::Ventoy);
    assert_eq!(boot_mode(&dir.join("no-cmdline"), &absent), BootMode::Unknown);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn version_is_the_first_line_and_empty_when_missing() {
    assert_eq!(parse::version("2026-11-26 1c2718a\n"), "2026-11-26 1c2718a");
    assert_eq!(parse::version("2026-11-26\n"), "2026-11-26");
    assert_eq!(parse::version(""), "");
}

/// A fake machine: the facts and the result of the save are set by the test. `logs` counts the support logs written.
struct Fake {
    info: SystemInfo,
    report: Result<(), DiagError>,
    logs: Vec<String>,
}

impl Machine for Fake {
    fn system(&mut self) -> SystemInfo {
        self.info.clone()
    }

    fn diagnostics(&mut self) -> Result<(), DiagError> {
        self.report.clone()
    }

    fn support_log(&mut self, reason: &str) -> Result<(), DiagError> {
        self.logs.push(reason.to_string());
        Ok(())
    }
}

fn fake() -> Fake {
    Fake { info: SystemInfo::default(), report: Ok(()), logs: Vec::new() }
}

#[test]
fn the_loop_answers_each_request_in_order_and_ignores_others() {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    req_tx.send(Request::SystemRefresh).unwrap();
    req_tx.send(Request::DisplayRefresh).unwrap();
    req_tx.send(Request::GenerateDiagnostics).unwrap();
    drop(req_tx);
    let info = SystemInfo { kernel: "6.18.0".into(), ..SystemInfo::default() };
    let mut fake = Fake { info: info.clone(), ..fake() };
    serve(&mut fake, &req_rx, &ev_tx);
    drop(ev_tx);
    let events: Vec<Event> = ev_rx.iter().collect();
    assert_eq!(events, vec![Event::System(info), Event::Diagnostics(Ok(()))]);
}

#[test]
fn a_report_with_no_stick_reaches_the_core() {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    req_tx.send(Request::GenerateDiagnostics).unwrap();
    drop(req_tx);
    let mut fake = Fake { report: Err(DiagError::NoStick), ..fake() };
    serve(&mut fake, &req_rx, &ev_tx);
    drop(ev_tx);
    assert_eq!(ev_rx.iter().collect::<Vec<_>>(), vec![Event::Diagnostics(Err(DiagError::NoStick))]);
}

#[test]
fn a_support_log_is_written_once_per_gap_and_never_answered() {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    req_tx.send(Request::SupportLog { reason: "first".into() }).unwrap();
    req_tx.send(Request::SupportLog { reason: "inside the gap".into() }).unwrap();
    drop(req_tx);
    let mut fake = fake();
    serve(&mut fake, &req_rx, &ev_tx);
    drop(ev_tx);
    assert_eq!(fake.logs, vec!["first".to_string()]);
    assert!(ev_rx.iter().next().is_none());
}
