//! Data tersimpan (pengaturan, bookmark, riwayat, sesi), pengurai alamat, dan daftar blokir.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const HISTORY_MAX: usize = 5000;

pub const ENGINES: [(&str, &str); 5] = [
    ("Google", "https://www.google.com/search?q="),
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Bing", "https://www.bing.com/search?q="),
    ("Brave", "https://search.brave.com/search?q="),
    ("Ecosia", "https://www.ecosia.org/search?q="),
];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub engine: usize,
    pub adblock: bool,
    /// Detik sebelum tab yang tidak aktif ditidurkan.
    pub sleep_secs: u64,
    /// Menit sebelum tab tidur dilepas total dari memori. 0 = tidak pernah.
    pub discard_min: u64,
    pub restore: bool,
    pub bookmark_bar: bool,
    /// "tema:N" atau "file:nama-berkas" di folder data.
    pub wallpaper: String,
    pub accent: usize,
    /// 0 = ikut Windows, 1 = gelap, 2 = terang.
    pub mode: u8,
    /// Wallpaper Kawah mengikuti memori dan jam.
    pub live_wall: bool,
    /// MB; di atas ini tab lain langsung ditidurkan. 0 = tanpa batas.
    pub mem_limit: u64,
    /// Menit sampai Tab Bara hangus.
    pub burn_min: u64,
    /// Urutan di `lang::LANGS`; 0 = Inggris.
    pub lang: usize,
    /// Urutan di `ui::DNS`, dan alamat DoH ketikan sendiri.
    pub dns: usize,
    pub dns_own: String,
    /// Tanya GitHub apakah ada versi baru.
    pub updates: bool,
    /// Sambutan pertama kali sudah dilewati.
    pub welcomed: bool,
    /// Tab berjajar ke bawah di sisi kiri.
    pub side_tabs: bool,
    /// Host yang shields-nya dimatikan pengguna.
    pub shields_off: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            engine: 0,
            adblock: true,
            sleep_secs: 30,
            discard_min: 0,
            restore: true,
            bookmark_bar: true,
            wallpaper: "tema:0".into(),
            accent: 0,
            mode: 0,
            live_wall: true,
            mem_limit: 800,
            burn_min: 10,
            lang: 0,
            dns: 0,
            dns_own: String::new(),
            updates: true,
            welcomed: false,
            side_tabs: false,
            shields_off: Vec::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
}

impl Default for Bookmark {
    fn default() -> Self {
        Self { url: String::new(), title: String::new() }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub time: u64,
}

impl Default for Visit {
    fn default() -> Self {
        Self { url: String::new(), title: String::new(), time: 0 }
    }
}

/// Satu tab yang disimpan untuk sesi: alamat, judul, dan apakah disematkan atau ikut grup warna.
#[derive(Clone, Serialize, Deserialize)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub group: u8,
}

/// Grup tab: warna (1..=6), nama, dan apakah sedang dilipat.
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Group {
    pub color: u8,
    pub name: String,
    pub collapsed: bool,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Session {
    pub tabs: Vec<SavedTab>,
    pub active: usize,
    #[serde(default)]
    pub groups: Vec<Group>,
}

/// Letak jendela terakhir: kiri, atas, kanan, bawah, dan apakah diperbesar.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place(pub i32, pub i32, pub i32, pub i32, pub bool);

/// Nama keluarga paket bila Madify dipasang dari Microsoft Store (MSIX), selain itu None.
pub fn package() -> Option<String> {
    let (mut b, mut n) = ([0u16; 128], 128u32);
    let r = unsafe { windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName(&mut n, Some(windows::core::PWSTR(b.as_mut_ptr()))) };
    (r.0 == 0 && n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1]))
}

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("MADIFY_DATA") {
        return d.into();
    }
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()));
    // Paket Store: LocalState tidak dialihkan Windows, jadi Madify dan WebView2 melihat berkas yang sama.
    if let Some(p) = package() {
        return local.join("Packages").join(p).join("LocalState");
    }
    // Mode portabel: folder "data" di samping madify.exe.
    if let Some(d) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("data"))) {
        if d.is_dir() {
            return d;
        }
    }
    local.join("Madify")
}

/// Hasil membaca satu berkas data: pengguna perlu tahu bedanya hilang, rusak, dan pulih.
pub enum Load<T> {
    Missing,
    Ok(T),
    Recovered(T),
    Corrupt,
    Unavailable,
}

/// Nama cadangan yang belum dipakai: `{name}.{ext}-{waktu}`, lalu `-1`, `-2`, ...
fn free_name(dir: &Path, name: &str, ext: &str) -> String {
    let base = format!("{name}.{ext}-{}", now());
    if !dir.join(&base).exists() {
        return base;
    }
    (1..).map(|n| format!("{base}-{n}")).find(|f| !dir.join(f).exists()).unwrap_or(base)
}

pub fn load_checked<T: DeserializeOwned>(dir: &Path, name: &str) -> Load<T> {
    let path = dir.join(name);
    let raw = match std::fs::read(&path) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Load::Missing,
        Err(_) => return Load::Unavailable,
    };
    if let Ok(v) = serde_json::from_slice(&raw) {
        return Load::Ok(v);
    }
    // Jangan sampai berkas rusak tertimpa diam-diam: pindahkan dengan nama unik.
    let _ = std::fs::rename(&path, dir.join(free_name(dir, name, "rusak")));
    match std::fs::read(dir.join(format!("{name}.bak"))).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(v) => Load::Recovered(v),
        None => Load::Corrupt,
    }
}

pub fn load<T: DeserializeOwned>(dir: &Path, name: &str) -> Option<T> {
    match load_checked(dir, name) {
        Load::Ok(v) | Load::Recovered(v) => Some(v),
        _ => None,
    }
}

/// Tulis ke berkas sementara yang unik, paksa ke disk, lalu ganti nama.
/// Berkas lama disimpan sebagai `{name}.bak` supaya `load_checked` bisa memulihkannya.
pub fn save<T: Serialize + ?Sized>(dir: &Path, name: &str, value: &T) -> bool {
    serde_json::to_vec(value).ok().is_some_and(|raw| write_atomic(dir, name, &raw))
}

fn write_atomic(dir: &Path, name: &str, raw: &[u8]) -> bool {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!("{name}.tmp-{}-{n}", std::process::id()));
    let done = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(raw)?;
        f.sync_all()?;
        drop(f);
        let main = dir.join(name);
        let bak = dir.join(format!("{name}.bak"));
        if main.exists() {
            let _ = std::fs::remove_file(&bak);
            std::fs::rename(&main, &bak)?;
        }
        if let Err(e) = std::fs::rename(&tmp, &main) {
            let _ = std::fs::rename(&bak, &main);
            return Err(e);
        }
        Ok(())
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done.is_ok()
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn encode_query(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Ubah ketikan pengguna menjadi URL, atau pencarian bila bukan alamat.
pub fn resolve(input: &str, engine: usize) -> String {
    let text = input.trim();
    let lower = text.to_ascii_lowercase();
    if ["http://", "https://", "file:///", "madify://", "view-source:", "chrome-extension://"].iter().any(|p| lower.starts_with(p)) || lower == "about:blank" {
        return text.to_string();
    }
    let b = text.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
        let path = text.replace('\\', "/").replace('%', "%25").replace(' ', "%20").replace('#', "%23");
        return format!("file:///{path}");
    }
    if !text.contains(char::is_whitespace) {
        let host_port = text.split(['/', '?', '#']).next().unwrap_or("");
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (host_port, None),
        };
        let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok());
        let local = host.eq_ignore_ascii_case("localhost");
        let ip = host.parse::<std::net::Ipv4Addr>().is_ok();
        let tld_ok = host.rsplit_once('.').is_some_and(|(name, tld)| {
            !name.is_empty() && tld.chars().count() >= 2 && tld.chars().all(|c| c.is_alphabetic() || c == '-') || tld.starts_with("xn--")
        });
        let chars_ok = !host.starts_with('.') && !host.contains("..") && host.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '.' || c == '_');
        if port_ok && (local || ip) {
            return format!("http://{text}");
        }
        if port_ok && chars_ok && tld_ok {
            return format!("https://{text}");
        }
    }
    let base = ENGINES.get(engine).unwrap_or(&ENGINES[0]).1;
    format!("{base}{}", encode_query(text))
}

/// Benar bila URL ini boleh dimuat sebagai halaman: skema yang aman saja.
pub fn safe_scheme(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    ["http://", "https://", "file:///", "madify://"].iter().any(|p| u.starts_with(p)) || u == "about:blank"
}

pub fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or("", |x| x.1);
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = auth.rsplit_once('@').map_or(auth, |x| x.1);
    host.split(':').next().unwrap_or("")
}

/// Kunci situs untuk mengingat zoom: host http/https tanpa "www." dan port.
pub fn site_key(url: &str) -> Option<String> {
    let lower = url.trim().to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return None;
    }
    let host = host_of(&lower);
    let host = host.strip_prefix("www.").unwrap_or(host);
    (!host.is_empty()).then(|| host.to_string())
}

/// Benar bila situs URL ini dibebaskan dari pemblokir iklan.
pub fn shields_allowed(off: &[String], url: &str) -> bool {
    site_key(url).is_some_and(|k| off.iter().any(|h| h == &k))
}

/// Domain iklan dan pelacak pihak ketiga. Memblokirnya menghemat memori dan kuota.
pub const BLOCKED: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "google-analytics.com",
    "adservice.google.com",
    "amazon-adsystem.com",
    "adnxs.com",
    "adsrvr.org",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "rubiconproject.com",
    "pubmatic.com",
    "openx.net",
    "casalemedia.com",
    "scorecardresearch.com",
    "quantserve.com",
    "moatads.com",
    "adform.net",
    "smartadserver.com",
    "bidswitch.net",
    "yieldmo.com",
    "sharethrough.com",
    "3lift.com",
    "teads.tv",
    "mgid.com",
    "revcontent.com",
    "propellerads.com",
    "popads.net",
    "popcash.net",
    "adsterra.com",
    "exoclick.com",
    "hotjar.com",
    "mouseflow.com",
    "fullstory.com",
    "crazyegg.com",
    "chartbeat.com",
    "adcolony.com",
    "serving-sys.com",
    "media.net",
    "zedo.com",
    "adroll.com",
    "demdex.net",
    "bluekai.com",
    "innity.com",
    "innity.net",
    "googletagservices.com",
    "googletagmanager.com",
    "app-measurement.com",
    "branch.io",
    "amplitude.com",
    "mixpanel.com",
    "segment.io",
    "segment.com",
    "heapanalytics.com",
    "kissmetrics.com",
    "ads-twitter.com",
    "static.ads-twitter.com",
    "analytics.tiktok.com",
    "ads.tiktok.com",
    "pixel.spotify.com",
    "adeventtracker.spotify.com",
    "analytics.spotify.com",
    "ads.yahoo.com",
    "advertising.com",
    // Bursa dan jaringan iklan tambahan (cakupan lebih luas, gaya Brave).
    "2mdn.net",
    "indexww.com",
    "contextweb.com",
    "lijit.com",
    "sonobi.com",
    "spotxchange.com",
    "spotx.tv",
    "adsafeprotected.com",
    "adsymptotic.com",
    "agkn.com",
    "rlcdn.com",
    "crwdcntrl.net",
    "everesttech.net",
    "gumgum.com",
    "districtm.io",
    "sharethrough.com",
    "yieldlab.net",
    "improvedigital.com",
    "onetag.com",
    "richaudience.com",
    "adyoulike.com",
    "connatix.com",
    "vidazoo.com",
    "aniview.com",
    "primis.tech",
    "smaato.net",
    "inmobi.com",
    "applovin.com",
    "vungle.com",
    "chartboost.com",
    "mopub.com",
    "tapad.com",
    "liadm.com",
    "id5-sync.com",
    "pubnative.net",
    "adkernel.com",
    "smartclip.net",
    "adtelligent.com",
    "yieldmo.com",
    // Pelacak / analitik tambahan.
    "clarity.ms",
    "mc.yandex.ru",
    "matomo.cloud",
    "stats.wp.com",
    "quantcast.com",
    "cxense.com",
    "permutive.com",
    "tynt.com",
    "parsely.com",
    "nr-data.net",
    "bugsnag.com",
    // Popunder / iklan agresif.
    "juicyads.com",
    "trafficjunky.com",
    "hilltopads.net",
    "clickadu.com",
    "a-mo.net",
    "admaven.com",
    "mgid.net",
    "revcontent.net",
];

/// Berkas logo situs yang disimpan (favicon), supaya bookmark tetap berlogo setelah dibuka ulang.
pub fn icon_file(dir: &Path, host: &str) -> PathBuf {
    let folder = dir.join("ikon");
    let _ = std::fs::create_dir_all(&folder);
    let safe: String = host.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    folder.join(format!("{safe}.png"))
}

pub fn is_blocked(url: &str) -> bool {
    let host = host_of(url).to_ascii_lowercase();
    BLOCKED.iter().any(|d| host == *d || host.strip_suffix(d).is_some_and(|p| p.ends_with('.')))
}

/// Cari saran untuk kotak alamat: bookmark dulu, lalu riwayat terbaru.
pub fn suggest(q: &str, marks: &[Bookmark], history: &[Visit], max: usize) -> Vec<Bookmark> {
    let q = q.trim().to_lowercase();
    let mut out: Vec<Bookmark> = Vec::new();
    if q.is_empty() {
        return out;
    }
    let all = marks.iter().map(|b| (&b.url, &b.title)).chain(history.iter().rev().map(|v| (&v.url, &v.title)));
    for (url, title) in all {
        if (url.to_lowercase().contains(&q) || title.to_lowercase().contains(&q)) && !out.iter().any(|o| o.url == *url) {
            out.push(Bookmark { url: url.clone(), title: title.clone() });
            if out.len() == max {
                break;
            }
        }
    }
    out
}

/// Rapikan alamat server DoH. "1.1.1.1" atau nama server saja dilengkapi menjadi alamat penuh.
pub fn doh_url(t: &str) -> Option<String> {
    let t = t.trim().trim_end_matches('/');
    let rest = t.strip_prefix("https://").unwrap_or(t);
    let (host, path) = rest.split_once('/').map_or((rest, "dns-query"), |(h, p)| (h, p));
    let good = host.contains('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c)) && path.chars().all(|c| c.is_ascii_graphic());
    good.then(|| format!("https://{host}/{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alamat_dns() {
        assert_eq!(doh_url(" 1.1.1.1 ").as_deref(), Some("https://1.1.1.1/dns-query"));
        assert_eq!(doh_url("https://dns.nextdns.io/abc12").as_deref(), Some("https://dns.nextdns.io/abc12"));
        assert_eq!(doh_url("http://dns.google/dns-query"), None);
        assert_eq!(doh_url("https://"), None);
        assert_eq!(doh_url("bukan alamat"), None);
    }

    #[test]
    fn alamat_dan_pencarian() {
        assert_eq!(resolve("youtube.com", 0), "https://youtube.com");
        assert_eq!(resolve(" https://a.b/c ", 0), "https://a.b/c");
        assert_eq!(resolve("localhost:3000/x", 0), "http://localhost:3000/x");
        assert_eq!(resolve("192.168.1.1", 0), "http://192.168.1.1");
        assert_eq!(resolve("tokopedia.com/cari?q=a", 0), "https://tokopedia.com/cari?q=a");
        assert_eq!(resolve("C:\\a b\\x.html", 0), "file:///C:/a%20b/x.html");
        assert_eq!(resolve("harga beras", 0), "https://www.google.com/search?q=harga+beras");
        assert_eq!(resolve("1+1=2 & é", 1), "https://duckduckgo.com/?q=1%2B1%3D2+%26+%C3%A9");
        assert!(resolve("javascript:alert(1)", 0).starts_with("https://www.google.com/search"));
        assert!(resolve("3.14", 0).starts_with("https://www.google.com/search"));
        assert!(resolve("node.js:abc", 0).starts_with("https://www.google.com/search"));
        assert!(resolve("x", 99).starts_with("https://www.google.com/"));
    }

    #[test]
    fn blokir_hanya_domain_yang_tepat() {
        assert!(is_blocked("https://ad.doubleclick.net/x"));
        assert!(is_blocked("https://doubleclick.net"));
        assert!(!is_blocked("https://notdoubleclick.net/"));
        assert!(!is_blocked("https://example.com/?u=https://ad.doubleclick.net/"));
        assert!(!is_blocked("https://www.youtube.com/watch?v=1"));
        assert!(!is_blocked("https://doubleclick.net@example.com/"));
    }

    #[test]
    fn saran_tanpa_duplikat() {
        let m = vec![Bookmark { url: "https://y.com/".into(), title: "YouTube".into() }];
        let h = vec![
            Visit { url: "https://y.com/".into(), title: "YouTube".into(), time: 1 },
            Visit { url: "https://z.com/you".into(), title: "Z".into(), time: 2 },
        ];
        assert_eq!(suggest("YOU", &m, &h, 7).len(), 2);
        assert_eq!(suggest("you", &m, &h, 1).len(), 1);
        assert!(suggest("  ", &m, &h, 7).is_empty());
    }

    #[test]
    fn kunci_situs() {
        assert_eq!(site_key("https://www.Example.com:8080/a?b=1").as_deref(), Some("example.com"));
        assert_eq!(site_key("http://example.com").as_deref(), Some("example.com"));
        assert_eq!(site_key("https://sub.www.example.com/x").as_deref(), Some("sub.www.example.com"));
        assert_eq!(site_key("https://www.www.example.com").as_deref(), Some("www.example.com"));
        assert_eq!(site_key("file:///C:/x.html"), None);
        assert_eq!(site_key("madify://home"), None);
        assert_eq!(site_key(""), None);
        assert!(safe_scheme("https://a.com"));
        assert!(safe_scheme(" HTTP://a.com"));
        assert!(safe_scheme("madify://settings"));
        assert!(!safe_scheme("javascript:alert(1)"));
        assert!(!safe_scheme("data:text/html,x"));
        assert!(!safe_scheme(""));
        let off = vec!["example.com".to_string()];
        assert!(shields_allowed(&off, "https://www.Example.com:8080/x"));
        assert!(!shields_allowed(&off, "https://other.com"));
        assert!(!shields_allowed(&[], "https://example.com"));
        assert!(!shields_allowed(&off, "madify://home"));
    }

    #[test]
    fn simpan_muat_dan_berkas_rusak() {
        let d = std::env::temp_dir().join(format!("madify-uji-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let s = Settings { engine: 2, ..Default::default() };
        assert!(save(&d, "a.json", &s) && save(&d, "a.json", &s));
        assert_eq!(load::<Settings>(&d, "a.json").unwrap().engine, 2);
        std::fs::write(d.join("a.json"), b"{rusak").unwrap();
        // Berkas rusak dipindahkan, lalu salinan .bak dari simpanan sebelumnya dipulihkan.
        assert_eq!(load::<Settings>(&d, "a.json").unwrap().engine, 2);
        assert!(std::fs::read_dir(&d).unwrap().filter_map(|e| e.ok()).any(|e| e.file_name().to_string_lossy().starts_with("a.json.rusak-")));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn simpan_atomik_dan_pulihkan() {
        let d = std::env::temp_dir().join(format!("madify-pulih-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(matches!(load_checked::<Settings>(&d, "z.json"), Load::Missing));
        assert!(save(&d, "z.json", &Settings { engine: 1, ..Default::default() }));
        assert!(matches!(load_checked::<Settings>(&d, "z.json"), Load::Ok(s) if s.engine == 1));
        assert!(save(&d, "z.json", &Settings { engine: 2, ..Default::default() }));
        assert!(d.join("z.json.bak").exists());
        std::fs::write(d.join("z.json"), b"{rusak").unwrap();
        match load_checked::<Settings>(&d, "z.json") {
            Load::Recovered(s) => assert_eq!(s.engine, 1),
            _ => panic!("harus pulih dari salinan .bak"),
        }
        assert!(!d.join("z.json").exists());
        // Kerusakan kedua tidak menimpa salinan pertama: namanya berbeda.
        std::fs::write(d.join("z.json"), b"{rusak lagi").unwrap();
        assert!(matches!(load_checked::<Settings>(&d, "z.json"), Load::Recovered(_)));
        let names: Vec<String> = std::fs::read_dir(&d).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        let quarantined: Vec<&String> = names.iter().filter(|n| n.starts_with("z.json.rusak-")).collect();
        assert_eq!(quarantined.len(), 2, "{names:?}");
        assert_ne!(quarantined[0], quarantined[1]);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
