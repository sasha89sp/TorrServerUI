/// Encrypts raw secret bytes using Windows DPAPI (`CryptProtectData`) bound to the current OS user.
pub fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "windows")]
    {
        use std::ptr;
        use windows_sys::Win32::Foundation::{LocalFree, HLOCAL};
        use windows_sys::Win32::Security::Cryptography::{
            CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        };

        let mut buf = plaintext.to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: buf.len() as u32,
            pbData: if buf.is_empty() {
                ptr::null_mut()
            } else {
                buf.as_mut_ptr()
            },
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };

        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        // Zero temporary input copy before returning.
        for b in &mut buf {
            *b = 0;
        }
        if ok == 0 || out_blob.pbData.is_null() {
            return Err("Windows DPAPI CryptProtectData failed".to_string());
        }

        let protected = unsafe {
            std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec()
        };
        unsafe {
            LocalFree(out_blob.pbData as HLOCAL);
        }
        Ok(protected)
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = plaintext;
        Err("Windows DPAPI is only available on Windows; use Master Password mode.".to_string())
    }
}

/// Decrypts Windows DPAPI ciphertext (`CryptUnprotectData`) for the current OS user.
pub fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(target_os = "windows")]
    {
        use std::ptr;
        use windows_sys::Win32::Foundation::{LocalFree, HLOCAL};
        use windows_sys::Win32::Security::Cryptography::{
            CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        };

        let mut buf = ciphertext.to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: buf.len() as u32,
            pbData: if buf.is_empty() {
                ptr::null_mut()
            } else {
                buf.as_mut_ptr()
            },
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };

        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pbData.is_null() {
            return Err("Windows DPAPI CryptUnprotectData failed".to_string());
        }

        let decrypted = unsafe {
            let slice = std::slice::from_raw_parts_mut(out_blob.pbData, out_blob.cbData as usize);
            let out = slice.to_vec();
            for b in slice.iter_mut() {
                *b = 0;
            }
            LocalFree(out_blob.pbData as HLOCAL);
            out
        };
        Ok(decrypted)
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = ciphertext;
        Err("Windows DPAPI is only available on Windows; use Master Password mode.".to_string())
    }
}
