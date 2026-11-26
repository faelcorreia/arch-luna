//! Pure parsers of the facts of Settings > System and of the line `moon-diag` ends with. Each takes the text of one
//! source (fixtures in `diag/fixtures/`) and gives the value, or nothing when the text does not hold it.

use crate::core::{BootMode, Decode, Gpu, ReportPlace, Support};

/// `/etc/luna/version`: its first line, "" when there is none.
pub fn version(text: &str) -> String {
    text.lines().next().unwrap_or("").trim().to_string()
}

/// `/proc/sys/kernel/osrelease`.
pub fn kernel(text: &str) -> String {
    text.trim().to_string()
}

/// The first `model name` of `/proc/cpuinfo`.
pub fn cpu(text: &str) -> String {
    text.lines()
        .find_map(|l| l.strip_prefix("model name"))
        .and_then(|rest| rest.split_once(':'))
        .map(|(_, model)| model.trim().to_string())
        .unwrap_or_default()
}

/// `/proc/meminfo`: (total, available) in MiB. `MemAvailable` is what a program can still get, the "free" of the screen.
pub fn memory(text: &str) -> (Option<u64>, Option<u64>) {
    let kib = |key: &str| {
        text.lines().find_map(|l| {
            let rest = l.strip_prefix(key)?.strip_prefix(':')?;
            rest.split_whitespace().next()?.parse::<u64>().ok()
        })
    };
    (kib("MemTotal").map(|k| k / 1024), kib("MemAvailable").map(|k| k / 1024))
}

/// The boot mode. A Ventoy boot leaves Ventoy's device-mapper node (`/dev/mapper/ventoy`), so `ventoy_node` says it.
/// A PXE boot passes the server of the image to archiso (`archiso_http_srv=`, `archiso_nfs_srv=`, `archiso_nbd_srv=`)
/// on the kernel command line `cmdline` (`/proc/cmdline`).
pub fn boot_mode(cmdline: &str, ventoy_node: bool) -> BootMode {
    if ventoy_node {
        return BootMode::Ventoy;
    }
    const PXE_KEYS: [&str; 3] = ["archiso_http_srv=", "archiso_nfs_srv=", "archiso_nbd_srv="];
    let pxe = cmdline.split_whitespace().any(|w| PXE_KEYS.iter().any(|k| w.starts_with(k)));
    if pxe {
        BootMode::Pxe
    } else {
        BootMode::Unknown
    }
}

/// `lspci -k`: the display controllers (VGA, 3D, display) with the kernel driver in use. Other devices are skipped,
/// with their driver lines.
pub fn gpus(text: &str) -> Vec<Gpu> {
    let mut gpus = Vec::new();
    let mut current: Option<Gpu> = None;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if line.starts_with(char::is_whitespace) {
            if let (Some(gpu), Some(driver)) = (current.as_mut(), line.trim().strip_prefix("Kernel driver in use:")) {
                gpu.driver = driver.trim().to_string();
            }
        } else {
            gpus.extend(current.take());
            current = gpu_header(line);
        }
    }
    gpus.extend(current);
    gpus
}

/// A device line of `lspci`: `00:02.0 VGA compatible controller: Intel Corporation ... (rev 0c)`.
fn gpu_header(line: &str) -> Option<Gpu> {
    let (_, rest) = line.split_once(' ')?;
    let (class, name) = rest.split_once(": ")?;
    let is_display = ["VGA compatible controller", "3D controller", "Display controller"].iter().any(|c| class.contains(c));
    if !is_display {
        return None;
    }
    let name = match name.rfind(" (rev ") {
        Some(i) => &name[..i],
        None => name,
    };
    Some(Gpu { name: name.trim().to_string(), driver: String::new() })
}

/// `vainfo`: a profile with the `VAEntrypointVLD` entrypoint decodes in hardware. A codec with no such profile does
/// not (the answer is known, so it is `No`); the caller decides when the answer is missing.
pub fn decode(text: &str) -> Decode {
    let mut d = Decode { h264: Support::No, hevc: Support::No, av1: Support::No };
    for line in text.lines() {
        let Some((profile, entry)) = line.trim().split_once(':') else { continue };
        if entry.trim() != "VAEntrypointVLD" {
            continue;
        }
        let profile = profile.trim();
        if profile.starts_with("VAProfileH264") {
            d.h264 = Support::Yes;
        } else if profile.starts_with("VAProfileHEVC") {
            d.hevc = Support::Yes;
        } else if profile.starts_with("VAProfileAV1") {
            d.av1 = Support::Yes;
        }
    }
    d
}

/// The last line of `moon-diag`'s stdout: `report: pendrive`, or `report: local <path>` when there is no pendrive.
pub fn report(stdout: &str) -> Option<ReportPlace> {
    stdout.lines().rev().find_map(|line| {
        let line = line.trim();
        if line == "report: pendrive" {
            Some(ReportPlace::Pendrive)
        } else {
            line.strip_prefix("report: local ").map(|path| ReportPlace::Local(path.trim().to_string()))
        }
    })
}
