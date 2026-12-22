//! Protect a recovery payload with the current user's Windows DPAPI key.
//! The generation is supplied as additional entropy, not as a secret.

pub fn protect(payload: &[u8], generation: i64) -> Result<Vec<u8>, String> {
    transform(payload, generation, true)
}

pub fn unprotect(payload: &[u8], generation: i64) -> Result<Vec<u8>, String> {
    transform(payload, generation, false)
}

#[cfg(not(windows))]
fn transform(_: &[u8], _: i64, _: bool) -> Result<Vec<u8>, String> {
    Err("Encrypted recovery requires the original Windows account.".into())
}

#[cfg(windows)]
fn transform(payload: &[u8], generation: i64, encrypt: bool) -> Result<Vec<u8>, String> {
    use windows::{
        Win32::{
            Foundation::{HLOCAL, LocalFree},
            Security::Cryptography::{
                CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
            },
        },
        core::PCWSTR,
    };
    fn blob(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB, String> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: bytes
                .len()
                .try_into()
                .map_err(|_| "Recovery data exceeds the Windows limit.")?,
            pbData: bytes.as_ptr().cast_mut(),
        })
    }
    let input = blob(payload)?;
    let context = generation.to_le_bytes();
    let entropy = blob(&context)?;
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: DPAPI treats both input blobs as read-only and synchronous.
    // Slices outlive the call, output points to writable storage. No UI,
    // machine-wide credentials, optional description or custom keys.
    unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                None,
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    }
    .map_err(
        |_| "Windows could not protect or unlock the session. Use the original Windows account.",
    )?;
    if output.pbData.is_null() {
        return Err("Windows returned no recovery data.".into());
    }
    // SAFETY: success transfers a LocalAlloc buffer containing cbData bytes.
    // Copy it before freeing once. Nothing borrows that memory afterwards.
    unsafe {
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(bytes)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn recovery_blob_is_bound_to_its_generation() {
        let secret = b"disposable test contents";
        let data = protect(secret, 10).unwrap();
        assert_ne!(data, secret);
        assert_eq!(unprotect(&data, 10).unwrap(), secret);
        assert!(unprotect(&data, 11).is_err());
    }
}
