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

    #[cfg(target_os = "macos")]
    {
        macos_keychain_protect(plaintext)
    }

    #[cfg(target_os = "android")]
    {
        crate::android_bridge::android_keystore_protect(plaintext)
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    {
        let _ = plaintext;
        Err("Native OS secret store requires Windows DPAPI, macOS Keychain, or Android Keystore; use Master Password mode.".to_string())
    }
}

/// Decrypts Windows DPAPI ciphertext (`CryptUnprotectData`) or reads from macOS Keychain.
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

    #[cfg(target_os = "macos")]
    {
        macos_keychain_unprotect(ciphertext)
    }

    #[cfg(target_os = "android")]
    {
        crate::android_bridge::android_keystore_unprotect(ciphertext)
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    {
        let _ = ciphertext;
        Err("Native OS secret store requires Windows DPAPI, macOS Keychain, or Android Keystore; use Master Password mode.".to_string())
    }
}

#[cfg(target_os = "macos")]
fn macos_keychain_protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    use std::process::Command;
    let hex_payload: String = plaintext.iter().map(|b| format!("{b:02x}")).collect();
    let status = Command::new("/usr/bin/security")
        .args([
            "add-generic-password",
            "-U",
            "-s",
            "com.torrserverui.secrets",
            "-a",
            "default",
            "-w",
            &hex_payload,
        ])
        .status()
        .map_err(|e| format!("macOS Keychain security CLI failed: {e}"))?;
    if !status.success() {
        return Err("macOS Keychain write rejected".to_string());
    }
    Ok(b"macos-keychain:v1:com.torrserverui.secrets".to_vec())
}

#[cfg(target_os = "macos")]
fn macos_keychain_unprotect(marker: &[u8]) -> Result<Vec<u8>, String> {
    use std::process::Command;
    if !marker.starts_with(b"macos-keychain:") {
        return Err("Unrecognized macOS Keychain secret envelope".to_string());
    }
    let output = Command::new("/usr/bin/security")
        .args([
            "find-generic-password",
            "-s",
            "com.torrserverui.secrets",
            "-a",
            "default",
            "-w",
        ])
        .output()
        .map_err(|e| format!("macOS Keychain read failed: {e}"))?;
    if !output.status.success() {
        return Err("macOS Keychain item not found".to_string());
    }
    let hex = String::from_utf8_lossy(&output.stdout).trim().to_string();
    decode_hex_bytes(&hex)
}

#[cfg(target_os = "macos")]
fn decode_hex_bytes(hex: &str) -> Result<Vec<u8>, String> {
    if hex.len() % 2 != 0 {
        return Err("Invalid hex length from macOS Keychain".to_string());
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    let bytes = hex.as_bytes();
    for pair in bytes.chunks(2) {
        let s = std::str::from_utf8(pair).map_err(|_| "Invalid UTF-8 in Keychain payload")?;
        let val = u8::from_str_radix(s, 16).map_err(|_| "Invalid hex byte in Keychain payload")?;
        out.push(val);
    }
    Ok(out)
}
