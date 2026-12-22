//! Pembaruan: baca rilis terbaru di GitHub, unduh installernya, dan cocokkan sidik SHA-256.
//! Alamat repo diambil dari `repository` di Cargo.toml.
use crate::google::{http, sha256};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct News {
    pub version: String,
    url: String,
    sha: String,
}

pub enum Msg {
    News(News),
    /// Installer siap dijalankan, beserta sidik SHA-256 yang harus cocok.
    Ready(PathBuf, String),
    Failed(String),
}

const SETUP: &str = "Madify-Setup.exe";

/// (alamat API rilis, awalan alamat unduhan yang dipercaya)
pub fn source() -> Option<(String, String)> {
    #[cfg(test)]
    if let Some(t) = option_env!("MADIFY_UJI_UPDATE") {
        return Some((format!("{t}latest"), t.into())); // hanya untuk build uji
    }
    let repo = env!("CARGO_PKG_REPOSITORY").trim_end_matches('/');
    let path = repo.strip_prefix("https://github.com/")?;
    Some((format!("https://api.github.com/repos/{path}/releases/latest"), format!("{repo}/releases/download/")))
}

fn numbers(v: &str) -> Option<[u32; 3]> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let mut n = [0; 3];
    for (i, p) in v.split('.').enumerate() {
        *n.get_mut(i)? = p.parse().ok()?;
    }
    Some(n)
}

/// Benar bila `new` lebih baru dari `now`. Versi yang tidak terbaca dianggap tidak baru.
fn newer(new: &str, now: &str) -> bool {
    matches!((numbers(new), numbers(now)), (Some(a), Some(b)) if a > b)
}

/// Sidik SHA-256 dari GitHub: harus "sha256:" lalu tepat 64 digit heksadesimal.
fn digest(s: &str) -> Option<String> {
    let h = s.strip_prefix("sha256:")?;
    (h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| h.to_ascii_lowercase())
}

/// Rilis terbaru, bila lebih baru dari versi ini dan installernya punya sidik.
pub fn check(api: &str, trusted: &str) -> Option<News> {
    let ua = format!("Accept: application/vnd.github+json\r\nUser-Agent: Madify/{}", env!("CARGO_PKG_VERSION"));
    let raw = http("GET", api, &ua, &[]).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&raw).ok()?;
    let tag = v.get("tag_name")?.as_str()?;
    if !newer(tag, env!("CARGO_PKG_VERSION")) {
        return None;
    }
    let a = v.get("assets")?.as_array()?.iter().find(|a| a.get("name").and_then(|n| n.as_str()) == Some(SETUP))?;
    let url = a.get("browser_download_url")?.as_str()?;
    let sha = digest(a.get("digest")?.as_str()?)?;
    let ok = url.to_ascii_lowercase().starts_with(&trusted.to_ascii_lowercase());
    ok.then(|| News { version: tag.trim_start_matches(['v', 'V']).into(), url: url.into(), sha })
}

/// Unduh installer ke `dir`. Berkas yang sidiknya tidak cocok tidak pernah ditulis.
pub fn fetch(n: &News, dir: &Path) -> Result<(PathBuf, String), String> {
    let raw = http("GET", &n.url, "", &[])?;
    let got: String = sha256(&raw).iter().map(|b| format!("{b:02x}")).collect();
    if got != n.sha {
        return Err("SHA-256".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let file = dir.join(SETUP);
    std::fs::write(&file, raw).map_err(|e| {
        let _ = std::fs::remove_file(&file);
        e.to_string()
    })?;
    Ok((file, n.sha.clone()))
}

/// Cocokkan ulang berkas installer dengan sidiknya tepat sebelum dijalankan.
pub fn verified(file: &Path, sha: &str) -> bool {
    let Ok(raw) = std::fs::read(file) else { return false };
    let got: String = sha256(&raw).iter().map(|b| format!("{b:02x}")).collect();
    got == sha.to_ascii_lowercase()
}

#[cfg(test)]
#[path = "update_test.rs"]
mod tests;
