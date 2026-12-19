//! Per-user Freshbos credentials in `auth.json` under `%APPDATA%\Meantime` on Windows
//! (or `~/.local/share/meantime-windows-dev` on non-Windows dev builds).
//!
//! On Windows, the Freshbos personal access token is encrypted at rest using Windows DPAPI
//! (`CryptProtectData` / `CryptUnprotectData`, scoped to the current Windows user with
//! `CRYPTPROTECT_UI_FORBIDDEN`) and stored base64-encoded as `tokenDpapi`.

use crate::json::Json;
use crate::storage::write_atomic;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthData {
    pub server: Option<String>,
    pub token: Option<String>,
    pub business_name: Option<String>,
    pub catalog_ready: bool,
}

#[derive(Clone, Debug)]
pub struct Secrets {
    path: PathBuf,
    data: AuthData,
}

impl Secrets {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("auth.json");
        let data = read_auth_file(&path).unwrap_or_default();
        Self { path, data }
    }

    /// In-memory secrets for stub mode or unit tests (never writes to disk).
    pub fn in_memory(data: AuthData) -> Self {
        Self {
            path: PathBuf::new(),
            data,
        }
    }

    pub fn is_persistent(&self) -> bool {
        !self.path.as_os_str().is_empty()
    }

    pub fn data(&self) -> &AuthData {
        &self.data
    }

    pub fn server(&self) -> Option<&str> {
        self.data.server.as_deref()
    }

    pub fn token(&self) -> Option<&str> {
        self.data.token.as_deref()
    }

    pub fn business_name(&self) -> &str {
        self.data.business_name.as_deref().unwrap_or("")
    }

    pub fn catalog_ready(&self) -> bool {
        self.data.catalog_ready
    }

    pub fn is_logged_in(&self) -> bool {
        self.data.token.is_some()
    }

    pub fn set_connection(
        &mut self,
        server: String,
        token: String,
        business_name: String,
    ) -> Result<(), String> {
        let mut next = self.data.clone();
        next.server = Some(server);
        next.token = Some(token);
        next.business_name = Some(business_name);
        next.catalog_ready = false;
        self.save_next(next)
    }

    pub fn set_catalog_ready(&mut self, ready: bool) -> Result<(), String> {
        let mut next = self.data.clone();
        next.catalog_ready = ready;
        self.save_next(next)
    }

    pub fn clear_token_keeping_server(&mut self) -> Result<(), String> {
        let mut next = self.data.clone();
        next.token = None;
        self.save_next(next)
    }

    /// Forgets the token, business name, and catalog readiness; keeps the server address.
    pub fn sign_out(&mut self) -> Result<(), String> {
        let mut next = self.data.clone();
        next.token = None;
        next.business_name = None;
        next.catalog_ready = false;
        self.save_next(next)
    }

    fn save_next(&mut self, next: AuthData) -> Result<(), String> {
        if self.is_persistent() {
            write_auth_file(&self.path, &next)?;
        }
        self.data = next;
        Ok(())
    }
}

fn read_auth_file(path: &Path) -> Option<AuthData> {
    let bytes = fs::read(path).ok()?;
    let json = Json::parse_bytes(&bytes).ok()?;
    let server = json
        .get("server")
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let business_name = json.get("businessName").as_str().map(str::to_owned);
    let catalog_ready = json.get("catalogReady").as_str() == Some("true")
        || json.get("catalogReady").as_bool() == Some(true);
    let token = decode_token(&json);
    Some(AuthData {
        server,
        token,
        business_name,
        catalog_ready,
    })
}

fn write_auth_file(path: &Path, data: &AuthData) -> Result<(), String> {
    let mut members: BTreeMap<String, Json> = BTreeMap::new();
    if let Some(server) = &data.server {
        members.insert("server".to_owned(), server.clone().into());
    }
    if let Some(name) = &data.business_name {
        members.insert("businessName".to_owned(), name.clone().into());
    }
    if data.catalog_ready {
        members.insert("catalogReady".to_owned(), "true".into());
    }
    if let Some(token) = &data.token {
        encode_token(&mut members, token)?;
    }
    let json = Json::Object(members.into_iter().collect());
    write_atomic(path, json.to_pretty().as_bytes()).map_err(|_| {
        "Couldn't save the Freshbos connection. Check disk space and permissions, then retry."
            .to_owned()
    })
}

#[cfg(windows)]
fn encode_token(members: &mut BTreeMap<String, Json>, token: &str) -> Result<(), String> {
    let encrypted = dpapi::protect(token.as_bytes())
        .map_err(|e| format!("Couldn't protect the Freshbos token with Windows DPAPI: {e}"))?;
    members.insert("tokenDpapi".to_owned(), base64_encode(&encrypted).into());
    Ok(())
}

#[cfg(windows)]
fn decode_token(json: &Json) -> Option<String> {
    if let Some(b64) = json.get("tokenDpapi").as_str() {
        let blob = base64_decode(b64)?;
        let plain = dpapi::unprotect(&blob).ok()?;
        let s = String::from_utf8(plain).ok()?;
        return (!s.is_empty()).then_some(s);
    }
    None
}

#[cfg(not(windows))]
fn encode_token(members: &mut BTreeMap<String, Json>, token: &str) -> Result<(), String> {
    members.insert("token".to_owned(), token.to_owned().into());
    Ok(())
}

#[cfg(not(windows))]
fn decode_token(json: &Json) -> Option<String> {
    json.get("token")
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

#[cfg(any(windows, test))]
pub(crate) fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(any(windows, test))]
pub(crate) fn base64_decode(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.as_chunks::<4>().0 {
        let v0 = u32::from(val(chunk[0])?);
        let v1 = u32::from(val(chunk[1])?);
        let pad2 = chunk[2] == b'=';
        let pad3 = chunk[3] == b'=';
        if pad2 && !pad3 {
            return None;
        }
        let v2 = if pad2 { 0 } else { u32::from(val(chunk[2])?) };
        let v3 = if pad3 { 0 } else { u32::from(val(chunk[3])?) };
        let n = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push(((n >> 16) & 0xff) as u8);
        if !pad2 {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if !pad3 {
            out.push((n & 0xff) as u8);
        }
    }
    Some(out)
}

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x01;

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            data_in: *const DataBlob,
            description: *const u16,
            optional_entropy: *const DataBlob,
            reserved: *mut c_void,
            prompt_struct: *const c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            data_in: *const DataBlob,
            description: *mut *mut u16,
            optional_entropy: *const DataBlob,
            reserved: *mut c_void,
            prompt_struct: *const c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(mem: *mut c_void) -> *mut c_void;
    }

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>, std::io::Error> {
        let input = DataBlob {
            cb_data: plain.len() as u32,
            pb_data: plain.as_ptr().cast_mut(),
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() };
        unsafe {
            LocalFree(output.pb_data.cast());
        }
        Ok(bytes)
    }

    pub fn unprotect(cipher: &[u8]) -> Result<Vec<u8>, std::io::Error> {
        let input = DataBlob {
            cb_data: cipher.len() as u32,
            pb_data: cipher.as_ptr().cast_mut(),
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() };
        unsafe {
            LocalFree(output.pb_data.cast());
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::tests::TempDir;

    #[test]
    fn base64_round_trips() {
        for sample in [
            b"".as_slice(),
            b"f",
            b"fb",
            b"fbos_1234567890abcdef",
            &[0, 1, 2, 254, 255],
        ] {
            let enc = base64_encode(sample);
            if sample.is_empty() {
                assert!(enc.is_empty());
            } else {
                assert_eq!(base64_decode(&enc).as_deref(), Some(sample));
            }
        }
    }

    #[test]
    fn secrets_round_trip_and_sign_out_keeps_server() {
        let dir = TempDir::new("secrets");
        let mut s = Secrets::load(&dir.0);
        assert!(!s.is_logged_in());
        s.set_connection(
            "https://books.example.com".into(),
            "fbos_secret_token".into(),
            "Acme".into(),
        )
        .unwrap();
        s.set_catalog_ready(true).unwrap();

        let reloaded = Secrets::load(&dir.0);
        assert_eq!(reloaded.server(), Some("https://books.example.com"));
        assert_eq!(reloaded.token(), Some("fbos_secret_token"));
        assert_eq!(reloaded.business_name(), "Acme");
        assert!(reloaded.catalog_ready());

        #[cfg(windows)]
        {
            let raw = fs::read_to_string(dir.0.join("auth.json")).unwrap();
            assert!(
                !raw.contains("fbos_secret_token"),
                "token must be DPAPI-encrypted on disk"
            );
            assert!(raw.contains("tokenDpapi"));
        }

        let mut s2 = reloaded;
        s2.sign_out().unwrap();
        assert!(!s2.is_logged_in());
        assert_eq!(s2.server(), Some("https://books.example.com"));
        assert!(!s2.catalog_ready());
    }
}
