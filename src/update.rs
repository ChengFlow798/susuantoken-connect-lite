//! In-app update: signed manifest on the official site, verified download,
//! and in-place replacement of this portable exe.
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const MANIFEST_URL: &str = "https://susuantoken.com/downloads/connect-lite/latest.json";
pub const DOWNLOAD_PAGE: &str = "https://susuantoken.com/downloads/connect-lite/";
/// Ed25519 public key that signs release manifests. The private key never
/// enters the repository.
const PUBLIC_KEY_B64: &str = include_str!("../resources/update_public_key.txt");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    pub url: String,
    pub sha256: String,
    pub signature: String,
}

pub fn signed_message(version: &str, sha256: &str) -> String {
    format!("susuan-connect|{version}|{}", sha256.to_ascii_lowercase())
}

fn parse_version(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches('v')
        .split(['.', '-'])
        .map(|p| p.parse::<u64>().unwrap_or(0))
        .collect()
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    let (a, b) = (parse_version(candidate), parse_version(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

pub fn verify_manifest(m: &Manifest, public_key_b64: &str) -> Result<(), String> {
    let engine = base64::engine::general_purpose::STANDARD;
    let key_bytes: [u8; 32] = engine
        .decode(public_key_b64.trim())
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or("内置更新公钥无效")?;
    let key = VerifyingKey::from_bytes(&key_bytes).map_err(|_| "内置更新公钥无效")?;
    let sig_bytes = engine.decode(m.signature.trim()).map_err(|_| "更新签名格式无效")?;
    let sig = Signature::try_from(sig_bytes.as_slice()).map_err(|_| "更新签名格式无效")?;
    key.verify(signed_message(&m.version, &m.sha256).as_bytes(), &sig)
        .map_err(|_| "更新签名校验失败，已拒绝".to_string())?;
    if !m.url.starts_with("https://susuantoken.com/") {
        return Err("更新地址不是官网，已拒绝".into());
    }
    Ok(())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn download(url: &str, dest: &Path) -> Result<(), String> {
    use windows_sys::Win32::System::Com::Urlmon::URLDownloadToFileW;
    let _ = std::fs::remove_file(dest);
    let url_w = wide(url);
    let dest_w = wide(&dest.to_string_lossy());
    // BINDF_GETNEWESTVERSION (0x10) is not exposed by this API; cache-busting
    // is done with a query string instead.
    let hr = unsafe {
        URLDownloadToFileW(std::ptr::null_mut(), url_w.as_ptr(), dest_w.as_ptr(), 0, std::ptr::null_mut())
    };
    if hr != 0 || !dest.is_file() {
        return Err(format!("下载失败（0x{hr:08X}），请检查网络后重试"));
    }
    Ok(())
}

fn bust(url: &str) -> String {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{url}{}t={t}", if url.contains('?') { '&' } else { '?' })
}

/// Returns the manifest when a newer, correctly signed version is published.
pub fn check(current: &str) -> Result<Option<Manifest>, String> {
    let tmp = std::env::temp_dir().join(format!("susuan-manifest-{}.json", std::process::id()));
    download(&bust(MANIFEST_URL), &tmp)?;
    let bytes = std::fs::read(&tmp).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&tmp);
    let m: Manifest = serde_json::from_slice(&bytes).map_err(|_| "更新清单格式无效")?;
    verify_manifest(&m, PUBLIC_KEY_B64)?;
    Ok(is_newer(&m.version, current).then_some(m))
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(hex::encode(Sha256::digest(&bytes)))
}

/// Download, verify and swap the running exe. Returns the new exe path to start.
pub fn install(m: &Manifest) -> Result<PathBuf, String> {
    verify_manifest(m, PUBLIC_KEY_B64)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("无法确定程序位置")?;
    let tmp = dir.join(".susuan-update.download");
    download(&bust(&m.url), &tmp).map_err(|e| {
        format!("{e}。也可以到官网重新下载最新版：{DOWNLOAD_PAGE}")
    })?;
    let actual = sha256_file(&tmp)?;
    if !actual.eq_ignore_ascii_case(m.sha256.trim()) {
        let _ = std::fs::remove_file(&tmp);
        return Err("下载的文件校验不一致，已删除，请重试".into());
    }
    let old = exe.with_extension("old.exe");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("无法替换程序（{e}）。请到官网重新下载：{DOWNLOAD_PAGE}")
    })?;
    if let Err(e) = std::fs::rename(&tmp, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("替换程序失败（{e}），已还原"));
    }
    Ok(exe)
}

/// Remove the previous exe left by a successful update.
pub fn cleanup_old() {
    if let Ok(exe) = std::env::current_exe() {
        let old = exe.with_extension("old.exe");
        for _ in 0..10 {
            if !old.exists() || std::fs::remove_file(&old).is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn versions_compare_numerically() {
        assert!(is_newer("1.0.10", "1.0.9"));
        assert!(is_newer("1.1.0", "1.0.99"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("0.9.9", "1.0.0"));
    }

    #[test]
    fn signature_must_match_version_and_hash() {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let pk = base64::engine::general_purpose::STANDARD.encode(sk.verifying_key().to_bytes());
        let sha = "ab".repeat(32);
        let sig = sk.sign(signed_message("1.2.0", &sha).as_bytes());
        let mut m = Manifest {
            version: "1.2.0".into(),
            notes: String::new(),
            url: "https://susuantoken.com/downloads/connect-lite/releases/1.2.0/a.exe".into(),
            sha256: sha.clone(),
            signature: base64::engine::general_purpose::STANDARD.encode(sig.to_bytes()),
        };
        assert!(verify_manifest(&m, &pk).is_ok());
        m.version = "1.3.0".into();
        assert!(verify_manifest(&m, &pk).is_err());
        m.version = "1.2.0".into();
        m.url = "https://evil.example/a.exe".into();
        assert!(verify_manifest(&m, &pk).is_err());
    }
}
