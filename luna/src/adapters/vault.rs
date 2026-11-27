//! The vault owner (item 17): the encrypted settings file `moonlight/conf.tar.enc` on the boot pendrive, the format
//! of `openssl enc -aes-256-cbc -pbkdf2 -iter 600000`. Luna owns it: it saves, opens and deletes the file, and no
//! other owner touches it. Plaintext never reaches the pendrive, and the password only lives in memory.
//! Submodules: `format.rs` (the cipher and the key, pure), `archive.rs` (the tar of the four allowed paths, and the
//! checked restore), `locate.rs` (the boot pendrive, found by ID, pure reads of the roots), `owner.rs` (the thread,
//! the `Vault` trait and the `moon-usb` mount), `pad_keys.rs` (the two Moonlight keys the overlay needs, set again
//! after a restore). The tests: `vault/tests.rs` (format, archive, the loop with a fake)
//! and `tests/vault_openssl.rs` (interop with the real `openssl`).

pub mod archive;
pub mod format;
pub mod locate;
pub mod owner;
mod pad_keys;

#[cfg(test)]
#[path = "vault/tests.rs"]
mod tests;

pub use owner::{serve, spawn, Real, Settings, Vault};
