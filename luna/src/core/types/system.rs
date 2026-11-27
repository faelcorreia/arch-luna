//! System data: what Settings > System shows about the machine. Plain data, read by `adapters/diag.rs`. An unknown
//! fact is an empty string, `None` or `Unknown`; the screen says "unknown" for it.

/// A GPU of the machine (`lspci -k`): its name, and the kernel driver in use ("" when there is none).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gpu {
    pub name: String,
    pub driver: String,
}

/// Whether a codec decodes in hardware (a VA-API profile with the decode entrypoint). `Unknown` when `vainfo` is missing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Support {
    #[default]
    Unknown,
    Yes,
    No,
}

/// Hardware decode per codec.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Decode {
    pub h264: Support,
    pub hevc: Support,
    pub av1: Support,
}

impl Decode {
    /// Every codec is known not to decode in hardware: Moonlight would fall back to software decoding.
    pub fn nothing_decodes(&self) -> bool {
        [self.h264, self.hevc, self.av1].iter().all(|s| *s == Support::No)
    }
}

/// How the system was booted: from the Ventoy pendrive or over the network (PXE). `Unknown` when the kernel command
/// line says neither.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BootMode {
    #[default]
    Unknown,
    Ventoy,
    Pxe,
    /// A dd-flashed pendrive with the LUNADATA partition (`scripts/flash.sh`); the boot device is found by ID.
    LunaData,
}

/// Why the vault has no storage: the boot device cannot be found by ID (PXE, or no boot media), or the boot pendrive
/// has neither the Ventoy data partition nor a LUNADATA partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultWhy {
    NoBootDevice,
    NoPersistentStorage,
}

/// The vault on the boot pendrive: `None` (no `conf.tar.enc` yet), `Locked` (a file, no password in this session),
/// `Open` (a password was accepted or saved in this session), or `Unavailable` (no storage to use).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum VaultState {
    #[default]
    None,
    Locked,
    Open,
    Unavailable(VaultWhy),
}

/// Why a vault operation failed. Nothing in it carries the password or the contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultError {
    /// The password does not open the file: the padding is wrong, or the decrypted bytes are not a readable archive
    /// (a file that is damaged reads the same way; the vault cannot tell them apart).
    WrongPassword,
    /// An archive entry was refused (absolute, `..`, escaping link, device file, path outside the allowed set).
    Refused,
    /// The pendrive could not be mounted or written.
    Mount,
    /// The vault has no storage (see `VaultWhy`).
    Unavailable(VaultWhy),
    /// Another I/O error while reading or writing the files.
    Io,
}

/// The facts of Settings > System that the owner reads. Memory is in MiB; `None` when it could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemInfo {
    /// The Arch Luna version (`/etc/luna/version`, written at the ISO build).
    pub version: String,
    pub kernel: String,
    pub cpu: String,
    pub ram_total_mib: Option<u64>,
    pub ram_free_mib: Option<u64>,
    pub gpus: Vec<Gpu>,
    pub decode: Decode,
    pub boot: BootMode,
    pub vault: VaultState,
}

/// Where `moon-diag` wrote its report: the Ventoy pendrive, or `/tmp` when there is no pendrive (the path).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportPlace {
    Pendrive,
    Local(String),
}

/// Why the report was not written: `moon-diag` is not installed, or it failed or was killed after its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagError {
    NotInstalled,
    Failed,
}
