//! The text of the diagnostics report (`diag.txt` on the boot stick): the facts of Settings > System, one per line,
//! in English (a file for whoever reads it on a PC). Pure: the owner reads the facts and writes the text.

use super::net;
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

/// The network block (item 41): the addresses and routes, each host's probes, and the tails of the two logs. The
/// same block goes into `diag.txt` and into the support logs.
pub fn render_network(net: &net::Facts, logs: &[(&str, String)]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "\n== network: ip -br addr ==\n{}", or_none(&net.addresses));
    let _ = writeln!(out, "\n== network: ip route ==\n{}", or_none(&net.routes));
    let _ = writeln!(out, "\n== hosts (Moonlight.conf) ==");
    if net.hosts.is_empty() {
        let _ = writeln!(out, "none");
    }
    for h in &net.hosts {
        let tcp = |ok: bool| if ok { "open" } else { "closed" };
        let http = h.http.map_or("no answer".to_string(), |c| format!("HTTP {c}"));
        let _ = writeln!(
            out,
            "host {} {}: tcp 47989 {}, tcp 47984 {}, serverinfo {} in {} ms",
            h.name,
            h.address,
            tcp(h.tcp_47989),
            tcp(h.tcp_47984),
            http,
            h.http_ms
        );
    }
    for (name, tail) in logs {
        let _ = writeln!(out, "\n== {name} (last lines) ==\n{tail}");
    }
    out
}

fn or_none(text: &str) -> &str {
    if text.is_empty() {
        "none"
    } else {
        text
    }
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
    fn the_network_block_has_the_hosts_probes_and_the_logs() {
        let net = net::Facts {
            addresses: "lo UNKNOWN 127.0.0.1/8".into(),
            routes: String::new(),
            hosts: vec![net::HostProbe {
                name: "ghost-pc".into(),
                address: "192.168.100.90".into(),
                tcp_47989: true,
                tcp_47984: false,
                http: Some(200),
                http_ms: 12,
            }],
        };
        let text = render_network(&net, &[("/tmp/luna.log", "start\nexit 1".into())]);
        assert!(text.contains("lo UNKNOWN 127.0.0.1/8"));
        assert!(text.contains("== network: ip route ==\nnone\n"));
        assert!(text.contains("host ghost-pc 192.168.100.90: tcp 47989 open, tcp 47984 closed, serverinfo HTTP 200 in 12 ms"));
        assert!(text.contains("== /tmp/luna.log (last lines) ==\nstart\nexit 1\n"));
    }

    #[test]
    fn no_host_and_no_answer_are_said_plainly() {
        let net = net::Facts::default();
        let text = render_network(&net, &[]);
        assert!(text.contains("== hosts (Moonlight.conf) ==\nnone\n"));
        let one = net::HostProbe { name: "a".into(), address: "10.0.0.2".into(), tcp_47989: false, tcp_47984: false, http: None, http_ms: 1000 };
        let text = render_network(&net::Facts { hosts: vec![one], ..net::Facts::default() }, &[]);
        assert!(text.contains("serverinfo no answer in 1000 ms"));
    }

    #[test]
    fn no_gpu_is_said_once() {
        let text = render(&SystemInfo::default());
        assert_eq!(text.matches("gpu: unknown").count(), 1);
    }
}
