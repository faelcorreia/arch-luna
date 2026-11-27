//! Power off (item 18): the Power tab's item asks first ("Power off?", A/B, Cancel by default). The confirmed answer
//! goes to `vault.rs` (`power_off_now`), which writes the settings first when this session holds the password, and
//! then asks the owner `adapters/power.rs`. The overlay menu opens the same popup. Tests in `core/power/tests.rs`.

use super::types::Request;
use super::{ConfirmKind, Core};

impl Core {
    /// Accept on item `i` of Power: item 0 asks for the power-off confirmation, nothing else.
    pub(super) fn activate_power(&mut self, i: usize) -> Vec<Request> {
        if i == 0 {
            self.open_confirm(ConfirmKind::PowerOff);
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
