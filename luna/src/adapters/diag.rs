//! Diagnostics owner: the facts of Settings > System (`read_system`: kernel, CPU, memory, GPUs with their drivers,
//! VA-API decode per codec, boot mode, the version file) and `moon-diag` (the report on the pendrive or in /tmp). Every
//! command has a time limit (`adapters/timed.rs`). A fact that cannot be read stays empty or unknown; nothing panics.
//! Answers: `Event::System` after `Request::SystemRefresh`, `Event::Diagnostics` after `Request::GenerateDiagnostics`.
//! The loop is tested with a fake `Machine` (`diag/tests.rs`); the parsers are pure (`diag/parse.rs`, fixtures in
//! `diag/fixtures/`).

mod parse;
#[cfg(test)]
mod tests;

use crate::adapters::timed::{self, RunError};
use crate::adapters::vault;
use crate::core::{BootMode, Decode, DiagError, Event, ReportPlace, Request, Support, SystemInfo, VaultState};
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
/// `moon-diag` collects logs, mounts the pendrive and waits a few seconds at its end.
const DIAG_LIMIT: Duration = Duration::from_secs(60);

/// `moon_diag`: the `moon-diag` script (a bare name is looked up in PATH).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub moon_diag: String,
}

/// What the owner reads and runs. The real one is `Real`; the tests use a fake.
pub trait Machine: Send {
    fn system(&mut self) -> SystemInfo;
    fn diagnostics(&mut self) -> Result<ReportPlace, DiagError>;
}

/// The real machine: the files under `/proc` and `/etc`, `lspci`, `vainfo` and `moon-diag`.
pub struct Real {
    pub moon_diag: String,
}

impl Machine for Real {
    fn system(&mut self) -> SystemInfo {
        read_system()
    }

    fn diagnostics(&mut self) -> Result<ReportPlace, DiagError> {
        match timed::output(&self.moon_diag, &[], DIAG_LIMIT) {
            Ok(text) => parse::report(&text).ok_or(DiagError::Failed),
            Err(RunError::NotFound) => Err(DiagError::NotInstalled),
            Err(RunError::Failed(m)) => {
                eprintln!("luna: diagnostics: {m}");
                Err(DiagError::Failed)
            }
        }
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
        let mut machine = Real { moon_diag: settings.moon_diag };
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
