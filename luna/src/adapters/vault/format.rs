//! The file format of the vault, byte for byte the one of `openssl enc -aes-256-cbc -pbkdf2 -iter 600000`:
//! `Salted__` + an 8-byte salt + AES-256-CBC with PKCS#7 padding. PBKDF2-HMAC-SHA256 (600000 rounds) gives 48 bytes:
//! the first 32 are the key, the next 16 the IV. The password is read with `Secret::expose` and never copied to a
//! non-zeroed buffer: the key and the IV are `Zeroizing`. Pure: no file and no process here.

use crate::core::{Secret, VaultError};
use aes::Aes256;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use cbc::{Decryptor, Encryptor};
use pbkdf2::pbkdf2_hmac;
use sha2::Sha256;
use zeroize::Zeroizing;

/// The 8 bytes openssl writes before the salt.
pub const MAGIC: &[u8; 8] = b"Salted__";
pub const SALT_LEN: usize = 8;
/// `-iter 600000` of the openssl command.
pub const ITERATIONS: u32 = 600_000;
const KEY_LEN: usize = 32;
const IV_LEN: usize = 16;
const BLOCK: usize = 16;

/// Encrypts `plain` with a fresh random salt. The salt comes from the operating system (`getrandom`).
pub fn encrypt(plain: &[u8], password: &Secret) -> Result<Vec<u8>, VaultError> {
    let mut salt = [0u8; SALT_LEN];
    getrandom::fill(&mut salt).map_err(|_| VaultError::Io)?;
    Ok(encrypt_with_salt(plain, password, &salt))
}

/// Encrypts with a given salt (tests use it to make the output repeatable).
pub fn encrypt_with_salt(plain: &[u8], password: &Secret, salt: &[u8; SALT_LEN]) -> Vec<u8> {
    let (key, iv) = derive(password, salt);
    // The key and the IV have the fixed lengths of AES-256-CBC, so the constructor cannot fail.
    let body = Encryptor::<Aes256>::new_from_slices(&*key, &*iv)
        .expect("32-byte key and 16-byte IV")
        .encrypt_padded_vec_mut::<Pkcs7>(plain);
    let mut out = Vec::with_capacity(MAGIC.len() + SALT_LEN + body.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(salt);
    out.extend_from_slice(&body);
    out
}

/// Decrypts a file written by `encrypt` or by openssl. A file without the header, or whose body is not a whole number
/// of blocks, is refused with the same answer as a wrong password, so the caller learns nothing more from the error.
pub fn decrypt(data: &[u8], password: &Secret) -> Result<Zeroizing<Vec<u8>>, VaultError> {
    let header = MAGIC.len() + SALT_LEN;
    if data.len() < header + BLOCK || &data[..MAGIC.len()] != MAGIC || (data.len() - header) % BLOCK != 0 {
        return Err(VaultError::WrongPassword);
    }
    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&data[MAGIC.len()..header]);
    let (key, iv) = derive(password, &salt);
    let decryptor = Decryptor::<Aes256>::new_from_slices(&*key, &*iv).expect("32-byte key and 16-byte IV");
    let plain = decryptor.decrypt_padded_vec_mut::<Pkcs7>(&data[header..]).map_err(|_| VaultError::WrongPassword)?;
    Ok(Zeroizing::new(plain))
}

/// PBKDF2-HMAC-SHA256 of the password: 32 bytes of key, then 16 of IV. Both are wiped when dropped.
fn derive(password: &Secret, salt: &[u8; SALT_LEN]) -> (Zeroizing<[u8; KEY_LEN]>, Zeroizing<[u8; IV_LEN]>) {
    let mut out = Zeroizing::new([0u8; KEY_LEN + IV_LEN]);
    pbkdf2_hmac::<Sha256>(password.expose().as_bytes(), salt, ITERATIONS, &mut *out);
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    let mut iv = Zeroizing::new([0u8; IV_LEN]);
    key.copy_from_slice(&out[..KEY_LEN]);
    iv.copy_from_slice(&out[KEY_LEN..]);
    (key, iv)
}
