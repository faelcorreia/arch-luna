//! Diagnostics owner: the facts of Settings > System (`read_system`: kernel, CPU, memory, GPUs with their drivers,
//! VA-API decode per codec, boot mode, the version file) and "Save diagnostics": the same facts written to `diag.txt`
//! on the boot stick (`diag/report.rs` makes the text; `vault::owner::save_file` mounts the stick the locator found,
//! never a scan). Every command has a time limit (`adapters/timed.rs`). A fact that cannot be read stays empty or
//! unknown; nothing panics. Answers: `Event::System` after `Request::SystemRefresh`, `Event::Diagnostics` after
//! `Request::GenerateDiagnostics`. The loop is tested with a fake `Machine` (`diag/tests.rs`); the parsers and the
//! report text are pure (`diag/parse.rs`, `diag/report.rs`, fixtures in `diag/fixtures/`).

mod parse;
mod report;
#[cfg(test)]
mod tests;

use crate::adapters::timed::{self, RunError};
use crate::adapters::vault;
use crate::core::{BootMode, Decode, DiagError, Event, Request, Support, SystemInfo, VaultError, VaultState};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

const VERSION_FILE: &str = "/etc/luna/version";
const KERNEL_FILE: &str = "/proc/sys/kernel/osrelease";
const CPUINFO_FILE: &str = "/proc/cpuinfo";
const MEMINFO_FILE: &str = "/proc/meminfo";
const CMDLINE_FILE: &str = "/proc/cmdline";
/// Ventoy's device-mapper node: it exists while a Ventoy pendrive is the boot medium.
const VENTOY_NODE: &str = "/dev/mapper/ventoy";
/// `lspci` and `vainfo` are quick reads.
const READ_LIMIT: Duration = Duration::from_secs(10);
/// The report on the boot stick, at its root.
pub const REPORT_FILE: &str = "diag.txt";

/// `moon_usb`: the `moon-usb` script, which mounts the stick for the report (a bare name is looked up in PATH).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub moon_usb: String,
}

/// What the owner reads and runs. The real one is `Real`; the tests use a fake.
pub trait Machine: Send {
    fn system(&mut self) -> SystemInfo;
    /// Writes the report on the boot stick. `NoStick` when the locator finds no storage (PXE, or another stick).
    fn diagnostics(&mut self) -> Result<(), DiagError>;
}

/// The real machine: the files under `/proc` and `/etc`, `lspci` and `vainfo`, and the boot stick through the vault.
pub struct Real {
    pub moon_usb: String,
}

impl Machine for Real {
    fn system(&mut self) -> SystemInfo {
        read_system()
    }

    fn diagnostics(&mut self) -> Result<(), DiagError> {
        let body = report::render(&read_system());
        let roots = vault::locate::Roots::from_env();
        vault::owner::save_file(&self.moon_usb, &roots, REPORT_FILE, body.as_bytes()).map_err(|e| match e {
            VaultError::Unavailable(why) => {
                eprintln!("luna: diagnostics: no boot stick ({why:?})");
                DiagError::NoStick
            }
            other => {
                eprintln!("luna: diagnostics: {other:?}");
                DiagError::Failed
            }
        })
    }
}

/// Reads every fact. A source that cannot be read leaves its fact empty or unknown.
pub fn read_system() -> SystemInfo {
    let (ram_total_mib, ram_free_mib) = parse::memory(&read(MEMINFO_FILE));
    SystemInfo {
        version: parse::version(&read(VERSION_FILE)),
        kernel: parse::kernel(&read(KERNEL_FILE)),
        cpu: parse::cpu(&read(CPUINFO_FILE)),
        ram_total_mib,
        ram_free_mib,
        gpus: timed::output("lspci", &["-k"], READ_LIMIT).map(|t| parse::gpus(&t)).unwrap_or_default(),
        decode: decode_of(timed::output("vainfo", &[], READ_LIMIT)),
        boot: match vault::owner::located_kind(&vault::locate::Roots::from_env()) {
            Some(vault::locate::Kind::LunaData) => BootMode::LunaData,
            _ => boot_mode(Path::new(CMDLINE_FILE), Path::new(VENTOY_NODE)),
        },
        vault: VaultState::None,
    }
}

/// The boot mode from the command line file and the Ventoy node. The paths are arguments, so the tests use temp files.
pub fn boot_mode(cmdline_file: &Path, ventoy_node: &Path) -> BootMode {
    let cmdline = std::fs::read_to_string(cmdline_file).unwrap_or_default();
    parse::boot_mode(&cmdline, ventoy_node.exists())
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// The answer of `vainfo`: no program is unknown; a run that fails (no driver for the GPU) means no codec decodes in
/// hardware; a run that answers is read by `parse::decode`.
fn decode_of(answer: Result<String, RunError>) -> Decode {
    match answer {
        Ok(text) => parse::decode(&text),
        Err(RunError::NotFound) => Decode::default(),
        Err(RunError::Failed(_)) => Decode { h264: Support::No, hevc: Support::No, av1: Support::No },
    }
}

/// Starts the owner thread. The receiver gets `Event`s; requests go to the returned sender.
pub fn spawn(settings: Settings) -> (Sender<Request>, Receiver<Event>) {
    let (req_tx, req_rx) = mpsc::channel();
    let (ev_tx, ev_rx) = mpsc::channel();
    let spawned = thread::Builder::new().name("luna-diag".into()).spawn(move || {
        let mut machine = Real { moon_usb: settings.moon_usb };
        serve(&mut machine, &req_rx, &ev_tx);
    });
    if let Err(e) = spawned {
        eprintln!("luna: diagnostics thread: {e}");
    }
    (req_tx, ev_rx)
}

/// Answers each request in order until the requests are closed or the core is gone. Other owners' requests are ignored.
pub fn serve(machine: &mut dyn Machine, jobs: &Receiver<Request>, out: &Sender<Event>) {
    while let Ok(req) = jobs.recv() {
        let event = match req {
            Request::SystemRefresh => Event::System(machine.system()),
            Request::GenerateDiagnostics => Event::Diagnostics(machine.diagnostics()),
            _ => continue,
        };
        if out.send(event).is_err() {
            return;
        }
    }
}
