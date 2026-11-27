//! The text of the diagnostics report (`diag.txt` on the boot stick): the facts of Settings > System, one per line,
//! in English (a file for whoever reads it on a PC). Pure: the owner reads the facts and writes the text.

use crate::core::SystemInfo;
use std::fmt::Write;

/// One `label: value` line per fact. An unknown fact reads "unknown", as on the screen.
pub fn render(info: &SystemInfo) -> String {
    let mut out = String::from("Arch Luna diagnostics\n");
    let known = |s: &str| if s.is_empty() { "unknown".to_string() } else { s.to_string() };
    let _ = writeln!(out, "version: {}", known(&info.version));
    let _ = writeln!(out, "kernel: {}", known(&info.kernel));
    let _ = writeln!(out, "cpu: {}", known(&info.cpu));
    let mib = |v: Option<u64>| v.map_or("unknown".to_string(), |v| format!("{v} MiB"));
    let _ = writeln!(out, "ram total: {}", mib(info.ram_total_mib));
    let _ = writeln!(out, "ram free: {}", mib(info.ram_free_mib));
    if info.gpus.is_empty() {
        let _ = writeln!(out, "gpu: unknown");
    }
    for gpu in &info.gpus {
        let _ = writeln!(out, "gpu: {} (driver {})", gpu.name, known(&gpu.driver));
    }
    let _ = writeln!(out, "decode h264: {:?}", info.decode.h264);
    let _ = writeln!(out, "decode hevc: {:?}", info.decode.hevc);
    let _ = writeln!(out, "decode av1: {:?}", info.decode.av1);
    let _ = writeln!(out, "boot: {:?}", info.boot);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{BootMode, Decode, Gpu, Support};

    #[test]
    fn every_fact_has_a_line_and_unknown_reads_unknown() {
        let info = SystemInfo {
            version: "2026-11-27".into(),
            kernel: "6.18.0".into(),
            cpu: String::new(),
            ram_total_mib: Some(16000),
            ram_free_mib: None,
            gpus: vec![Gpu { name: "Intel UHD".into(), driver: "i915".into() }],
            decode: Decode { h264: Support::Yes, hevc: Support::No, av1: Support::Unknown },
            boot: BootMode::Ventoy,
            ..SystemInfo::default()
        };
        let text = render(&info);
        assert!(text.starts_with("Arch Luna diagnostics\n"));
        assert!(text.contains("kernel: 6.18.0\n"));
        assert!(text.contains("cpu: unknown\n"));
        assert!(text.contains("ram total: 16000 MiB\n"));
        assert!(text.contains("ram free: unknown\n"));
        assert!(text.contains("gpu: Intel UHD (driver i915)\n"));
        assert!(text.contains("decode hevc: No\n"));
        assert!(text.contains("boot: Ventoy\n"));
    }

    #[test]
    fn no_gpu_is_said_once() {
        let text = render(&SystemInfo::default());
        assert_eq!(text.matches("gpu: unknown").count(), 1);
    }
}
