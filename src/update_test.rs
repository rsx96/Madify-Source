use super::*;
use std::io::{Read, Write};

#[test]
fn banding_versi() {
    assert!(newer("v1.0.1", "1.0.0") && newer("1.10", "1.9.9") && newer("2", "1.99.99"));
    assert!(!newer("1.0.0", "1.0.0") && !newer("0.9", "1.0.0") && !newer("beta", "1.0.0") && !newer("1.0.0.1", "1.0.0"));
}

#[test]
fn sidik_harus_lengkap() {
    assert_eq!(digest(&format!("sha256:{}", "AB".repeat(32))).as_deref(), Some("ab".repeat(32).as_str()));
    assert_eq!(digest("sha256:abc"), None);
    assert_eq!(digest(&format!("sha256:{}", "zz".repeat(32))), None);
    assert_eq!(digest(&"0".repeat(64)), None);
}

#[test]
fn sumber_rilis() {
    let (api, trusted) = source().unwrap();
    assert_eq!(api, "https://api.github.com/repos/madriztra/Madify/releases/latest");
    assert_eq!(trusted, "https://github.com/madriztra/Madify/releases/download/");
}

/// Server tiruan menggantikan GitHub: sidik cocok diterima, sidik salah dan alamat asing ditolak,
/// dan pengalihan 302 diikuti seperti WinHTTP biasa.
#[test]
fn unduh_dan_cocokkan_sidik() {
    let srv = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/", srv.local_addr().unwrap());
    let body = b"ISI INSTALLER";
    let good: String = sha256(body).iter().map(|b| format!("{b:02X}")).collect();
    let json = |sha: &str, url: &str| {
        format!(r#"{{"tag_name":"v9.1.0","assets":[{{"name":"Madify-Setup.exe","browser_download_url":"{url}","digest":"sha256:{sha}"}}]}}"#)
    };
    let setup = format!("{base}setup");
    let pages =
        [json(&good, &setup), json(&"0".repeat(64), &setup), json(&good, "http://lain.test/setup"), json(&good, &format!("{base}setup2")), json("abc", &setup)];
    let redirect = format!("Location: {setup}\r\n");
    std::thread::spawn(move || {
        for c in srv.incoming() {
            let mut c = c.unwrap();
            let mut b = [0u8; 2048];
            let n = c.read(&mut b).unwrap();
            let req = String::from_utf8_lossy(&b[..n]).into_owned();
            match req.split(' ').nth(1).unwrap() {
                "/setup" => {
                    write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), String::from_utf8_lossy(body)).unwrap()
                }
                "/setup2" => write!(c, "HTTP/1.1 302 Found\r\n{redirect}Content-Length: 0\r\nConnection: close\r\n\r\n").unwrap(),
                p => {
                    let body = &pages[p[1..].parse::<usize>().unwrap()];
                    write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                }
            }
        }
    });
    let dir = std::env::temp_dir().join(format!("madify-uji-update-{}", std::process::id()));
    let n = check(&format!("{base}0"), &base).unwrap();
    assert_eq!(n.version, "9.1.0");
    let (f, sha) = fetch(&n, &dir).unwrap();
    assert_eq!(std::fs::read(&f).unwrap(), body);
    assert!(verified(&f, &sha));
    assert!(!verified(&f, &"0".repeat(64)));
    std::fs::remove_file(&f).unwrap();
    assert!(fetch(&check(&format!("{base}1"), &base).unwrap(), &dir).is_err());
    assert!(!f.exists());
    assert!(check(&format!("{base}2"), &base).is_none());
    // Sidik yang formatnya salah ditolak sebelum diunduh.
    assert!(check(&format!("{base}4"), &base).is_none());
    // 302 dari server diikuti, berkasnya tetap utuh dan cocok.
    let n = check(&format!("{base}3"), &base).unwrap();
    let (f, sha) = fetch(&n, &dir).unwrap();
    assert_eq!(std::fs::read(&f).unwrap(), body);
    assert!(verified(&f, &sha));
    std::fs::remove_file(&f).unwrap();
    let _ = std::fs::remove_dir(&dir);
}
