//! System on the drawing side (Settings row 8): the facts the owner read, the resolution and IP the core reads, the
//! decode per codec, the boot mode and the diagnostics line. Slint decides the text (`ui/screens/system.slint`); this
//! maps the core's state to codes and strings. Codes: decode 0 unknown, 1 yes, 2 no; boot 0 unknown, 1 Ventoy, 2 PXE;
//! vault 0 none; diagnostics 0 idle, 1 running, 2 saved on the pendrive, 3 saved in /tmp (`report` the path), 4 not
//! installed, 5 failed. RAM is in MiB, -1 when unknown.

use super::{GpuItem, MainWindow};
use crate::core::{BootMode, Core, DiagState, DiagError, ReportPlace, Support};
use slint::{ModelRc, VecModel};

pub fn draw(w: &MainWindow, core: &Core) {
    let info = core.system().info();
    w.set_system_open(core.system().is_open());
    w.set_system_version(info.version.as_str().into());
    w.set_system_kernel(info.kernel.as_str().into());
    w.set_system_cpu(info.cpu.as_str().into());
    w.set_system_ram_total(info.ram_total_mib.map_or(-1, |v| v as i32));
    w.set_system_ram_free(info.ram_free_mib.map_or(-1, |v| v as i32));
    let gpus: Vec<GpuItem> = info.gpus.iter().map(|g| GpuItem { name: g.name.as_str().into(), driver: g.driver.as_str().into() }).collect();
    w.set_system_gpus(ModelRc::new(VecModel::from(gpus)));
    w.set_decode_h264(support_code(info.decode.h264));
    w.set_decode_hevc(support_code(info.decode.hevc));
    w.set_decode_av1(support_code(info.decode.av1));
    w.set_system_no_decode(info.decode.nothing_decodes());
    w.set_system_resolution(core.system_resolution().unwrap_or_default().into());
    w.set_system_ip(core.system_ip().unwrap_or_default().into());
    w.set_system_boot(boot_code(info.boot));
    w.set_system_scroll(core.system().scroll() as i32);
    let (code, report) = diag_code(core.system().diag());
    w.set_system_diag(code);
    w.set_system_report(report.into());
}

fn support_code(s: Support) -> i32 {
    match s {
        Support::Unknown => 0,
        Support::Yes => 1,
        Support::No => 2,
    }
}

fn boot_code(b: BootMode) -> i32 {
    match b {
        BootMode::Unknown => 0,
        BootMode::Ventoy => 1,
        BootMode::Pxe => 2,
        // The screen has no text for it yet (the System screen is item 18's); the code is kept for it.
        BootMode::LunaData => 3,
    }
}

/// The code of the diagnostics line, and the path of a report saved in /tmp ("" otherwise).
fn diag_code(d: &DiagState) -> (i32, String) {
    match d {
        DiagState::Idle => (0, String::new()),
        DiagState::Running => (1, String::new()),
        DiagState::Saved(ReportPlace::Pendrive) => (2, String::new()),
        DiagState::Saved(ReportPlace::Local(path)) => (3, path.clone()),
        DiagState::Failed(DiagError::NotInstalled) => (4, String::new()),
        DiagState::Failed(DiagError::Failed) => (5, String::new()),
    }
}
