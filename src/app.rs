//! State aplikasi, penanganan kejadian, dan gambar antarmuka.
//!
//! Aturan penting: semua kejadian masuk antrean dan diproses satu per satu di `drain`.
//! Menu dan dialog (yang memutar message loop sendiri) dijalankan sebagai `Modal`
//! setelah pinjaman `APP` dilepas, sehingga tidak ada pinjaman ganda.
use crate::engine::{self, Env, View};
use crate::gfx::*;
use crate::google::Account;
use crate::lang::{self, tr, trf};
use crate::scene;
use crate::store::{self, *};
use crate::update;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Controller, ICoreWebView2DownloadOperation};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Controls::{SetWindowTheme, EM_SETSEL};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[path = "dl.rs"]
mod dl;
#[path = "ext.rs"]
mod ext;
#[path = "intro.rs"]
mod intro;
#[path = "ui.rs"]
mod ui;

thread_local! {
    pub static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    pub static MAIN: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    /// Benar selama teks kotak alamat diubah oleh program, bukan pengguna.
    pub static SETTING_TEXT: Cell<bool> = const { Cell::new(false) };
    /// Layar penuh sedang aktif, jadi Esc berarti keluar darinya.
    static FULL: Cell<bool> = const { Cell::new(false) };
    /// Warna teks, latar, dan kuas kotak alamat. Terpisah dari `APP` karena Windows
    /// memintanya juga saat `APP` sedang dipinjam (kalau gagal, kotaknya jadi putih).
    pub static EDIT_COLORS: Cell<(COLORREF, COLORREF, HBRUSH)> =
        const { Cell::new((COLORREF(0), COLORREF(0), HBRUSH(std::ptr::null_mut()))) };
}

pub const WM_DRAIN: u32 = WM_APP + 1;
/// Dikirim thread pelukis saat wallpaper selesai.
pub const WM_SCENE: u32 = WM_APP + 2;
/// Dikirim thread login Google saat selesai.
pub const WM_LOGIN: u32 = WM_APP + 3;
/// Dikirim thread pembaruan saat ada kabar.
pub const WM_UPDATE: u32 = WM_APP + 4;
/// Dikirim thread ekstensi saat unduhannya selesai.
pub const WM_EXT: u32 = WM_APP + 5;
type Painted = (String, i32, i32, Vec<u32>);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    NewTab,
    CloseTab,
    Reopen,
    NextTab,
    PrevTab,
    TabN(usize),
    FocusUrl,
    Reload,
    Back,
    Forward,
    Home,
    Star,
    History,
    Bookmarks,
    Downloads,
    Settings,
    Memory,
    Private,
    ToggleBar,
    Fullscreen,
    Print,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Quit,
    Burn,
    Unfull,
    Pip,
    SideTabs,
    Extensions,
    Reader,
    DevTools,
    Find,
    FindNext,
    FindPrev,
    Switcher,
}

pub enum ExtEv {
    /// Pengguna setuju memasang ekstensi yang sudah disiapkan.
    Install(String),
    /// Mesin selesai memuatnya, atau menolaknya.
    Added(String, windows::core::Result<bool>),
    Remove(String),
    Gone(String),
    Open(String),
    /// Sematkan / lepas ikon ekstensi dari toolbar.
    Pin(String),
    /// Nyalakan atau matikan ekstensi.
    Switch(String),
    /// Minta konfirmasi sebelum menghapus ekstensi.
    Confirm(String),
    /// Jendela kecilnya ditinggalkan.
    Blur(isize),
    Size(i32, i32),
}

pub enum Ev {
    EnvReady(windows::core::Result<Env>),
    ViewReady(u64, windows::core::Result<ICoreWebView2Controller>),
    EngineDied,
    Title(u64, String),
    Source(u64, String, bool),
    Loading(u64),
    /// Selesai dimuat: berhasil atau tidak, dan kode galat mesin.
    Loaded(u64, bool, i32),
    Nav(u64, bool, bool),
    Favicon(u64, Option<Image>, Vec<u8>),
    Audio(u64, bool),
    Download(u64, i32),
    PageFullscreen(u64, bool),
    OpenTab(u64, String),
    CloseTab(u64),
    ForceClose(u64),
    CloseOthers(u64),
    Duplicate(u64),
    Mute(u64),
    Pin(u64),
    Group(u64, u8),
    GroupMenu(u64),
    NewGroup(u64),
    Recolor(u8, u8),
    RenameGroup(u8),
    Collapse(u8),
    DelBookmark(usize),
    DelHistory(usize),
    Wallpaper(String),
    PickedImage(PathBuf),
    ClearHistory,
    /// Hapus data terpilih: riwayat, cookie dan data situs, cache.
    ClearData(bool, bool, bool),
    /// Hasil penghapusan data situs oleh mesin web.
    Cleared(bool),
    Cmd(Cmd),
    Go(String),
    Size(bool),
    Moved,
    Dpi(u32),
    Focus,
    /// Simpan saat Windows akan dimatikan atau pengguna keluar: tanpa dialog.
    SaveQuit,
    Tick,
    SceneReady,
    MouseDown(i32, i32, u8),
    MouseUp(i32, i32),
    MouseMove(i32, i32, bool),
    MouseLeave,
    Wheel(i32),
    UrlTyped,
    UrlEnter,
    UrlEsc,
    UrlArrow(i32),
    UrlBlur,
    SuggestClick(i32),
    Anim,
    Theme,
    /// Tidurkan semua tab lain sekarang.
    Douse,
    /// Buka pengaturan pada bagian tertentu.
    Section(usize),
    /// Isi ulang waktu Tab Bara.
    Refuel(u64),
    PickImage,
    ForceQuit,
    PopMove(i32, i32),
    PopClick(i32, i32),
    PopKey(u16),
    DlgKey(u16),
    /// Hasil pencarian di halaman: tab, jumlah temuan, indeks aktif, dan apakah dari API pasti.
    Find(u64, i32, i32, bool),
    FindTyped,
    FindKey(u16),
    FindClick(i32, i32),
    /// Ketikan di kotak pencarian cepat, tombol yang ditekan di sana, dan baris yang dipilih.
    SwitchTyped,
    SwitchKey(u16),
    /// Roda tetikus dengan Ctrl di halaman: +1 memperbesar, -1 memperkecil.
    ZoomWheel(i32),
    /// Label zoom di layar sudah cukup lama tampil.
    BadgeEnd,
    PopBlur,
    /// Ketikan di kotak cari halaman riwayat/bookmark, dan Esc di sana.
    ListTyped,
    ListEsc,
    DlNew(u64, ICoreWebView2DownloadOperation),
    DlTick,
    LoginDone,
    Update,
    /// Isi halaman pertama sudah ada: latar kembali ke putih bawaan web.
    Dom(u64),
    /// Periksa apakah kursor menyentuh tepi atas saat layar penuh.
    Peek,
    Key(u16),
    /// Hasil picture-in-picture: menyala, atau dimatikan. Keduanya salah berarti gagal.
    Pip(u64, bool, bool),
    /// Impor bookmark dari berkas browser lain.
    Import(PathBuf),
    /// Simpan bookmark ke berkas HTML.
    ExportMarks(PathBuf),
    /// Ubah bookmark yang sudah ada.
    EditMark(usize),
    Ext(ExtEv),
    ExtMsg,
}

pub enum Modal {
    MainMenu,
    TabMenu(u64, bool),
    GroupMenu(u64),
    MarkMenu(usize),
    WallMenu,
    ImportMenu,
    RowMenu(usize),
    ExtMenu,
    /// Menu klik-kanan satu ikon ekstensi di toolbar.
    ExtOne(usize),
    AskExt(String, crate::crx::Info),
    AskExtGone(String),
    Meter,
    Shield,
    PickImage,
    Msg(String),
    ConfirmClose(u64),
    ConfirmQuit,
    ConfirmClearHistory,
    /// Pilih data yang akan dihapus.
    ClearData,
    /// Palet pencarian cepat.
    Switcher,
    Private,
    Destroy,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Hit {
    Tab(u64),
    TabClose(u64),
    TabAudio(u64),
    NewTab,
    Back,
    Forward,
    Reload,
    Home,
    Star,
    Menu,
    Omni,
    Mark(usize),
    Wall,
    Row(usize),
    RowDel(usize),
    ClearHistory,
    AddMark,
    ShieldAllow(usize),
    ListClear,
    Close,
    Max,
    Min,
    Meter,
    Burn,
    Shield,
    Nav(usize),
    Set(u8, u8),
    Group(u8),
    Downloads,
    PickDns,
    Upgrade,
    NoNews,
    Dl(usize, u8),
    Ext(usize, u8),
    Intro(u8),
    Login,
    Logout,
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Web,
    Home,
    History,
    Bookmarks,
    Settings,
    Memory,
    Downloads,
    Extensions,
}

impl Page {
    const INTERNAL: [(Page, &'static str, &'static str); 7] = [
        (Page::Home, "madify://home", "Tab baru"),
        (Page::History, "madify://history", "Riwayat"),
        (Page::Bookmarks, "madify://bookmarks", "Bookmark"),
        (Page::Settings, "madify://settings", "Pengaturan"),
        (Page::Memory, "madify://memory", "Pemakaian memori"),
        (Page::Downloads, "madify://downloads", "Unduhan"),
        (Page::Extensions, "madify://extensions", "Ekstensi"),
    ];
    fn from_url(u: &str) -> Page {
        let u = u.trim_end_matches('/').to_ascii_lowercase();
        // Nama lama dari versi pra-rilis, supaya tab tersimpan tetap terbuka.
        let u = match u.as_str() {
            "madify://riwayat" => "madify://history",
            "madify://bookmark" => "madify://bookmarks",
            "madify://pengaturan" => "madify://settings",
            "madify://memori" => "madify://memory",
            "madify://unduhan" => "madify://downloads",
            u => u,
        };
        Self::INTERNAL.iter().find(|p| p.1 == u).map_or(Page::Home, |p| p.0)
    }
    fn info(self) -> Option<&'static (Page, &'static str, &'static str)> {
        Self::INTERNAL.iter().find(|p| p.0 == self)
    }
}

struct Tab {
    id: u64,
    page: Page,
    url: String,
    title: String,
    icon: Option<Rc<Image>>,
    view: Option<View>,
    creating: bool,
    shown: bool,
    /// Halaman gagal dibuka: judul dan keterangannya.
    err: Option<(&'static str, &'static str)>,
    loading: bool,
    back: bool,
    fwd: bool,
    audio: bool,
    muted: bool,
    downloads: i32,
    seen: Instant,
    /// Videonya sedang tampil di jendela kecil, jadi tab ini tidak ditidurkan.
    pip: bool,
    /// Tab Bara: saat tab ini hangus.
    burn: Option<Instant>,
    /// Tab disematkan: tampil ringkas di kiri dan tidak pernah ditidurkan.
    pinned: bool,
    /// Grup warna, 0 = tanpa grup, 1..=6 = warna.
    group: u8,
    /// Situs yang zoomnya terakhir diterapkan ke tab ini.
    zoom_host: String,
}

impl Tab {
    fn can_sleep(&self) -> bool {
        !self.shown && !self.pinned && !self.audio && !self.pip && !self.loading && self.downloads == 0 && self.view.as_ref().is_some_and(|v| !v.suspended)
    }
    fn address(&self) -> &str {
        match self.page.info() {
            Some((Page::Home, ..)) => "",
            Some(p) => p.1,
            None if self.url == "about:blank" => "",
            None => &self.url,
        }
    }
    fn label(&self) -> &str {
        match self.page.info() {
            Some(p) => tr(p.2),
            None if self.title.is_empty() => &self.url,
            None => &self.title,
        }
    }
}

#[derive(Clone, Copy)]
struct Colors {
    bar: u32,
    field: u32,
    text: u32,
    dim: u32,
    hover: u32,
    page: u32,
}

/// Warna bar, kartu, dan latar untuk satu tema: dasar netral yang dicampur warna khas temanya.
/// Mode terang sengaja abu-abu lembut, bukan putih, supaya tidak menyilaukan.
fn colors(theme: usize, dark: bool) -> Colors {
    let tint = ui::THEMES[theme.min(ui::THEMES.len() - 1)].3;
    let m = |base: u32, t: f32| ui::lerp(base, tint, t);
    if dark {
        Colors { bar: m(0x141318, 0.08), field: m(0x232228, 0.13), text: 0xf5f3f8, dim: m(0xa9a6af, 0.12), hover: m(0x323138, 0.22), page: m(0x0f0e12, 0.045) }
    } else {
        Colors { bar: m(0xd3d1d7, 0.10), field: m(0xecebee, 0.05), text: 0x231f2a, dim: m(0x5a5661, 0.12), hover: m(0xc3c1c9, 0.18), page: m(0xdddbe0, 0.07) }
    }
}
/// Tinggi kartu pemberitahuan di bawah toolbar.
const NOTICE: i32 = 66;

struct Fonts {
    ui: Font,
    semi: Font,
    title: Font,
    hello: Font,
    big: Font,
    bold: Font,
    small: Font,
    icon: Font,
    clock: Font,
    head: Font,
    tiny: Font,
}

impl Fonts {
    fn new(d: i32) -> Self {
        let s = |v: i32| v * d / 96;
        Self {
            ui: Font::new(s(13), 400, false),
            semi: Font::new(s(13), 400, false),
            title: Font::new(s(18), 400, false),
            hello: Font::new(s(42), 300, false),
            big: Font::new(s(30), 400, true),
            bold: Font::new(s(14), 400, false),
            small: Font::new(s(12), 400, false),
            icon: Font::new(s(14), 400, true),
            clock: Font::new(s(96), 300, false),
            tiny: Font::new(s(10), 400, true),
            head: Font::new(s(26), 350, false),
        }
    }
}

pub struct App {
    hwnd: HWND,
    pub edit: HWND,
    popup: HWND,
    /// Kotak isian dan daftar tab.
    find_hwnd: HWND,
    find_edit: HWND,
    /// Kotak cari di halaman riwayat dan bookmark.
    list_edit: HWND,
    list_q: String,
    find_open: bool,
    find_tab: u64,
    find_term: String,
    find_count: i32,
    find_index: i32,
    find_exact: bool,
    find_bad: bool,
    /// Zoom per situs, dan label persentase yang sedang tampil.
    zoom: HashMap<String, f64>,
    zoom_dirty: bool,
    badge: Option<f64>,
    toast: HWND,
    dir: PathBuf,
    private: bool,
    set: Settings,
    marks: Vec<Bookmark>,
    history: Vec<Visit>,
    history_dirty: bool,
    saved_session: String,
    save_warned: bool,
    /// Berkas yang gagal ditulis terakhir kali; dicoba lagi di `save_all`.
    settings_dirty: bool,
    marks_dirty: bool,
    env: Option<Env>,
    env_creating: bool,
    last_death: Option<Instant>,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    closed: Vec<(String, String)>,
    icons: HashMap<String, Rc<Image>>,
    /// Byte PNG favicon terbaru per host, untuk disimpan saat situs di-bookmark.
    fav_bytes: HashMap<String, Vec<u8>>,
    /// Daftar grup tab (indeks = id grup - 1).
    groups: Vec<store::Group>,
    modals: Vec<Modal>,
    dpi: i32,
    fonts: Fonts,
    pub dark: bool,
    edit_brush: HBRUSH,
    hits: Vec<(RECT, Hit)>,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    tab_w: i32,
    scroll: i32,
    typed: bool,
    shown_url: (u64, String),
    sugg: Vec<Bookmark>,
    sugg_sel: i32,
    minimized: bool,
    page_full: bool,
    user_full: bool,
    windowed: Option<(isize, WINDOWPLACEMENT)>,
    wall: Option<(String, Surface)>,
    painting: Option<std::sync::mpsc::Receiver<Painted>>,
    mem: Vec<(String, u64)>,
    minute: u16,
    content: RECT,
    menu: HWND,
    pop: Option<ui::Pop>,
    pop_closed: Option<(u8, Instant)>,
    anim: HashMap<Hit, f32>,
    /// Posisi sakelar 0..1: blokir iklan, bar bookmark, pulihkan tab, Kawah Hidup.
    tog: [f32; 7],
    side_scroll: i32,
    /// Lebar tombol "Pasang di Madify" di kotak alamat.
    offer_w: i32,
    /// Tab yang terakhir dipastikan terlihat di bar samping.
    side_seen: u64,
    place: Option<Place>,
    is_default: bool,
    spin: f32,
    /// Jeda timer animasi yang sedang menyala; 0 = mati.
    anim_ms: u32,
    section: usize,
    scroll_max: i32,
    thumbs: Vec<Surface>,
    own_thumb: Option<(String, Surface)>,
    /// Memori sebelum dipadamkan, MB yang hemat (setelah diukur), waktu mulai.
    doused: Option<(u64, Option<u64>, Instant)>,
    /// Tingkat lava Kawah Hidup, 0 sampai 4.
    lava: i32,
    /// Bar ditampilkan sementara di layar penuh karena kursor menyentuh tepi atas.
    peek: bool,
    timers: (bool, bool),
    dls: Vec<dl::Dl>,
    intro: Option<intro::Intro>,
    account: Option<Account>,
    photo: Option<Rc<Image>>,
    login: Option<intro::Login>,
    /// Versi baru yang ditawarkan, dan apakah installernya sedang diunduh.
    news: Option<update::News>,
    fetching: bool,
    upd: Option<std::sync::mpsc::Receiver<update::Msg>>,
    asked: Option<Instant>,
    exts: Vec<ext::Ext>,
    ext_pop: Option<ext::ExtPop>,
    /// Ekstensi yang sedang diunduh.
    ext_busy: Option<String>,
    /// Daftar ekstensi sudah dicocokkan dengan mesin yang sedang menyala.
    ext_synced: bool,
    ext_asked: Option<Instant>,
    ext_tx: std::sync::mpsc::Sender<crate::crx::Msg>,
    ext_rx: std::sync::mpsc::Receiver<crate::crx::Msg>,
}

pub fn post(ev: Ev) {
    QUEUE.with_borrow_mut(|q| q.push_back(ev));
    let _ = unsafe { PostMessageW(Some(MAIN.get()), WM_DRAIN, WPARAM(0), LPARAM(0)) };
}

pub fn dispatch(ev: Ev) {
    QUEUE.with_borrow_mut(|q| q.push_back(ev));
    drain();
}

pub fn drain() {
    loop {
        let modals = APP.with(|a| {
            let Ok(mut a) = a.try_borrow_mut() else { return None };
            let app = a.as_mut()?;
            let ev = QUEUE.with_borrow_mut(|q| q.pop_front())?;
            app.handle(ev);
            // Saat keluar, pesan ditampilkan sebagai dialog Windows karena jendela segera ditutup.
            if !app.modals.iter().any(|m| matches!(m, Modal::Destroy)) {
                app.flush_modals();
            }
            Some(std::mem::take(&mut app.modals))
        });
        let Some(modals) = modals else { return };
        for m in modals {
            run_modal(m);
        }
    }
}

pub fn key_to_cmd(vk: u16) -> Option<Cmd> {
    if VIRTUAL_KEY(vk) == VK_ESCAPE && FULL.get() {
        return Some(Cmd::Unfull);
    }
    let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    map_key(vk, down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Chord {
    pub vk: u16,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

pub struct Shortcut {
    pub label: &'static str,
    pub keys: &'static str,
    pub cmd: Cmd,
    pub chords: &'static [Chord],
}

const fn ch(vk: VIRTUAL_KEY, ctrl: bool, shift: bool, alt: bool) -> Chord {
    Chord { vk: vk.0, ctrl, shift, alt }
}

/// Satu sumber untuk pemetaan tombol keyboard dan daftar pintasan di Pengaturan.
pub const SHORTCUTS: &[Shortcut] = &[
    Shortcut { label: "Tab baru", keys: "Ctrl+T", cmd: Cmd::NewTab, chords: &[ch(VK_T, true, false, false), ch(VK_N, true, false, false)] },
    Shortcut { label: "Tab Bara", keys: "Ctrl+Shift+E", cmd: Cmd::Burn, chords: &[ch(VK_E, true, true, false)] },
    Shortcut { label: "Tutup tab", keys: "Ctrl+W", cmd: Cmd::CloseTab, chords: &[ch(VK_W, true, false, false), ch(VK_F4, true, false, false)] },
    Shortcut { label: "Buka lagi tab tertutup", keys: "Ctrl+Shift+T", cmd: Cmd::Reopen, chords: &[ch(VK_T, true, true, false)] },
    Shortcut { label: "Pindah tab", keys: "Ctrl+Tab", cmd: Cmd::NextTab, chords: &[ch(VK_TAB, true, false, false), ch(VK_NEXT, true, false, false)] },
    Shortcut { label: "Tab sebelumnya", keys: "Ctrl+Shift+Tab", cmd: Cmd::PrevTab, chords: &[ch(VK_TAB, true, true, false), ch(VK_PRIOR, true, false, false)] },
    Shortcut {
        label: "Kotak alamat",
        keys: "Ctrl+L",
        cmd: Cmd::FocusUrl,
        chords: &[ch(VK_L, true, false, false), ch(VK_K, true, false, false), ch(VK_D, false, false, true), ch(VK_F6, false, false, false)],
    },
    Shortcut { label: "Bookmark halaman", keys: "Ctrl+D", cmd: Cmd::Star, chords: &[ch(VK_D, true, false, false)] },
    Shortcut { label: "Bookmark", keys: "Ctrl+Shift+O", cmd: Cmd::Bookmarks, chords: &[ch(VK_O, true, true, false)] },
    Shortcut { label: "Bar bookmark", keys: "Ctrl+Shift+B", cmd: Cmd::ToggleBar, chords: &[ch(VK_B, true, true, false)] },
    Shortcut { label: "Riwayat", keys: "Ctrl+H", cmd: Cmd::History, chords: &[ch(VK_H, true, false, false)] },
    Shortcut { label: "Unduhan", keys: "Ctrl+J", cmd: Cmd::Downloads, chords: &[ch(VK_J, true, false, false)] },
    Shortcut { label: "Cetak", keys: "Ctrl+P", cmd: Cmd::Print, chords: &[ch(VK_P, true, false, false)] },
    Shortcut { label: "Jendela privat", keys: "Ctrl+Shift+N", cmd: Cmd::Private, chords: &[ch(VK_N, true, true, false)] },
    Shortcut { label: "Muat ulang", keys: "F5", cmd: Cmd::Reload, chords: &[ch(VK_F5, false, false, false), ch(VK_R, true, false, false)] },
    Shortcut { label: "Kembali", keys: "Alt+Left", cmd: Cmd::Back, chords: &[ch(VK_LEFT, false, false, true)] },
    Shortcut { label: "Maju", keys: "Alt+Right", cmd: Cmd::Forward, chords: &[ch(VK_RIGHT, false, false, true)] },
    Shortcut { label: "Layar penuh", keys: "F11", cmd: Cmd::Fullscreen, chords: &[ch(VK_F11, false, false, false)] },
    Shortcut { label: "Home page", keys: "Alt+Home", cmd: Cmd::Home, chords: &[ch(VK_HOME, false, false, true)] },
    Shortcut { label: "Video di jendela kecil", keys: "Alt+P", cmd: Cmd::Pip, chords: &[ch(VK_P, false, false, true)] },
    Shortcut { label: "Tab vertikal", keys: "Ctrl+Shift+,", cmd: Cmd::SideTabs, chords: &[ch(VK_OEM_COMMA, true, true, false)] },
    Shortcut { label: "Alat pengembang", keys: "F12", cmd: Cmd::DevTools, chords: &[ch(VK_F12, false, false, false), ch(VK_I, true, true, false)] },
    Shortcut { label: "Cari di halaman", keys: "Ctrl+F", cmd: Cmd::Find, chords: &[ch(VK_F, true, false, false)] },
    Shortcut { label: "Cari berikutnya", keys: "F3", cmd: Cmd::FindNext, chords: &[ch(VK_F3, false, false, false)] },
    Shortcut { label: "Cari sebelumnya", keys: "Shift+F3", cmd: Cmd::FindPrev, chords: &[ch(VK_F3, false, true, false)] },
    Shortcut {
        label: "Perbesar",
        keys: "Ctrl+=",
        cmd: Cmd::ZoomIn,
        chords: &[ch(VK_OEM_PLUS, true, false, false), ch(VK_OEM_PLUS, true, true, false), ch(VK_ADD, true, false, false)],
    },
    Shortcut { label: "Perkecil", keys: "Ctrl+-", cmd: Cmd::ZoomOut, chords: &[ch(VK_OEM_MINUS, true, false, false), ch(VK_SUBTRACT, true, false, false)] },
    Shortcut { label: "Ukuran asli", keys: "Ctrl+0", cmd: Cmd::ZoomReset, chords: &[ch(VK_0, true, false, false), ch(VK_NUMPAD0, true, false, false)] },
    Shortcut { label: "Pencarian cepat", keys: "Ctrl+Shift+P", cmd: Cmd::Switcher, chords: &[ch(VK_P, true, true, false)] },
];

/// Label jumlah temuan di bilah pencarian.
pub fn find_label(count: i32, index: i32, exact: bool, bad: bool) -> String {
    if bad {
        return tr("Perlu WebView2 yang lebih baru").to_string();
    }
    if count <= 0 {
        return tr("Tidak ada hasil").to_string();
    }
    if exact {
        format!("{}/{}", index + 1, count)
    } else {
        tr("Ditemukan").to_string()
    }
}

/// Faktor zoom berikutnya: 0.0 kembali ke 100%, sisanya digeser dan dibatasi 30%–400%.
pub fn zoom_target(current: f64, step: f64) -> f64 {
    if step == 0.0 {
        return 1.0;
    }
    (((current + step).clamp(0.3, 4.0)) * 100.0).round() / 100.0
}

/// Simpan zoom satu situs; 100% berarti hapus, dan daftar dibatasi 500 situs.
pub fn zoom_map_set(map: &mut HashMap<String, f64>, host: &str, z: f64) {
    let z = (z * 100.0).round() / 100.0;
    if !z.is_finite() || z == 1.0 {
        map.remove(host);
        return;
    }
    map.insert(host.to_string(), z.clamp(0.3, 4.0));
    while map.len() > 500 {
        let Some(k) = map.keys().next().cloned() else { break };
        map.remove(&k);
    }
}

/// Baca satu berkas data sambil mencatat masalahnya untuk diberitahukan sekali ke pengguna.
fn load_or<T: serde::de::DeserializeOwned>(dir: &std::path::Path, name: &str, notes: &mut Vec<String>) -> Option<T> {
    match store::load_checked::<T>(dir, name) {
        store::Load::Missing => None,
        store::Load::Ok(v) => Some(v),
        store::Load::Recovered(v) => {
            notes.push(trf("{} dipulihkan dari salinan terakhir.", &[&name]));
            Some(v)
        }
        store::Load::Corrupt => {
            notes.push(trf("{} rusak dan direset. Salinannya disimpan.", &[&name]));
            None
        }
        store::Load::Unavailable => {
            notes.push(trf("{} tidak bisa dibaca.", &[&name]));
            None
        }
    }
}

/// Urutan baris daftar yang cocok dengan ketikan, dicocokkan ke judul atau alamat.
pub fn filter_rows(q: &str, rows: &[(String, String)]) -> Vec<usize> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return (0..rows.len()).collect();
    }
    rows.iter().enumerate().filter(|(_, (t, u))| t.to_lowercase().contains(&q) || u.to_lowercase().contains(&q)).map(|(i, _)| i).collect()
}

const MARKS_MAX: usize = 10_000;

/// Bookmark sebagai berkas HTML gaya Netscape, yang bisa diimpor browser lain.
pub fn netscape_bookmarks(v: &[Bookmark]) -> String {
    fn esc(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
    }
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n",
    );
    for b in v {
        out.push_str(&format!("    <DT><A HREF=\"{}\">{}</A>\n", esc(&b.url), esc(&b.title)));
    }
    out += "</DL><p>\n";
    out
}

/// Satu baris di jendela pencarian cepat.
#[derive(Clone)]
pub struct SwitchRow {
    /// 0 tab, 1 tab ditutup, 2 riwayat, 3 bookmark, 4 perintah.
    pub kind: u8,
    pub group: &'static str,
    pub title: String,
    pub sub: String,
    pub glyph: &'static str,
    pub act: SwitchAct,
}

#[derive(Clone)]
pub enum SwitchAct {
    Tab(u64),
    Url(String),
    Cmd(Cmd),
}

#[cfg(test)]
fn switch_row(kind: u8, group: &'static str, title: &str, sub: &str) -> SwitchRow {
    SwitchRow { kind, group, title: title.into(), sub: sub.into(), glyph: "", act: SwitchAct::Url(String::new()) }
}

/// Skor pencocokan huruf berurutan (tidak peka huruf besar); None bila tidak cocok.
pub fn fuzzy(q: &str, text: &str) -> Option<i32> {
    let q: Vec<char> = q.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut score, mut at) = (0i32, 0usize);
    for c in q {
        let pos = at + t.get(at..)?.iter().position(|x| *x == c)?;
        score += 1;
        if pos == at {
            score += 3;
        }
        if pos == 0 || t[pos - 1] == ' ' {
            score += 5;
        }
        at = pos + 1;
    }
    Some(score)
}

/// Urutan baris yang cocok dengan ketikan; `>` hanya perintah, `@` hanya tab.
pub fn switch_filter(rows: &[SwitchRow], q: &str) -> Vec<usize> {
    let (q, only) = if let Some(r) = q.strip_prefix('>') {
        (r, Some(4u8))
    } else if let Some(r) = q.strip_prefix('@') {
        (r, Some(0u8))
    } else {
        (q, None)
    };
    let mut out: Vec<(i32, usize)> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| only.is_none_or(|k| r.kind == k))
        .filter_map(|(i, r)| fuzzy(q, &r.title).or_else(|| fuzzy(q, &r.sub)).map(|s| (s, i)))
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    out.into_iter().map(|(_, i)| i).collect()
}

/// Buang bookmark kosong atau ganda, isi judul yang hilang, dan batasi jumlahnya.
fn clean_marks(v: Vec<Bookmark>) -> Vec<Bookmark> {
    let mut out: Vec<Bookmark> = Vec::new();
    for mut b in v {
        b.url = b.url.trim().to_string();
        b.title = b.title.trim().to_string();
        if b.url.is_empty() || out.iter().any(|o| o.url == b.url) {
            continue;
        }
        if b.title.is_empty() {
            b.title = host_of(&b.url).to_string();
        }
        out.push(b);
        if out.len() >= MARKS_MAX {
            break;
        }
    }
    out
}

/// Buang riwayat kosong, rapikan waktu yang mustahil, dan sisakan yang terbaru.
fn clean_history(mut v: Vec<Visit>) -> Vec<Visit> {
    let cap = now();
    v.retain_mut(|h| {
        h.url = h.url.trim().to_string();
        if h.url.is_empty() {
            return false;
        }
        h.time = h.time.min(cap);
        h.title = h.title.trim().to_string();
        if h.title.is_empty() {
            h.title = host_of(&h.url).to_string();
        }
        true
    });
    let extra = v.len().saturating_sub(HISTORY_MAX);
    v.drain(..extra);
    v
}

/// Hanya kunci host yang wajar dan faktor zoom yang masuk akal yang dipertahankan.
fn clean_zoom(m: HashMap<String, f64>) -> HashMap<String, f64> {
    let mut out = HashMap::new();
    for (k, v) in m {
        let k = k.trim().to_ascii_lowercase();
        let ok = !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
        if ok && v.is_finite() && (0.3..=4.0).contains(&v) && v != 1.0 {
            zoom_map_set(&mut out, &k, v);
        }
    }
    out
}

fn map_key(vk: u16, ctrl: bool, shift: bool, alt: bool) -> Option<Cmd> {
    let want = Chord { vk, ctrl, shift, alt };
    if let Some(s) = SHORTCUTS.iter().find(|s| s.chords.contains(&want)) {
        return Some(s.cmd);
    }
    if ctrl && !shift && !alt && (0x31..=0x39).contains(&vk) {
        return Some(Cmd::TabN((vk - 0x31) as usize));
    }
    None
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(hwnd: HWND, edit: HWND, popup: HWND, menu: HWND, find_hwnd: HWND, toast: HWND, dir: PathBuf, private: bool, dpi: u32) -> Self {
        let mut notes: Vec<String> = Vec::new();
        let mut set: Settings = load_or(&dir, "pengaturan.json", &mut notes).unwrap_or_default();
        set.sleep_secs = set.sleep_secs.clamp(5, 3600);
        set.burn_min = set.burn_min.clamp(1, 240);
        set.engine = set.engine.min(ENGINES.len() - 1);
        set.discard_min = set.discard_min.min(720);
        set.mem_limit = set.mem_limit.min(65536);
        set.lang = set.lang.min(lang::LANGS.len() - 1);
        set.dns = set.dns.min(ui::DNS.len() - 1);
        set.accent = set.accent.min(ui::THEMES.len() - 1);
        set.mode = set.mode.min(2);
        engine::ADBLOCK.set(set.adblock);
        engine::SOFT_GPU.set(set.no_gpu);
        let marks = load_or(&dir, "bookmark.json", &mut notes).map(clean_marks).filter(|m| !m.is_empty()).unwrap_or_else(|| {
            [("Google", "https://www.google.com/"), ("YouTube", "https://www.youtube.com/"), ("Gmail", "https://mail.google.com/")]
                .map(|(t, u)| Bookmark { url: u.into(), title: t.into() })
                .to_vec()
        });
        let tog = [set.adblock, set.bookmark_bar, set.restore, set.live_wall, set.updates, set.side_tabs, set.no_gpu].map(|b| b as u8 as f32);
        let zoom: HashMap<String, f64> = if private {
            HashMap::new()
        } else {
            clean_zoom(load_or::<Vec<(String, f64)>>(&dir, "zoom.json", &mut notes).unwrap_or_default().into_iter().collect())
        };
        let history = if private { vec![] } else { clean_history(load_or(&dir, "riwayat.json", &mut notes).unwrap_or_default()) };
        let (ext_tx, ext_rx) = std::sync::mpsc::channel();
        let mut app = Self {
            hwnd,
            edit,
            popup,
            private,
            set,
            marks,
            find_hwnd,
            find_edit: HWND(std::ptr::null_mut()),
            list_edit: HWND(std::ptr::null_mut()),
            list_q: String::new(),
            find_open: false,
            find_tab: 0,
            find_term: String::new(),
            find_count: 0,
            find_index: 0,
            find_exact: true,
            find_bad: false,
            zoom,
            zoom_dirty: false,
            badge: None,
            toast,
            history,
            dir,
            history_dirty: false,
            saved_session: String::new(),
            save_warned: false,
            settings_dirty: false,
            marks_dirty: false,
            env: None,
            env_creating: false,
            last_death: None,
            tabs: vec![],
            active: 0,
            next_id: 1,
            closed: vec![],
            icons: HashMap::new(),
            fav_bytes: HashMap::new(),
            groups: Vec::new(),
            modals: vec![],
            dpi: dpi as i32,
            fonts: Fonts::new(dpi as i32),
            dark: true,
            edit_brush: HBRUSH::default(),
            hits: vec![],
            hover: None,
            pressed: None,
            tab_w: 1,
            scroll: 0,
            typed: false,
            shown_url: (0, "\0".into()),
            sugg: vec![],
            sugg_sel: -1,
            minimized: false,
            page_full: false,
            user_full: false,
            windowed: None,
            wall: None,
            painting: None,
            mem: vec![],
            minute: 99,
            content: RECT::default(),
            menu,
            pop: None,
            pop_closed: None,
            anim: HashMap::new(),
            tog,
            side_scroll: 0,
            offer_w: 0,
            side_seen: 0,
            place: None,
            is_default: false,
            spin: 0.0,
            anim_ms: 0,
            section: 0,
            scroll_max: 0,
            thumbs: vec![],
            own_thumb: None,
            doused: None,
            lava: 0,
            peek: false,
            timers: (false, false),
            dls: vec![],
            intro: None,
            account: None,
            photo: None,
            login: None,
            news: None,
            fetching: false,
            upd: None,
            asked: None,
            exts: vec![],
            ext_pop: None,
            ext_busy: None,
            ext_synced: false,
            ext_asked: None,
            ext_tx,
            ext_rx,
        };
        lang::set(app.set.lang);
        app.load_dls();
        app.load_exts();
        app.load_icons();
        app.load_account();
        app.mem = engine::memory_report(None);
        app.set_edit_font();
        app.apply_mode();
        if !notes.is_empty() {
            app.modals.push(Modal::Msg(notes.join("\n")));
        }
        app
    }

    pub fn start(&mut self, url: Option<String>) {
        let sess = if self.private || !self.set.restore {
            None
        } else {
            match store::load_checked::<Session>(&self.dir, "sesi.json") {
                store::Load::Ok(s) => Some(s),
                store::Load::Recovered(s) => {
                    self.modals.push(Modal::Msg(trf("{} dipulihkan dari salinan terakhir.", &[&"sesi.json"])));
                    Some(s)
                }
                store::Load::Corrupt => {
                    self.modals.push(Modal::Msg(trf("{} rusak dan direset. Salinannya disimpan.", &[&"sesi.json"])));
                    None
                }
                store::Load::Unavailable => None,
                store::Load::Missing => None,
            }
        };
        if let Some(s) = sess {
            for t in &s.tabs {
                let i = self.add_tab(&t.url, &t.title);
                self.tabs[i].pinned = t.pinned;
                self.tabs[i].group = t.group;
            }
            self.groups = s.groups;
            self.active = s.active.min(self.tabs.len().saturating_sub(1));
        }
        if let Some(u) = url {
            self.add_tab(&store::resolve(&u, self.set.engine), "");
            self.active = self.tabs.len() - 1;
        }
        if self.tabs.is_empty() {
            self.add_tab("madify://home", "");
        }
        self.activate(self.active);
        if !self.private && !self.set.welcomed {
            self.intro_start();
        }
        self.sync();
        self.drive();
    }

    fn s(&self, v: i32) -> i32 {
        v * self.dpi / 96
    }
    fn col(&self) -> Colors {
        colors(self.set.accent, self.dark)
    }
    /// Pasang tema gelap/terang sesuai pengaturan atau Windows.
    fn apply_mode(&mut self) {
        self.dark = match self.set.mode {
            1 => true,
            2 => false,
            _ => crate::system_dark(),
        };
        unsafe {
            let brush = CreateSolidBrush(cr(self.col().field));
            let old = std::mem::replace(&mut self.edit_brush, brush);
            EDIT_COLORS.set((cr(self.col().text), cr(self.col().field), self.edit_brush));
            let _ = DeleteObject(old.into());
            engine::LOOK.set((self.dark, self.col().page));
            for v in self.tabs.iter().filter_map(|t| t.view.as_ref()) {
                v.scheme();
            }
            crate::frame_mode(self.hwnd, self.dark, self.col().bar);
            let _ = SetWindowTheme(self.edit, if self.dark { w!("DarkMode_Explorer") } else { w!("Explorer") }, None);
            let _ = InvalidateRect(Some(self.edit), None, true);
        }
    }
    /// Memori seluruh proses, dalam MB.
    fn mem_total(&self) -> u64 {
        self.mem.iter().map(|m| m.1).sum::<u64>() / 1_048_576
    }
    /// Pemakaian memori terhadap batas, 0 sampai 1.
    fn heat(&self) -> f32 {
        let limit = if self.set.mem_limit == 0 { 800 } else { self.set.mem_limit };
        (self.mem_total() as f32 / limit as f32).clamp(0.0, 1.0)
    }
    fn sleepable(&self) -> usize {
        self.tabs.iter().filter(|t| t.can_sleep()).count()
    }
    /// Isi bar tab pada satu titik: 0 = bukan bar tab, 1 = kosong (untuk menggeser jendela),
    /// 2 = tombol perbesar, 3 = tombol lain.
    pub fn strip_at(&self, x: i32, y: i32) -> u8 {
        // Di layar penuh jendela tidak digeser atau diubah ukurannya; semua klik milik aplikasi.
        if self.full() || y >= self.s(if self.set.side_tabs { 48 } else { 40 }) {
            return 0;
        }
        match self.find(x, y) {
            None => 1,
            Some(Hit::Max) => 2,
            Some(_) => 3,
        }
    }
    fn set_edit_font(&self) {
        unsafe {
            SendMessageW(self.edit, WM_SETFONT, Some(WPARAM(self.fonts.bold.0 .0 as usize)), Some(LPARAM(1)));
        }
    }
    fn index(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }
    fn cur(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }
    fn full(&self) -> bool {
        self.page_full || self.user_full
    }
    /// Toolbar disembunyikan: layar penuh tanpa intipan, atau sedang di sambutan.
    fn bar_hidden(&self) -> bool {
        self.intro.is_some() || self.full() && !self.peek
    }
    fn chrome_h(&self) -> i32 {
        if self.bar_hidden() {
            0
        } else {
            self.s(88) - self.lift()
                + if self.set.bookmark_bar && !self.marks.is_empty() { self.s(32) } else { 0 }
                + if self.news.is_some() { self.s(NOTICE) } else { 0 }
        }
    }

    /// Dengan tab vertikal, toolbar naik mengisi tempat bar tab.
    fn lift(&self) -> i32 {
        if self.set.side_tabs {
            self.s(40)
        } else {
            0
        }
    }
    /// Lebar bar tab samping. Di jendela sempit hanya ikonnya.
    fn side_w(&self, w: i32) -> i32 {
        match self.set.side_tabs && !self.bar_hidden() {
            false => 0,
            true if w < self.s(760) => self.s(60),
            true => self.s(224),
        }
    }

    /// Letak jendela dari pemakaian terakhir.
    pub fn saved_place(&mut self) -> Option<Place> {
        self.place = load(&self.dir, "jendela.json");
        self.place
    }
    fn save_place(&mut self) {
        let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        // Selama layar penuh, yang diingat adalah letak sebelumnya.
        match &self.windowed {
            Some((_, w)) => wp = *w,
            None if unsafe { GetWindowPlacement(self.hwnd, &mut wp) }.is_err() => return,
            None => {}
        }
        let show = SHOW_WINDOW_CMD(wp.showCmd as i32);
        let big = show == SW_SHOWMAXIMIZED || show == SW_SHOWMINIMIZED && wp.flags.contains(WPF_RESTORETOMAXIMIZED);
        let r = wp.rcNormalPosition;
        let p = Some(Place(r.left, r.top, r.right, r.bottom, big));
        if p != self.place && Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "jendela.json", &p) {
            self.place = p;
        }
    }

    // ---- tab ----

    fn add_tab(&mut self, url: &str, title: &str) -> usize {
        let internal = url.starts_with("madify://");
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(Tab {
            id,
            page: if internal { Page::from_url(url) } else { Page::Web },
            url: if internal { String::new() } else { url.into() },
            title: if internal {
                String::new()
            } else if title.is_empty() {
                host_of(url).into()
            } else {
                title.into()
            },
            icon: self.icons.get(host_of(url)).cloned(),
            view: None,
            creating: false,
            shown: false,
            err: None,
            loading: false,
            back: false,
            fwd: false,
            audio: false,
            muted: false,
            downloads: 0,
            seen: Instant::now(),
            pip: false,
            burn: None,
            pinned: false,
            group: 0,
            zoom_host: String::new(),
        });
        self.tabs.len() - 1
    }

    fn activate(&mut self, i: usize) {
        if self.tabs.is_empty() {
            return;
        }
        let i = i.min(self.tabs.len() - 1);
        if self.find_open && self.tabs[i].id != self.find_tab {
            self.close_find(false);
        }
        self.cur().seen = Instant::now();
        self.active = i;
        if self.tabs[i].group != 0 {
            if let Some(g) = self.groups.get_mut(self.tabs[i].group as usize - 1) {
                g.collapsed = false;
            }
        }
        self.scroll = 0;
        self.typed = false;
        self.page_full = false;
        self.hide_suggest();
        self.cur().seen = Instant::now();
        self.apply_zoom(i, false);
        self.entered_page();
        self.focus_content();
    }

    fn entered_page(&mut self) {
        if self.find_open && self.cur().page != Page::Web {
            self.close_find(false);
        }
        match self.cur().page {
            Page::Web => self.ensure_view(self.active),
            Page::Memory => self.mem = engine::memory_report(self.env.as_ref()),
            _ => {}
        }
    }

    fn focus_content(&mut self) {
        self.sync();
        match (self.cur().page, &self.tabs[self.active].view) {
            (Page::Web, Some(v)) => v.focus(),
            (Page::Home, _) => self.focus_url(),
            _ => unsafe {
                let _ = SetFocus(Some(self.hwnd));
            },
        }
    }

    fn focus_url(&mut self) {
        unsafe {
            let _ = SetFocus(Some(self.edit));
            SendMessageW(self.edit, 0x00B1 /* EM_SETSEL */, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
    }

    fn ensure_view(&mut self, i: usize) {
        if self.tabs[i].view.is_some() || self.tabs[i].creating {
            return;
        }
        self.tabs[i].creating = true;
        self.tabs[i].loading = true;
        if let Some(env) = &self.env {
            if let Err(e) = engine::create_view(env, self.hwnd, self.tabs[i].id, self.private || self.tabs[i].burn.is_some()) {
                self.view_failed(i, &e);
            }
        } else if !self.env_creating {
            self.env_creating = true;
            if let Err(e) = engine::create_env(&self.dir, &self.dns_url()) {
                self.env_failed(&e);
            }
        }
    }

    /// Tutup mesin web lalu nyalakan lagi, supaya pilihan DNS dipakai. Tab lain dimuat saat dibuka.
    fn restart_engine(&mut self) {
        if self.dl_running() {
            self.modals.push(Modal::Msg(tr("Tunggu unduhan selesai dulu, lalu coba lagi.").into()));
            return;
        }
        for t in &mut self.tabs {
            t.view = None;
            t.creating = false;
            t.shown = false;
            t.loading = false;
            t.audio = false;
        }
        self.ext_pop = None;
        self.ext_synced = false;
        self.page_full = false;
        self.env = None;
        self.env_creating = true;
        if let Err(e) = engine::create_env(&self.dir, &self.dns_url()) {
            self.env_failed(&e);
        }
    }

    // ---- pembaruan ----

    /// Jalankan pekerjaan pembaruan di thread lain; hasilnya datang lewat WM_UPDATE.
    fn update_job(&mut self, f: impl FnOnce() -> Option<update::Msg> + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.upd = Some(rx);
        let hwnd = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            if let Some(m) = f() {
                let _ = tx.send(m);
                let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_UPDATE, WPARAM(0), LPARAM(0)) };
            }
        });
    }

    /// Tanya versi baru sesaat setelah dibuka, lalu tiap enam jam.
    fn ask_update(&mut self) {
        let due = self.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(6 * 3600));
        // Versi Store diperbarui oleh Microsoft Store.
        if self.private || !self.set.updates || !due || self.fetching || crate::store::package().is_some() {
            return;
        }
        self.asked = Some(Instant::now());
        if let Some((api, trusted)) = update::source() {
            self.update_job(move || update::check(&api, &trusted).map(update::Msg::News));
        }
    }

    fn upgrade(&mut self) {
        let (Some(n), false) = (self.news.clone(), self.fetching) else { return };
        if self.dl_running() {
            self.modals.push(Modal::Msg(tr("Tunggu unduhan selesai dulu, lalu coba lagi.").into()));
            return;
        }
        self.fetching = true;
        let dir = std::env::temp_dir().join(format!("Madify-Update-{}-{}", std::process::id(), store::now()));
        self.update_job(move || {
            Some(match update::fetch(&n, &dir) {
                Ok((f, sha)) => update::Msg::Ready(f, sha),
                Err(e) => update::Msg::Failed(e),
            })
        });
    }

    fn update_msg(&mut self) {
        let Some(m) = self.upd.as_ref().and_then(|r| r.try_recv().ok()) else { return };
        let fail = |e: String| Modal::Msg(format!("{}\n\n{e}", tr("Pembaruan gagal. Coba lagi nanti.")));
        match m {
            update::Msg::News(n) => self.news = Some(n),
            update::Msg::Ready(setup, sha) => {
                // Installer menunggu Madify tertutup, mengganti exe ini, lalu membukanya lagi.
                self.fetching = false;
                if !update::verified(&setup, &sha) {
                    let _ = std::fs::remove_file(&setup);
                    self.modals.push(fail("SHA-256".into()));
                    return;
                }
                let r = std::env::current_exe().and_then(|e| std::process::Command::new(setup).arg("--update").arg(e).spawn());
                match r {
                    Ok(_) => self.handle(Ev::ForceQuit),
                    Err(e) => self.modals.push(fail(e.to_string())),
                }
            }
            update::Msg::Failed(e) => {
                self.fetching = false;
                self.modals.push(fail(e));
            }
        }
    }

    fn view_failed(&mut self, i: usize, e: &windows::core::Error) {
        self.tabs[i].creating = false;
        self.tabs[i].loading = false;
        self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Halaman tidak bisa dibuka."))));
    }

    fn env_failed(&mut self, e: &windows::core::Error) {
        self.env_creating = false;
        for t in &mut self.tabs {
            t.creating = false;
            t.loading = false;
        }
        self.modals
            .push(Modal::Msg(format!("{}\n\n{e}", tr("Mesin web (WebView2 Runtime) tidak bisa dijalankan. Pastikan sudah terpasang dan disk tidak penuh."))));
    }

    fn open_new(&mut self, url: &str) {
        self.open_with(url, None);
    }

    fn open_with(&mut self, url: &str, burn: Option<Instant>) {
        let i = self.add_tab(url, "");
        self.tabs[i].burn = burn;
        // Letakkan di sebelah tab aktif, seperti browser lain.
        let t = self.tabs.remove(i);
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        self.tabs.insert(at, t);
        self.activate(at);
    }

    fn navigate(&mut self, url: &str) {
        self.typed = false;
        self.hide_suggest();
        self.scroll = 0;
        if url.to_ascii_lowercase().starts_with("madify://") {
            self.cur().page = Page::from_url(url);
            self.entered_page();
        } else {
            let icon = self.icons.get(host_of(url)).cloned();
            let t = self.cur();
            t.page = Page::Web;
            t.url = url.into();
            t.title = host_of(url).into();
            t.icon = icon;
            t.loading = true;
            t.err = None;
            match &t.view {
                Some(v) => {
                    if !v.go(url) {
                        t.loading = false;
                        self.modals.push(Modal::Msg(format!("{}\n{url}", tr("Alamat tidak valid:"))));
                    }
                }
                None => self.ensure_view(self.active),
            }
        }
        self.focus_content();
    }

    fn open_page(&mut self, p: Page) {
        self.list_q.clear();
        if !self.list_edit.0.is_null() {
            let _ = unsafe { SetWindowTextW(self.list_edit, &HSTRING::from("")) };
        }
        let url = p.info().map_or("madify://home", |x| x.1);
        if let Some(i) = self.tabs.iter().position(|t| t.page == p) {
            self.activate(i);
        } else if self.cur().page == Page::Home && self.cur().view.is_none() && self.cur().burn.is_none() {
            self.navigate(url);
        } else {
            self.open_new(url);
        }
    }

    fn close(&mut self, i: usize, force: bool) {
        if i >= self.tabs.len() {
            return;
        }
        if !force && self.tabs[i].downloads > 0 {
            self.modals.push(Modal::ConfirmClose(self.tabs[i].id));
            return;
        }
        if self.tabs.len() == 1 {
            self.quit();
            return;
        }
        let t = self.tabs.remove(i);
        if t.page == Page::Web && t.burn.is_none() {
            self.closed.push((t.url.clone(), t.title.clone()));
            if self.closed.len() > 25 {
                self.closed.remove(0);
            }
        }
        drop(t);
        if i == self.active {
            self.active = i.min(self.tabs.len().saturating_sub(1));
            self.activate(self.active);
        } else if i < self.active {
            self.active -= 1;
        }
    }

    fn quit(&mut self) {
        if self.tabs.iter().any(|t| t.downloads > 0) {
            self.modals.push(Modal::ConfirmQuit);
        } else {
            self.save_all();
            self.modals.push(Modal::Destroy);
        }
    }

    // ---- penyimpanan ----

    fn store<T: serde::Serialize + ?Sized>(dir: &std::path::Path, warned: &mut bool, modals: &mut Vec<Modal>, name: &str, v: &T) -> bool {
        let ok = store::save(dir, name, v);
        if !ok && !*warned {
            *warned = true;
            modals.push(Modal::Msg(tr("Data Madify gagal disimpan. Periksa ruang kosong di disk.").into()));
        }
        ok
    }
    fn save_settings(&mut self) {
        if !self.private {
            self.settings_dirty = !Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "pengaturan.json", &self.set);
        }
    }
    fn save_marks(&mut self) {
        if !self.private {
            self.marks_dirty = !Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "bookmark.json", &self.marks);
        }
    }
    /// Tata ulang tab: yang disematkan ke kiri, lalu dikelompokkan per warna grup, sisanya mengikuti.
    /// Buang grup kosong dan beri nomor ulang id-nya sesuai urutan kemunculan.
    fn regroup(&mut self) {
        let mut map = [0u8; 256];
        let mut newg: Vec<store::Group> = Vec::new();
        for t in &self.tabs {
            let g = t.group as usize;
            if g != 0 && map[g] == 0 {
                if let Some(info) = self.groups.get(g - 1) {
                    newg.push(info.clone());
                    map[g] = newg.len() as u8;
                }
            }
        }
        for t in &mut self.tabs {
            if t.group != 0 {
                t.group = map[t.group as usize];
            }
        }
        self.groups = newg;
    }

    fn reorder(&mut self) {
        self.regroup();
        let aid = self.tabs[self.active].id;
        let mut order: Vec<usize> = (0..self.tabs.len()).collect();
        order.sort_by_key(|&i| (!self.tabs[i].pinned, self.tabs[i].group));
        if order.iter().enumerate().all(|(n, &i)| n == i) {
            return;
        }
        let mut old: Vec<Option<Tab>> = self.tabs.drain(..).map(Some).collect();
        self.tabs = order.into_iter().map(|i| old[i].take().unwrap()).collect();
        self.active = self.index(aid).unwrap_or(0);
    }

    fn save_all(&mut self) {
        if self.private {
            return;
        }
        self.save_place();
        // Tulis ulang yang tadinya gagal (disk penuh, berkas terkunci) selagi masih ada kesempatan.
        if self.settings_dirty {
            self.save_settings();
        }
        if self.marks_dirty {
            self.save_marks();
        }
        if self.zoom_dirty {
            self.save_zoom();
        }
        if self.history_dirty {
            self.history_dirty = !Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "riwayat.json", &self.history);
        }
        // Tab Bara tidak pernah ditulis ke disk.
        let s = Session {
            tabs: self
                .tabs
                .iter()
                .filter(|t| t.burn.is_none())
                .map(|t| store::SavedTab { url: t.page.info().map_or(t.url.clone(), |p| p.1.into()), title: t.title.clone(), pinned: t.pinned, group: t.group })
                .collect(),
            active: self.tabs[..self.active].iter().filter(|t| t.burn.is_none()).count(),
            groups: self.groups.clone(),
        };
        let raw = serde_json::to_string(&s).unwrap_or_default();
        if raw != self.saved_session && Self::store(&self.dir, &mut self.save_warned, &mut self.modals, "sesi.json", &s) {
            self.saved_session = raw;
        }
    }

    fn load_icons(&mut self) {
        if self.private {
            return;
        }
        let hosts: std::collections::HashSet<String> = self.marks.iter().map(|b| host_of(&b.url).to_string()).collect();
        for h in hosts {
            if !self.icons.contains_key(&h) {
                if let Some(img) = Image::from_file(&store::icon_file(&self.dir, &h)) {
                    self.icons.insert(h, Rc::new(img));
                }
            }
        }
    }

    fn visit(&mut self, i: usize) {
        let t = &self.tabs[i];
        if self.private || t.burn.is_some() || !t.url.starts_with("http") {
            return;
        }
        if self.history.last().is_some_and(|v| v.url == t.url) {
            return;
        }
        self.history.push(Visit { url: t.url.clone(), title: t.title.clone(), time: now() });
        if self.history.len() > HISTORY_MAX {
            let n = self.history.len() - HISTORY_MAX;
            self.history.drain(..n);
        }
        self.history_dirty = true;
    }

    // ---- kejadian ----

    fn handle(&mut self, ev: Ev) {
        let mut paint = true;
        match ev {
            Ev::EnvReady(Ok(env)) => {
                self.env_creating = false;
                self.env = Some(env);
                for i in 0..self.tabs.len() {
                    if std::mem::take(&mut self.tabs[i].creating) {
                        self.ensure_view(i);
                    }
                }
            }
            Ev::EnvReady(Err(e)) => self.env_failed(&e),
            Ev::ViewReady(id, r) => self.view_ready(id, r),
            Ev::EngineDied => {
                if self.env.take().is_some() {
                    self.ext_pop = None;
                    self.ext_synced = false;
                    for t in &mut self.tabs {
                        t.view = None;
                        t.creating = false;
                        t.shown = false;
                        t.loading = false;
                        t.downloads = 0;
                        t.audio = false;
                    }
                    self.page_full = false;
                    let again = self.last_death.is_some_and(|d| d.elapsed() < Duration::from_secs(20));
                    self.last_death = Some(Instant::now());
                    if again {
                        self.cur().page = Page::Home;
                        self.modals.push(Modal::Msg(tr("Mesin web berhenti berulang kali. Tab dikembalikan ke home page.").into()));
                    } else {
                        self.entered_page();
                    }
                }
            }
            Ev::Title(id, t) => {
                if let Some(i) = self.index(id) {
                    let url = self.tabs[i].url.clone();
                    let burn = self.tabs[i].burn.is_some();
                    if let Some(v) = self.history.iter_mut().rev().take(20).find(|v| !burn && v.url == url) {
                        v.title = t.clone();
                        self.history_dirty = true;
                    }
                    self.tabs[i].title = t;
                }
            }
            Ev::Source(id, url, new_doc) => {
                if let Some(i) = self.index(id) {
                    if host_of(&url) != host_of(&self.tabs[i].url) {
                        self.tabs[i].icon = self.icons.get(host_of(&url)).cloned();
                    }
                    self.tabs[i].url = url;
                    self.apply_zoom(i, false);
                    self.apply_shields(i);
                    if let Some(v) = self.tabs[i].view.as_ref() {
                        v.reset_blocked();
                    }
                    if !new_doc {
                        self.visit(i);
                    }
                }
            }
            Ev::Loading(id) => {
                if let Some(i) = self.index(id) {
                    if self.find_open && id == self.find_tab {
                        self.close_find(false);
                    }
                    self.tabs[i].loading = true;
                    self.tabs[i].err = None;
                    self.tabs[i].pip = false;
                }
            }
            Ev::Loaded(engine::POP_ID, ..) => self.ext_loaded(),
            Ev::Loaded(id, ok, code) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].loading = false;
                    self.tabs[i].err = if ok { None } else { engine::why_failed(code) };
                    if ok {
                        self.visit(i);
                    }
                }
            }
            Ev::Nav(id, b, f) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].back = b;
                    self.tabs[i].fwd = f;
                }
            }
            Ev::Favicon(id, img, bytes) => {
                if let Some(i) = self.index(id) {
                    let host = host_of(&self.tabs[i].url).to_string();
                    let img = img.map(Rc::new);
                    if let Some(m) = &img {
                        if self.icons.len() > 200 {
                            self.icons.clear();
                        }
                        self.icons.insert(host.clone(), m.clone());
                    }
                    // Simpan logo situs agar bookmark tetap berlogo setelah Madify dibuka ulang.
                    if !self.private && !bytes.is_empty() {
                        if self.marks.iter().any(|b| host_of(&b.url) == host) {
                            let _ = std::fs::write(store::icon_file(&self.dir, &host), &bytes);
                        }
                        if self.fav_bytes.len() > 60 {
                            self.fav_bytes.clear();
                        }
                        self.fav_bytes.insert(host, bytes);
                    }
                    self.tabs[i].icon = img;
                }
            }
            Ev::Audio(id, on) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].audio = on;
                    self.tabs[i].seen = Instant::now();
                }
            }
            Ev::Download(id, d) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].downloads = (self.tabs[i].downloads + d).max(0);
                }
                self.dl_poll();
            }
            Ev::PageFullscreen(id, on) => {
                if self.tabs[self.active].id == id {
                    self.page_full = on;
                }
            }
            Ev::OpenTab(id, u) => {
                if store::safe_scheme(&u) {
                    // Tautan dari Tab Bara tetap di Tab Bara, dengan sisa waktu yang sama.
                    let burn = self.index(id).and_then(|i| self.tabs[i].burn);
                    self.open_with(&u, burn);
                }
            }
            Ev::CloseTab(engine::POP_ID) => self.ext_pop = None,
            Ev::CloseTab(id) => {
                if let Some(i) = self.index(id) {
                    self.close(i, false);
                }
            }
            Ev::ForceClose(id) => {
                if let Some(i) = self.index(id) {
                    self.close(i, true);
                }
            }
            Ev::CloseOthers(id) => {
                if let Some(i) = self.index(id) {
                    self.activate(i);
                    // Tab yang sedang mengunduh tidak ikut ditutup.
                    self.tabs.retain(|t| t.id == id || t.downloads > 0);
                    self.active = self.index(id).unwrap_or(0);
                }
            }
            Ev::Duplicate(id) => {
                if let Some(i) = self.index(id) {
                    let t = &self.tabs[i];
                    let u = t.page.info().map_or(t.url.clone(), |p| p.1.into());
                    let burn = t.burn;
                    self.open_with(&u, burn);
                }
            }
            Ev::Mute(id) => {
                if let Some(i) = self.index(id) {
                    let t = &mut self.tabs[i];
                    t.muted = !t.muted;
                    if let Some(v) = &t.view {
                        v.mute(t.muted);
                    }
                }
            }
            Ev::GroupMenu(id) => {
                if self.index(id).is_some() {
                    self.modals.push(Modal::GroupMenu(id));
                }
            }
            Ev::Pin(id) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].pinned = !self.tabs[i].pinned;
                    if self.tabs[i].pinned {
                        self.tabs[i].group = 0;
                    }
                    self.reorder();
                    self.save_all();
                }
            }
            Ev::Group(id, g) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].group = if self.tabs[i].group == g { 0 } else { g };
                    if self.tabs[i].group != 0 {
                        self.tabs[i].pinned = false;
                    }
                    self.reorder();
                    self.save_all();
                }
            }
            Ev::NewGroup(id) => {
                if let Some(i) = self.index(id) {
                    let color = (self.groups.len() % 6) as u8 + 1;
                    let name = trf("Grup {}", &[&(self.groups.len() + 1)]);
                    self.groups.push(store::Group { color, name, collapsed: false });
                    self.tabs[i].group = self.groups.len() as u8;
                    self.tabs[i].pinned = false;
                    self.reorder();
                    self.save_all();
                }
            }
            Ev::Recolor(g, c) => {
                if let Some(info) = self.groups.get_mut(g as usize - 1) {
                    info.color = c;
                    self.save_all();
                }
            }
            Ev::Collapse(g) => {
                let collapsing = self.groups.get(g as usize - 1).is_some_and(|i| !i.collapsed);
                if collapsing && self.tabs[self.active].group == g {
                    match (0..self.tabs.len()).find(|&j| self.tabs[j].group != g) {
                        Some(j) => self.activate(j),
                        None => return,
                    }
                }
                if let Some(info) = self.groups.get_mut(g as usize - 1) {
                    info.collapsed = collapsing;
                    self.save_all();
                }
            }
            Ev::RenameGroup(g) => self.open_rename(g),
            Ev::DelBookmark(i) => {
                if i < self.marks.len() {
                    self.marks.remove(i);
                    self.save_marks();
                }
            }
            Ev::DelHistory(i) => {
                let n = self.history.len();
                if i < n {
                    self.history.remove(n - 1 - i);
                    self.history_dirty = true;
                    self.save_all();
                }
            }
            Ev::Wallpaper(w) => {
                self.set.wallpaper = w;
                self.wall = None;
                self.save_settings();
            }
            Ev::PickedImage(p) => self.use_image(p),
            Ev::ClearHistory => {
                self.history.clear();
                self.history_dirty = true;
                self.closed.clear();
                self.scroll = 0;
                self.save_all();
            }
            Ev::ClearData(hist, cookies, cache) => {
                if hist {
                    self.history.clear();
                    self.closed.clear();
                    self.scroll = 0;
                    self.history_dirty = true;
                    self.save_all();
                }
                if cookies || cache {
                    match self.tabs.iter().filter(|t| t.burn.is_none()).find_map(|t| t.view.as_ref()) {
                        Some(v) => v.clear_data(cookies, cache),
                        None if !hist => self.modals.push(Modal::Msg(tr("Buka satu situs dulu, lalu coba lagi. Mesin web sedang tidak menyala.").into())),
                        None => {}
                    }
                }
            }
            Ev::Cleared(ok) => {
                let msg = if ok { tr("Cookie, cache, dan data situs dihapus.") } else { tr("Sebagian data situs gagal dihapus.") };
                self.modals.push(Modal::Msg(msg.into()));
            }
            Ev::Cmd(c) => self.command(c),
            Ev::Go(t) => {
                let u = store::resolve(&t, self.set.engine);
                self.open_new(&u);
            }
            Ev::Size(min) => {
                self.minimized = min;
                self.cur().seen = Instant::now();
                self.hide_suggest();
            }
            Ev::Moved => {
                self.hide_suggest();
                if let Some(v) = &self.cur().view {
                    v.moved();
                }
                paint = false;
            }
            Ev::Dpi(d) => {
                self.dpi = d as i32;
                self.fonts = Fonts::new(self.dpi);
                self.set_edit_font();
            }
            Ev::Focus => {
                // Pengguna mungkin baru kembali dari pengaturan Windows.
                self.is_default = crate::shell::is_default();
                if self.cur().page == Page::Web && !self.minimized {
                    if let Some(v) = &self.cur().view {
                        v.focus();
                    }
                }
                paint = false;
            }
            Ev::SaveQuit => {
                self.save_warned = true;
                self.save_all();
                paint = false;
            }
            Ev::Tick => {
                self.ask_update();
                self.refresh_exts();
                paint = self.tick();
            }
            Ev::Update => self.update_msg(),
            Ev::SceneReady => {
                if let Some((key, w, h, px)) = self.painting.take().and_then(|r| r.try_recv().ok()) {
                    let dc = unsafe { GetDC(Some(self.hwnd)) };
                    self.wall = Some((key, Surface::from_pixels(dc, &px, w, h)));
                    unsafe { ReleaseDC(Some(self.hwnd), dc) };
                }
            }
            Ev::MouseDown(x, y, b) => self.mouse_down(x, y, b),
            Ev::MouseUp(x, y) => self.mouse_up(x, y),
            Ev::MouseMove(x, y, left) => paint = self.mouse_move(x, y, left),
            Ev::MouseLeave => paint = self.hover.take().is_some(),
            Ev::Pip(id, on, off) => {
                if let Some(i) = self.index(id) {
                    self.tabs[i].pip = on;
                }
                if !on && !off {
                    self.modals.push(Modal::Msg(tr("Tidak ada video yang bisa dipindah di halaman ini. Putar videonya dulu, lalu coba lagi.").into()));
                }
            }
            Ev::Import(f) => self.import(&f),
            Ev::ExportMarks(f) => match std::fs::write(&f, netscape_bookmarks(&self.marks)) {
                Ok(_) => self.modals.push(Modal::Msg(tr("Bookmark diekspor.").into())),
                Err(e) => self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Ekspor gagal.")))),
            },
            Ev::EditMark(i) => self.open_edit_mark(i),
            Ev::Ext(e) => self.ext_event(e),
            Ev::ExtMsg => self.ext_msg(),
            Ev::Wheel(d) if self.over_side() => self.side_scroll -= d * self.s(74) / 120,
            Ev::Wheel(d) => self.scroll = (self.scroll - d * self.s(90) / 120).clamp(0, self.scroll_max),
            Ev::UrlTyped => {
                self.typed = true;
                self.sugg = suggest(&self.edit_text(), &self.marks, &self.history, 7);
                self.sugg_sel = -1;
                self.show_suggest();
                paint = false;
            }
            Ev::UrlEnter => {
                let t = self.edit_text();
                if !t.trim().is_empty() && !self.typed_dns(&t) {
                    let u = store::resolve(&t, self.set.engine);
                    self.navigate(&u);
                }
            }
            Ev::UrlEsc => {
                if self.sugg.is_empty() {
                    self.typed = false;
                    self.shown_url.1 = "\0".into();
                    self.sync();
                    if self.cur().page != Page::Home {
                        self.focus_content();
                    }
                }
                self.hide_suggest();
            }
            Ev::UrlArrow(d) => {
                if !self.sugg.is_empty() {
                    let n = self.sugg.len() as i32;
                    self.sugg_sel = if self.sugg_sel < 0 && d < 0 { n - 1 } else { (self.sugg_sel + d).rem_euclid(n) };
                    let u = self.sugg[self.sugg_sel as usize].url.clone();
                    self.set_edit(&u);
                    unsafe {
                        SendMessageW(self.edit, 0x00B1, Some(WPARAM(u.len())), Some(LPARAM(u.len() as isize)));
                        let _ = InvalidateRect(Some(self.popup), None, false);
                    }
                }
                paint = false;
            }
            Ev::UrlBlur => self.hide_suggest(),
            Ev::SuggestClick(y) => {
                let i = (y / self.s(40)).max(0) as usize;
                if let Some(b) = self.sugg.get(i) {
                    let u = b.url.clone();
                    self.navigate(&u);
                }
            }
            Ev::DlNew(id, op) => {
                self.dl_new(id, op);
                // Tautan unduhan bukan halaman: alamat kembali ke halaman yang sedang tampil.
                if let Some(i) = self.index(id) {
                    let src = self.tabs[i].view.as_ref().map(|v| v.source()).unwrap_or_default();
                    if src.starts_with("http") || src.starts_with("file") {
                        self.tabs[i].url = src;
                    } else {
                        self.tabs[i].page = Page::Downloads;
                    }
                }
            }
            Ev::DlTick => {
                self.dl_poll();
                paint = !self.minimized;
            }
            Ev::LoginDone => self.login_done(),
            Ev::Dom(id) => {
                if let Some(v) = self.index(id).and_then(|i| self.tabs[i].view.as_ref()) {
                    v.paper(0xffffff);
                }
                paint = false;
            }
            Ev::Peek => {
                let mut p = POINT::default();
                let mut r = RECT::default();
                unsafe {
                    let _ = GetCursorPos(&mut p);
                    let _ = ScreenToClient(self.hwnd, &mut p);
                    let _ = GetClientRect(self.hwnd, &mut r);
                }
                let typing = unsafe { GetFocus() } == self.edit;
                let inside = p.x >= 0 && p.x < r.right;
                let want = inside && p.y >= 0 && (p.y <= 1 || self.peek && p.y < self.chrome_h() + self.s(24)) || self.peek && (typing || self.pop.is_some());
                paint = want != self.peek;
                self.peek = want;
            }
            Ev::Key(k) => match VIRTUAL_KEY(k) {
                VK_RETURN | VK_RIGHT => self.intro_go(0),
                VK_LEFT => self.intro_go(1),
                _ => paint = false,
            },
            Ev::Anim => self.step(),
            Ev::Theme => {
                paint = self.set.mode == 0 && crate::system_dark() != self.dark;
                if paint {
                    self.apply_mode();
                }
            }
            Ev::Douse => {
                let mut n = 0;
                for t in self.tabs.iter_mut().filter(|t| t.can_sleep()) {
                    if let Some(v) = &mut t.view {
                        v.suspend();
                        n += 1;
                    }
                }
                self.doused = Some((self.mem_total(), if n == 0 { Some(0) } else { None }, Instant::now()));
            }
            Ev::Section(i) => {
                self.section = i;
                self.open_page(Page::Settings);
            }
            Ev::Refuel(id) => {
                let end = self.fuse();
                if let Some(i) = self.index(id) {
                    self.tabs[i].burn = Some(end);
                }
            }
            Ev::PickImage => self.modals.push(Modal::PickImage),
            Ev::ForceQuit => {
                self.save_all();
                self.modals.push(Modal::Destroy);
            }
            Ev::PopMove(x, y) => {
                self.pop_move(x, y);
                paint = false;
            }
            Ev::PopClick(x, y) => self.pop_click(x, y),
            Ev::PopKey(k) => {
                self.pop_key(k);
                paint = false;
            }
            Ev::DlgKey(k) => {
                self.dlg_key(k);
                paint = false;
            }
            Ev::Find(tab, count, index, exact) => {
                self.find_event(tab, count, index, exact);
                paint = false;
            }
            Ev::FindTyped => {
                self.find_typed();
                paint = false;
            }
            Ev::FindKey(k) => {
                self.find_key(k);
                paint = false;
            }
            Ev::FindClick(x, y) => {
                self.find_click(x, y);
                paint = false;
            }
            Ev::ZoomWheel(d) => {
                if self.cur().page == Page::Web {
                    self.zoom_by(self.active, d as f64 * 0.1);
                }
                paint = false;
            }
            Ev::SwitchTyped => {
                self.switch_typed();
                paint = false;
            }
            Ev::SwitchKey(k) => {
                self.switch_key(k);
                paint = false;
            }
            Ev::BadgeEnd => {
                self.badge = None;
                unsafe {
                    let _ = ShowWindow(self.toast, SW_HIDE);
                    let _ = KillTimer(Some(self.hwnd), 5);
                }
                paint = false;
            }
            Ev::ListTyped => {
                self.list_typed();
                paint = false;
            }
            Ev::ListEsc => {
                self.list_clear();
                paint = true;
            }
            Ev::PopBlur => {
                // Abaikan kabar basi bila menu lain sudah terbuka lagi.
                if unsafe { GetForegroundWindow() } != self.menu {
                    self.close_pop();
                }
                paint = false;
            }
        }
        self.sync();
        self.drive();
        if paint {
            let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
        }
    }

    /// Nyalakan atau matikan timer animasi sesuai kebutuhan.
    fn drive(&mut self) {
        self.side_timers();
        let ms = match self.moving() {
            false => 0,
            true if self.easing() => 15,
            true => 33, // hanya lingkaran muat: cukup 30 gambar per detik
        };
        if ms != self.anim_ms {
            self.anim_ms = ms;
            unsafe {
                if ms == 0 {
                    let _ = KillTimer(Some(self.hwnd), 2);
                } else {
                    SetTimer(Some(self.hwnd), 2, ms, None);
                }
            }
        }
    }

    /// Timer yang hidup hanya bila perlu: unduhan (3) dan intipan layar penuh (4).
    fn side_timers(&mut self) {
        let want = (self.dl_running(), self.user_full);
        for (id, ms, on, was) in [(3, 250, want.0, self.timers.0), (4, 120, want.1, self.timers.1)] {
            unsafe {
                if on && !was {
                    SetTimer(Some(self.hwnd), id, ms, None);
                } else if was && !on {
                    let _ = KillTimer(Some(self.hwnd), id);
                }
            }
        }
        self.timers = want;
    }

    fn fuse(&self) -> Instant {
        Instant::now() + Duration::from_secs(self.set.burn_min * 60)
    }

    fn view_ready(&mut self, id: u64, r: windows::core::Result<ICoreWebView2Controller>) {
        let i = self.index(id);
        let ctl = match r {
            Ok(c) if id == engine::POP_ID => return self.ext_view(c),
            Ok(c) => c,
            Err(e) => {
                if let Some(i) = i {
                    self.view_failed(i, &e);
                }
                return;
            }
        };
        let (Some(i), Some(env)) = (i, &self.env) else {
            let _ = unsafe { ctl.Close() }; // tab sudah ditutup saat mesin masih disiapkan
            return;
        };
        match View::new(ctl, env, id) {
            Ok(mut v) => {
                v.bounds(self.content);
                v.show(false);
                let t = &mut self.tabs[i];
                v.mute(t.muted);
                let normal = t.burn.is_none();
                let url = t.url.clone();
                t.creating = false;
                t.shown = false;
                t.view = Some(v);
                // Ekstensi disiapkan sebelum halaman pertama dimuat.
                if normal && !std::mem::replace(&mut self.ext_synced, true) {
                    self.sync_exts();
                }
                self.apply_zoom(i, true);
                self.apply_shields(i);
                let t = &mut self.tabs[i];
                if let Some(v) = &t.view {
                    v.go(&url);
                }
                if i == self.active && t.page == Page::Web && unsafe { GetFocus() } != self.edit {
                    self.focus_content();
                }
            }
            Err(e) => self.view_failed(i, &e),
        }
    }

    fn command(&mut self, c: Cmd) {
        if c == Cmd::Reload && self.cur().err.is_some() {
            let u = self.cur().url.clone();
            self.navigate(&u);
            return;
        }
        if self.intro.is_some() && !matches!(c, Cmd::Quit | Cmd::Fullscreen | Cmd::Unfull) {
            return;
        }
        let n = self.tabs.len();
        match c {
            Cmd::NewTab => {
                let i = self.add_tab("madify://home", "");
                self.activate(i);
            }
            Cmd::Burn => {
                let i = self.add_tab("madify://home", "");
                self.tabs[i].burn = Some(self.fuse());
                self.activate(i);
            }
            Cmd::CloseTab => self.close(self.active, false),
            Cmd::Reopen => {
                if let Some((u, _)) = self.closed.pop() {
                    self.open_new(&u);
                }
            }
            Cmd::NextTab => self.activate((self.active + 1) % n.max(1)),
            Cmd::PrevTab => self.activate((self.active + n.max(1) - 1) % n.max(1)),
            Cmd::TabN(8) => self.activate(n.saturating_sub(1)),
            Cmd::TabN(i) => {
                if i < n {
                    self.activate(i);
                }
            }
            Cmd::FocusUrl => {
                if self.user_full {
                    self.user_full = false;
                    self.sync();
                }
                self.focus_url();
            }
            Cmd::Reload => {
                let t = self.cur();
                match (t.page, &t.view) {
                    (Page::Web, Some(v)) if t.loading => v.stop(),
                    (Page::Web, Some(v)) => v.reload(),
                    _ => self.entered_page(),
                }
            }
            Cmd::Back => {
                let t = self.cur();
                if t.page == Page::Web {
                    match &t.view {
                        Some(v) if t.back => v.back(),
                        _ => {
                            t.page = Page::Home;
                            self.focus_content();
                        }
                    }
                } else if t.page != Page::Home {
                    t.page = Page::Home;
                    self.focus_content();
                }
            }
            Cmd::Forward => {
                let t = self.cur();
                if t.page != Page::Web && !t.url.is_empty() {
                    t.page = Page::Web;
                    self.entered_page();
                    self.focus_content();
                } else if let Some(v) = &t.view {
                    v.forward();
                }
            }
            Cmd::Home => {
                self.cur().page = Page::Home;
                self.typed = false;
                self.focus_content();
            }
            Cmd::Star => {
                let t = &self.tabs[self.active];
                if t.page == Page::Web && !self.private {
                    let b = Bookmark { url: t.url.clone(), title: t.label().into() };
                    match self.marks.iter().position(|m| m.url == b.url) {
                        Some(i) => {
                            self.marks.remove(i);
                        }
                        None => {
                            if let Some(bytes) = self.fav_bytes.get(host_of(&b.url)) {
                                let _ = std::fs::write(store::icon_file(&self.dir, host_of(&b.url)), bytes);
                            }
                            self.marks.push(b);
                        }
                    }
                    self.save_marks();
                }
            }
            Cmd::History => self.open_page(Page::History),
            Cmd::Bookmarks => self.open_page(Page::Bookmarks),
            Cmd::Settings => self.open_page(Page::Settings),
            Cmd::Memory => self.open_page(Page::Memory),
            Cmd::Downloads => self.open_page(Page::Downloads),
            Cmd::Extensions => self.open_page(Page::Extensions),
            Cmd::SideTabs => {
                self.set.side_tabs = !self.set.side_tabs;
                self.save_settings();
            }
            Cmd::Pip | Cmd::Reader | Cmd::Print | Cmd::DevTools => {
                let dark = self.dark;
                let t = self.cur();
                match (t.page, &t.view) {
                    (Page::Web, Some(v)) => match c {
                        Cmd::Pip => v.pip(t.id),
                        Cmd::Reader => v.reader(dark),
                        Cmd::Print => v.print(),
                        _ => v.open_devtools(),
                    },
                    _ => self.modals.push(Modal::Msg(tr("Buka halaman web dulu untuk memakai fitur ini.").into())),
                }
            }
            Cmd::ZoomIn | Cmd::ZoomOut | Cmd::ZoomReset => {
                if self.cur().page == Page::Web && self.cur().view.is_some() {
                    let step = match c {
                        Cmd::ZoomIn => 0.1,
                        Cmd::ZoomOut => -0.1,
                        _ => 0.0,
                    };
                    self.zoom_by(self.active, step);
                } else {
                    self.modals.push(Modal::Msg(tr("Buka halaman web dulu untuk memakai fitur ini.").into()));
                }
            }
            Cmd::Private => self.modals.push(Modal::Private),
            Cmd::Switcher => self.modals.push(Modal::Switcher),
            Cmd::Find => {
                if self.cur().page == Page::Web && self.cur().view.is_some() {
                    self.open_find();
                }
            }
            Cmd::FindNext | Cmd::FindPrev => {
                if self.find_open {
                    self.find_next(c == Cmd::FindPrev);
                } else if self.cur().page == Page::Web && self.cur().view.is_some() {
                    self.open_find();
                }
            }
            Cmd::ToggleBar => {
                self.set.bookmark_bar = !self.set.bookmark_bar;
                self.save_settings();
            }
            Cmd::Fullscreen => {
                if self.page_full {
                    return;
                }
                self.set_full(!self.user_full);
            }
            Cmd::Unfull => self.set_full(false),
            Cmd::Quit => self.quit(),
        }
    }

    /// Masuk atau keluar layar penuh. Fokus dipindah dari kotak alamat yang ikut tersembunyi,
    /// supaya F11 dan Esc tetap terbaca.
    fn set_full(&mut self, on: bool) {
        self.user_full = on;
        self.peek = false;
        self.sync();
        match (&self.tabs[self.active].view, self.tabs[self.active].page) {
            (Some(v), Page::Web) => v.focus(),
            _ => {
                let _ = unsafe { SetFocus(Some(self.hwnd)) };
            }
        }
    }

    /// Penghemat memori: tidurkan tab yang tidak dilihat dan tidak bersuara.
    fn tick(&mut self) -> bool {
        self.save_all();
        let mut changed = self.burn_out();
        if !self.minimized {
            let before = self.mem_total();
            self.mem = engine::memory_report(self.env.as_ref());
            changed |= before != self.mem_total();
        }
        // Lava berubah hanya bila bergeser jelas, supaya wallpaper tidak dilukis bolak-balik.
        let level = self.heat() * 4.0;
        if (level - self.lava as f32).abs() > 0.65 {
            self.lava = level.round() as i32;
        }
        let total = self.mem_total();
        if let Some((before, saved, at)) = &mut self.doused {
            if saved.is_none() && at.elapsed() > Duration::from_millis(2500) {
                *saved = Some(before.saturating_sub(total));
                changed = true;
            } else if at.elapsed() > Duration::from_secs(12) {
                self.doused = None;
                changed = true;
            }
        }
        let over = self.set.mem_limit > 0 && total > self.set.mem_limit;
        let sleep_secs = if over { self.set.sleep_secs.min(5) } else { self.set.sleep_secs };
        let (sleep, drop_after) = (Duration::from_secs(sleep_secs), Duration::from_secs(self.set.discard_min * 60));
        for (i, t) in self.tabs.iter_mut().enumerate() {
            if t.shown || t.audio || t.pip || t.downloads > 0 || t.loading {
                t.seen = Instant::now();
                continue;
            }
            let idle = t.seen.elapsed();
            let Some(v) = &mut t.view else { continue };
            if !v.suspended && idle >= sleep {
                v.suspend();
                changed = true;
            }
            if self.set.discard_min > 0 && idle >= drop_after && i != self.active {
                t.view = None;
                t.back = false;
                t.fwd = false;
                changed = true;
            }
        }
        if self.intro.is_none() && self.tabs[self.active].page != Page::Home || self.minimized {
            self.wall = None; // bitmap wallpaper hanya disimpan selama home page dipakai
        }
        if self.intro.is_none() && self.tabs[self.active].page != Page::Settings || self.minimized {
            self.thumbs.clear();
            self.own_thumb = None;
        }
        let m = unsafe { GetLocalTime() }.wMinute;
        if m != std::mem::replace(&mut self.minute, m) && self.tabs[self.active].page == Page::Home {
            changed = true;
        }
        changed
    }

    /// Tutup Tab Bara yang waktunya habis. Tab yang sedang mengunduh menunggu unduhannya selesai.
    fn burn_out(&mut self) -> bool {
        while let Some(i) = self.tabs.iter().position(|t| t.downloads == 0 && t.burn.is_some_and(|b| b <= Instant::now())) {
            if self.tabs.len() == 1 {
                self.add_tab("madify://home", "");
            }
            self.close(i, true);
        }
        self.tabs.iter().any(|t| t.burn.is_some()) && !self.minimized
    }

    /// Kursor sedang di atas bar tab samping.
    fn over_side(&self) -> bool {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
            let _ = ScreenToClient(self.hwnd, &mut p);
        }
        p.x >= 0 && p.x < self.content.left && p.y >= self.content.top
    }

    fn import(&mut self, file: &std::path::Path) {
        let Some(new) = std::fs::read(file).ok().and_then(|b| crate::shell::read(&b)) else {
            self.modals.push(Modal::Msg(tr("Bookmark di browser itu tidak bisa dibaca.").into()));
            return;
        };
        let mut have: std::collections::HashSet<String> = self.marks.iter().map(|m| m.url.clone()).collect();
        let before = self.marks.len();
        self.marks.extend(new.into_iter().filter(|b| have.insert(b.url.clone())));
        self.save_marks();
        self.modals.push(Modal::Msg(trf("{} bookmark ditambahkan. Yang sudah ada tidak digandakan.", &[&(self.marks.len() - before)])));
    }

    fn use_image(&mut self, src: PathBuf) {
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("jpg").to_ascii_lowercase();
        if Image::from_file(&src).is_none() {
            self.modals.push(Modal::Msg(tr("Gambar itu tidak bisa dibaca. Pakai berkas JPG, PNG, atau BMP.").into()));
            return;
        }
        // Disalin supaya wallpaper tetap ada walau gambar aslinya dipindah.
        let name = format!("wallpaper-{}.{ext}", now());
        match std::fs::copy(&src, self.dir.join(&name)) {
            Ok(_) => {
                let old = self.set.wallpaper.strip_prefix("file:").map(|n| self.dir.join(n));
                self.set.wallpaper = format!("file:{name}");
                self.wall = None;
                self.save_settings();
                if let (Some(old), false) = (old, self.private) {
                    let _ = std::fs::remove_file(old);
                }
            }
            Err(e) => {
                let _ = std::fs::remove_file(self.dir.join(&name));
                self.modals.push(Modal::Msg(format!("{}\n\n{e}", tr("Wallpaper gagal disimpan."))));
            }
        }
    }

    // ---- pencarian di halaman ----

    fn open_find(&mut self) {
        if self.find_edit.0.is_null() {
            let inst = HINSTANCE(unsafe { GetWindowLongPtrW(self.find_hwnd, GWLP_HINSTANCE) } as *mut _);
            let Ok(e) = (unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("EDIT"),
                    None,
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                    0,
                    0,
                    10,
                    10,
                    Some(self.find_hwnd),
                    Some(HMENU(2 as _)),
                    Some(inst),
                    None,
                )
            }) else {
                return;
            };
            self.find_edit = e;
            unsafe {
                let _ = SendMessageW(e, WM_SETFONT, Some(WPARAM(self.fonts.ui.0 .0 as usize)), Some(LPARAM(1)));
            }
            crate::input::attach(e, crate::input::Role::Find);
        }
        self.find_open = true;
        self.find_tab = self.cur().id;
        self.find_term.clear();
        self.find_count = 0;
        self.find_index = 0;
        self.find_exact = true;
        self.find_bad = false;
        unsafe {
            let _ = SetWindowTextW(self.find_edit, &HSTRING::from(""));
            self.sync();
            let _ = SetForegroundWindow(self.find_hwnd);
            let _ = SetFocus(Some(self.find_edit));
            let _ = SendMessageW(self.find_edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
        self.repaint_find();
    }

    fn close_find(&mut self, refocus: bool) {
        if !self.find_open {
            return;
        }
        if let Some(v) = self.cur().view.as_ref() {
            v.find_stop();
        }
        self.find_open = false;
        self.find_term.clear();
        self.find_count = 0;
        self.find_index = 0;
        self.find_bad = false;
        let _ = unsafe { ShowWindow(self.find_hwnd, SW_HIDE) };
        if refocus {
            self.focus_content();
        }
        self.sync();
    }

    fn repaint_find(&self) {
        let _ = unsafe { InvalidateRect(Some(self.find_hwnd), None, false) };
    }

    fn find_event(&mut self, tab: u64, count: i32, index: i32, exact: bool) {
        if !self.find_open || tab != self.find_tab {
            return;
        }
        self.find_bad = count < 0;
        self.find_count = count.max(0);
        self.find_index = index.max(0);
        self.find_exact = exact;
        self.repaint_find();
    }

    fn find_typed(&mut self) {
        if !self.find_open {
            return;
        }
        let t = win_text(self.find_edit);
        if t.is_empty() {
            if let Some(v) = self.cur().view.as_ref() {
                v.find_stop();
            }
            self.find_term.clear();
            self.find_count = 0;
            self.find_index = 0;
            self.find_bad = false;
            self.repaint_find();
            return;
        }
        self.find_term = t.clone();
        let tab = self.find_tab;
        if let Some(v) = self.cur().view.as_ref() {
            v.find_start(tab, &t);
        }
    }

    fn find_next(&mut self, back: bool) {
        if !self.find_open {
            return;
        }
        let t = win_text(self.find_edit);
        if t.is_empty() {
            return;
        }
        let baru = t != self.find_term;
        self.find_term = t.clone();
        let tab = self.find_tab;
        if let Some(v) = self.cur().view.as_ref() {
            if baru {
                v.find_start(tab, &t);
            } else {
                v.find_next(tab, &t, back);
            }
        }
    }

    fn find_key(&mut self, vk: u16) {
        match VIRTUAL_KEY(vk) {
            VK_ESCAPE => self.close_find(true),
            VK_RETURN | VK_F3 => {
                let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                self.find_next(shift);
            }
            _ => {}
        }
    }

    fn find_click(&mut self, x: i32, y: i32) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.find_hwnd, &mut r) };
        let inside = |hr: &RECT| x >= hr.left && x < hr.right && y >= hr.top && y < hr.bottom;
        match self.find_hits(r.right, r.bottom).iter().find(|(hr, _)| inside(hr)).map(|(_, i)| *i) {
            Some(0) => self.find_next(true),
            Some(1) => self.find_next(false),
            Some(2) => self.close_find(true),
            _ => {}
        }
    }

    // ---- zoom per situs ----

    /// Terapkan zoom tersimpan untuk situs tab ini, bila host-nya berganti.
    fn apply_zoom(&mut self, i: usize, force: bool) {
        let Some(t) = self.tabs.get(i) else { return };
        let key = store::site_key(&t.url).unwrap_or_default();
        if !force && t.zoom_host == key {
            return;
        }
        let z = self.zoom.get(&key).copied().unwrap_or(1.0);
        self.tabs[i].zoom_host = key;
        if let Some(v) = self.tabs[i].view.as_ref() {
            v.set_zoom(z);
        }
    }

    fn save_zoom(&mut self) {
        let pairs: Vec<(String, f64)> = self.zoom.iter().map(|(k, v)| (k.clone(), *v)).collect();
        self.zoom_dirty = !store::save(&self.dir, "zoom.json", &pairs);
    }

    /// Geser zoom tab aktif. Tab Bara dan jendela privat hanya mengubah tampilan, tidak disimpan.
    fn zoom_by(&mut self, i: usize, step: f64) {
        let Some(t) = self.tabs.get(i) else { return };
        let Some(v) = t.view.as_ref() else { return };
        let z = zoom_target(v.zoom_now(), step);
        v.set_zoom(z);
        let keep = !self.private && t.burn.is_none();
        let host = store::site_key(&t.url);
        if let (true, Some(h)) = (keep, host) {
            zoom_map_set(&mut self.zoom, &h, z);
            self.save_zoom();
        }
        self.show_badge(z);
    }

    fn show_badge(&mut self, z: f64) {
        self.badge = Some(z);
        let (w, h) = (self.s(110), self.s(48));
        let mut p = POINT { x: self.content.left + (self.content.right - self.content.left - w) / 2, y: self.content.top + self.s(16) };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut p);
            let _ = SetWindowPos(self.toast, Some(HWND_TOPMOST), p.x, p.y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let _ = InvalidateRect(Some(self.toast), None, false);
            SetTimer(Some(self.hwnd), 5, 900, None);
        }
    }

    // ---- shields per situs ----

    fn shields_on(&self, url: &str) -> bool {
        self.set.adblock && !store::shields_allowed(&self.set.shields_off, url)
    }

    /// Samakan keadaan shields dan skrip kosmetik satu tab dengan pengaturannya.
    fn apply_shields(&mut self, i: usize) {
        let Some(t) = self.tabs.get(i) else { return };
        let on = self.shields_on(&t.url);
        if let Some(v) = &t.view {
            v.set_shields(on);
            v.set_allow(&self.set.shields_off);
        }
    }

    /// Nyalakan atau matikan shields untuk situs tab aktif, lalu muat ulang halamannya.
    fn toggle_shields(&mut self) {
        let Some(t) = self.tabs.get(self.active) else { return };
        if t.page != Page::Web {
            return;
        }
        if t.burn.is_some() {
            self.modals.push(Modal::Msg(tr("Tab Bara tidak menyimpan pengaturan shields.").into()));
            return;
        }
        let Some(key) = store::site_key(&t.url) else { return };
        let on = self.shields_on(&t.url);
        let at = self.set.shields_off.iter().position(|h| h == &key);
        match (on, at) {
            (true, None) => self.set.shields_off.push(key.clone()),
            (false, Some(n)) => {
                self.set.shields_off.remove(n);
            }
            _ => {}
        }
        for i in 0..self.tabs.len() {
            if store::site_key(&self.tabs[i].url).as_deref() == Some(key.as_str()) {
                self.apply_shields(i);
            }
        }
        if let Some(v) = self.tabs[self.active].view.as_ref() {
            v.reload();
        }
        self.save_settings();
    }

    fn switch_rows(&self) -> Vec<SwitchRow> {
        let mut v: Vec<SwitchRow> = Vec::new();
        for t in &self.tabs {
            v.push(SwitchRow {
                kind: 0,
                group: "Tab",
                title: t.label().to_string(),
                sub: t.address().to_string(),
                glyph: "\u{E7C4}",
                act: SwitchAct::Tab(t.id),
            });
        }
        for (u, t) in self.closed.iter().rev().take(10) {
            v.push(SwitchRow {
                kind: 1,
                group: "Tab ditutup",
                title: if t.is_empty() { host_of(u).to_string() } else { t.clone() },
                sub: u.clone(),
                glyph: "\u{E8BB}",
                act: SwitchAct::Url(u.clone()),
            });
        }
        let mut seen = std::collections::HashSet::new();
        for h in self.history.iter().rev() {
            if seen.insert(h.url.clone()) && seen.len() <= 20 {
                v.push(SwitchRow {
                    kind: 2,
                    group: "Riwayat",
                    title: h.title.clone(),
                    sub: h.url.clone(),
                    glyph: "\u{E81C}",
                    act: SwitchAct::Url(h.url.clone()),
                });
            }
        }
        for m in self.marks.iter().take(50) {
            v.push(SwitchRow { kind: 3, group: "Bookmark", title: m.title.clone(), sub: m.url.clone(), glyph: "\u{E734}", act: SwitchAct::Url(m.url.clone()) });
        }
        let mut cmds: Vec<(&'static str, Cmd)> = SHORTCUTS.iter().map(|s| (s.label, s.cmd)).collect();
        for (l, c) in [
            ("Pengaturan", Cmd::Settings),
            ("Pemakaian memori", Cmd::Memory),
            ("Ekstensi", Cmd::Extensions),
            ("Unduhan", Cmd::Downloads),
            ("Riwayat", Cmd::History),
            ("Bookmark", Cmd::Bookmarks),
        ] {
            if !cmds.iter().any(|(_, x)| *x == c) {
                cmds.push((l, c));
            }
        }
        for (l, c) in cmds {
            v.push(SwitchRow { kind: 4, group: "Perintah", title: tr(l).to_string(), sub: String::new(), glyph: "\u{E756}", act: SwitchAct::Cmd(c) });
        }
        v
    }

    // ---- tata letak ----

    /// Samakan jendela anak (kotak alamat, halaman web) dengan state.
    fn sync(&mut self) {
        self.apply_fullscreen();
        FULL.set(self.user_full);
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        let top = self.chrome_h();
        let side = self.side_w(r.right);
        let content = rect(side, top, r.right - side, (r.bottom - top).max(0));
        let resized = content != self.content && !self.minimized;
        if resized {
            self.content = content;
        }
        let (active, min, intro) = (self.active, self.minimized, self.intro.is_some());
        for (i, t) in self.tabs.iter_mut().enumerate() {
            let on = i == active && t.page == Page::Web && !min && !intro && t.err.is_none();
            let Some(v) = &mut t.view else { continue };
            if on && (resized || !t.shown) {
                v.bounds(self.content);
            }
            if on != t.shown {
                v.show(on);
                t.shown = on;
                t.seen = Instant::now();
            }
        }
        let o = self.omni_rect(r.right);
        let h = self.s(19);
        let (x, w) = (o.left + self.s(34), o.right - o.left - self.s(100) - self.offer_w);
        unsafe {
            let _ = SetWindowPos(self.edit, None, x, o.top + (o.bottom - o.top - h) / 2, w.max(0), h, SWP_NOZORDER | SWP_NOACTIVATE);
            let want = !self.bar_hidden();
            if IsWindowVisible(self.edit).as_bool() != want && !min {
                let _ = ShowWindow(self.edit, if want { SW_SHOWNA } else { SW_HIDE });
            }
        }
        if self.find_open {
            if min || self.cur().page != Page::Web {
                let _ = unsafe { ShowWindow(self.find_hwnd, SW_HIDE) };
            } else {
                let (fw, fh) = (self.s(320), self.s(44));
                let mut p = POINT { x: self.content.right - fw - self.s(12), y: self.content.top + self.s(10) };
                unsafe {
                    let _ = ClientToScreen(self.hwnd, &mut p);
                    let _ = SetWindowPos(self.find_hwnd, Some(HWND_TOP), p.x, p.y, fw, fh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    let _ = SetWindowPos(
                        self.find_edit,
                        None,
                        self.s(38),
                        self.s(12),
                        (fw - self.s(38) - self.s(104)).max(0),
                        self.s(20),
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    let _ = ShowWindow(self.find_edit, SW_SHOWNA);
                }
            }
        }
        if matches!(self.cur().page, Page::History | Page::Bookmarks) && !min {
            if self.list_edit.0.is_null() {
                let inst = HINSTANCE(unsafe { GetWindowLongPtrW(self.hwnd, GWLP_HINSTANCE) } as *mut _);
                if let Ok(e) = unsafe {
                    CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        w!("EDIT"),
                        None,
                        WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                        0,
                        0,
                        10,
                        10,
                        Some(self.hwnd),
                        Some(HMENU(4 as _)),
                        Some(inst),
                        None,
                    )
                } {
                    self.list_edit = e;
                    unsafe {
                        let _ = SendMessageW(e, WM_SETFONT, Some(WPARAM(self.fonts.ui.0 .0 as usize)), Some(LPARAM(1)));
                    }
                    crate::input::attach(e, crate::input::Role::ListEdit);
                }
            }
            let w = self.s(860).min(self.content.right - self.s(40));
            let x = (self.content.right - w) / 2;
            unsafe {
                let _ =
                    SetWindowPos(self.list_edit, None, x, self.content.top + self.s(14), (w - self.s(44)).max(0), self.s(30), SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = ShowWindow(self.list_edit, SW_SHOWNA);
            }
        } else if !self.list_edit.0.is_null() {
            let _ = unsafe { ShowWindow(self.list_edit, SW_HIDE) };
        }
        let t = &self.tabs[active];
        let now = (t.id, t.address().to_string());
        if now != self.shown_url && !(self.typed && now.0 == self.shown_url.0) {
            self.set_edit(&now.1);
            self.shown_url = now;
        }
        let title = format!("{} - Madify{}", self.tabs[active].label(), if self.private { " (Privat)" } else { "" });
        unsafe {
            let mut buf = [0u16; 512];
            let n = GetWindowTextW(self.hwnd, &mut buf) as usize;
            let new: Vec<u16> = title.encode_utf16().take(500).collect();
            if buf[..n] != new[..] {
                let _ = SetWindowTextW(self.hwnd, &HSTRING::from_wide(&new));
            }
        }
    }

    fn apply_fullscreen(&mut self) {
        unsafe {
            if self.full() && self.windowed.is_none() {
                let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
                let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(self.hwnd, &mut wp);
                self.windowed = Some((style, wp));
                let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW.0 as isize));
                let m = mi.rcMonitor;
                let _ = SetWindowPos(self.hwnd, None, m.left, m.top, m.right - m.left, m.bottom - m.top, SWP_NOZORDER | SWP_FRAMECHANGED);
            } else if !self.full() {
                if let Some((style, wp)) = self.windowed.take() {
                    SetWindowLongPtrW(self.hwnd, GWL_STYLE, style);
                    let _ = SetWindowPlacement(self.hwnd, &wp);
                    let _ = SetWindowPos(self.hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
                }
            }
        }
    }

    fn edit_text(&self) -> String {
        unsafe {
            let n = GetWindowTextLengthW(self.edit).max(0) as usize;
            let mut b = vec![0u16; n + 1];
            let n = GetWindowTextW(self.edit, &mut b) as usize;
            String::from_utf16_lossy(&b[..n])
        }
    }

    fn set_edit(&self, s: &str) {
        SETTING_TEXT.set(true);
        let _ = unsafe { SetWindowTextW(self.edit, &HSTRING::from(s)) };
        SETTING_TEXT.set(false);
    }

    fn show_suggest(&mut self) {
        if self.sugg.is_empty() {
            self.hide_suggest();
            return;
        }
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
            let o = self.omni_rect(r.right);
            let mut p = POINT { x: o.left, y: o.bottom + self.s(2) };
            let _ = ClientToScreen(self.hwnd, &mut p);
            let h = self.s(40) * self.sugg.len() as i32;
            let _ = SetWindowPos(self.popup, Some(HWND_TOP), p.x, p.y, o.right - o.left, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let _ = InvalidateRect(Some(self.popup), None, false);
        }
    }

    fn hide_suggest(&mut self) {
        self.sugg.clear();
        self.sugg_sel = -1;
        let _ = unsafe { ShowWindow(self.popup, SW_HIDE) };
    }

    // ---- tetikus ----

    fn find(&self, x: i32, y: i32) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| hit(r, x, y)).map(|h| h.1)
    }

    fn mouse_down(&mut self, x: i32, y: i32, button: u8) {
        let h = self.find(x, y);
        match (button, h) {
            (0, Some(Hit::Tab(id))) => {
                if let Some(i) = self.index(id) {
                    if i != self.active {
                        self.activate(i);
                    }
                }
            }
            (0, Some(Hit::Omni)) => self.focus_url(),
            (0, _) => {
                if self.cur().page != Page::Web {
                    let _ = unsafe { SetFocus(Some(self.hwnd)) };
                }
            }
            (1, Some(Hit::Tab(id) | Hit::TabClose(id) | Hit::TabAudio(id))) => {
                if let Some(i) = self.index(id) {
                    self.close(i, false);
                }
            }
            (1, Some(Hit::Mark(i))) => {
                let u = self.marks[i].url.clone();
                self.open_new(&u);
            }
            (2, Some(Hit::Tab(id) | Hit::TabClose(id) | Hit::TabAudio(id))) => {
                let m = self.index(id).is_some_and(|i| self.tabs[i].muted);
                self.modals.push(Modal::TabMenu(id, m));
            }
            (2, Some(Hit::Mark(i))) => self.modals.push(Modal::MarkMenu(i)),
            (2, Some(Hit::Row(i) | Hit::RowDel(i))) => self.modals.push(Modal::RowMenu(i)),
            (2, Some(Hit::Ext(i, ext::OPEN))) => self.modals.push(Modal::ExtOne(i)),
            _ => {}
        }
        if button == 0 {
            self.pressed = h;
        }
    }

    fn mouse_up(&mut self, x: i32, y: i32) {
        let p = self.pressed.take();
        let h = self.find(x, y);
        if p != h {
            return;
        }
        let Some(h) = h else { return };
        match h {
            Hit::Tab(_) | Hit::Omni => {}
            Hit::TabClose(id) => {
                if let Some(i) = self.index(id) {
                    self.close(i, false);
                }
            }
            Hit::TabAudio(id) => self.handle(Ev::Mute(id)),
            Hit::NewTab => self.command(Cmd::NewTab),
            Hit::Back => self.command(Cmd::Back),
            Hit::Forward => self.command(Cmd::Forward),
            Hit::Reload => self.command(Cmd::Reload),
            Hit::Home => self.command(Cmd::Home),
            Hit::Star => self.command(Cmd::Star),
            Hit::Menu => self.modals.push(Modal::MainMenu),
            Hit::Wall => self.modals.push(Modal::WallMenu),
            Hit::ClearHistory => self.modals.push(Modal::ConfirmClearHistory),
            Hit::AddMark => self.open_add_mark(),
            Hit::Group(g) => self.handle(Ev::Collapse(g)),
            Hit::Close => self.command(Cmd::Quit),
            Hit::Max if self.user_full => self.set_full(false),
            Hit::Max | Hit::Min => unsafe {
                let how = match h {
                    Hit::Min => SW_MINIMIZE,
                    _ if IsZoomed(self.hwnd).as_bool() => SW_RESTORE,
                    _ => SW_MAXIMIZE,
                };
                let _ = ShowWindow(self.hwnd, how);
            },
            Hit::Meter => self.modals.push(Modal::Meter),
            Hit::Burn => self.command(Cmd::Burn),
            Hit::Shield => {
                if self.cur().page == Page::Web {
                    self.modals.push(Modal::Shield);
                } else {
                    self.handle(Ev::Section(3));
                }
            }
            Hit::ShieldAllow(i) => {
                if i < self.set.shields_off.len() {
                    let host = self.set.shields_off.remove(i);
                    for j in 0..self.tabs.len() {
                        if store::site_key(&self.tabs[j].url).as_deref() == Some(host.as_str()) {
                            self.apply_shields(j);
                        }
                    }
                    if store::site_key(&self.cur().url).as_deref() == Some(host.as_str()) {
                        if let Some(v) = self.cur().view.as_ref() {
                            v.reload();
                        }
                    }
                    self.save_settings();
                }
            }
            Hit::ListClear => self.list_clear(),
            Hit::Nav(i) => {
                self.section = i;
                self.scroll = 0;
            }
            Hit::Set(key, v) => self.set_option(key, v),
            Hit::Downloads => self.open_page(Page::Downloads),
            Hit::Upgrade => self.upgrade(),
            Hit::NoNews => self.news = None,
            Hit::PickDns => self.handle(Ev::Section(7)),
            Hit::Dl(i, what) => self.dl_act(i, what),
            Hit::Ext(i, what) => self.ext_act(i, what),
            Hit::Intro(how) => self.intro_go(how),
            Hit::Login => self.login(),
            Hit::Logout => {
                self.login = None;
                self.logout();
            }
            Hit::Mark(i) => {
                if let Some(b) = self.marks.get(i) {
                    let u = b.url.clone();
                    self.navigate(&u);
                }
            }
            Hit::Row(i) => self.row_click(i),
            Hit::RowDel(i) => match self.cur().page {
                Page::History => {
                    let n = self.history.len();
                    if i < n {
                        self.history.remove(n - 1 - i);
                        self.history_dirty = true;
                    }
                }
                Page::Bookmarks => self.handle(Ev::DelBookmark(i)),
                _ => {}
            },
        }
    }

    fn mouse_move(&mut self, x: i32, y: i32, left: bool) -> bool {
        if let (true, Some(Hit::Tab(id))) = (left, self.pressed) {
            let at = if self.set.side_tabs {
                (y - self.content.top - self.s(46) + self.side_scroll).max(0) / self.s(37)
            } else {
                (x - self.s(10)) / self.tab_w.max(1)
            };
            let to = at.clamp(0, self.tabs.len() as i32 - 1) as usize;
            if let Some(from) = self.index(id).filter(|f| *f != to) {
                let t = self.tabs.remove(from);
                self.tabs.insert(to, t);
                self.active = to;
                return true;
            }
        }
        let h = self.find(x, y);
        let changed = h != self.hover;
        self.hover = h;
        changed
    }

    // ---- halaman daftar ----

    fn row_count(&self) -> usize {
        match self.tabs[self.active].page {
            Page::History => self.history.len(),
            Page::Bookmarks => self.marks.len(),
            Page::Memory => self.mem.len(),
            _ => 0,
        }
    }

    /// Indeks baris (urutan tampil) yang lolos saringan kotak cari.
    fn shown_rows(&self) -> Vec<usize> {
        let page = self.tabs.get(self.active).map_or(Page::Home, |t| t.page);
        let rows: Vec<(String, String)> = match page {
            Page::History => self.history.iter().rev().map(|v| (v.title.clone(), v.url.clone())).collect(),
            Page::Bookmarks => self.marks.iter().map(|m| (m.title.clone(), m.url.clone())).collect(),
            _ => return (0..self.row_count()).collect(),
        };
        filter_rows(&self.list_q, &rows)
    }

    fn list_typed(&mut self) {
        self.list_q = win_text(self.list_edit);
        self.scroll = 0;
    }

    fn list_clear(&mut self) {
        self.list_q.clear();
        if !self.list_edit.0.is_null() {
            let _ = unsafe { SetWindowTextW(self.list_edit, &HSTRING::from("")) };
        }
        self.scroll = 0;
        self.focus_content();
    }

    /// Judul, keterangan, teks kanan, bisa dihapus.
    fn row(&self, i: usize) -> (String, String, String, bool) {
        match self.tabs[self.active].page {
            Page::History => {
                let v = &self.history[self.history.len() - 1 - i];
                (v.title.clone(), v.url.clone(), when(v.time), true)
            }
            Page::Bookmarks => (self.marks[i].title.clone(), self.marks[i].url.clone(), String::new(), true),
            _ => (tr(&self.mem[i].0).to_string(), String::new(), format!("{:.1} MB", self.mem[i].1 as f64 / 1048576.0), false),
        }
    }

    fn row_click(&mut self, i: usize) {
        match self.cur().page {
            Page::History => {
                if i < self.history.len() {
                    let u = self.history[self.history.len() - 1 - i].url.clone();
                    self.open_new(&u);
                }
            }
            Page::Bookmarks => {
                if i < self.marks.len() {
                    let u = self.marks[i].url.clone();
                    self.open_new(&u);
                }
            }
            Page::Memory => self.entered_page(),
            _ => {}
        }
    }
}

/// Tanggal menurut bahasa yang dipilih. `short` memakai pola ringkas.
fn date(t: &SYSTEMTIME, short: bool) -> String {
    use windows::Win32::Globalization::{GetDateFormatEx, DATE_LONGDATE, ENUM_DATE_FORMATS_FLAGS};
    let mut b = [0u16; 128];
    let loc = HSTRING::from(lang::code());
    let n = unsafe {
        if short {
            GetDateFormatEx(&loc, ENUM_DATE_FORMATS_FLAGS(0), Some(t), w!("d MMM"), Some(&mut b), None)
        } else {
            GetDateFormatEx(&loc, DATE_LONGDATE, Some(t), None, Some(&mut b), None)
        }
    };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
}

/// Teks sebuah kontrol jendela.
fn win_text(h: HWND) -> String {
    let mut buf = [0u16; 2048];
    let n = unsafe { GetWindowTextW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn when(unix: u64) -> String {
    let ticks = (unix + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut loc) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&ft, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut loc);
    }
    format!("{} {:02}:{:02}", date(&loc, true), loc.wHour, loc.wMinute)
}

/// Hanya yang butuh dialog Windows atau menutup jendela; sisanya digambar sendiri di `ui`.
fn run_modal(m: Modal) {
    match m {
        Modal::PickImage => {
            if let Some(p) = crate::pick_image(MAIN.get()) {
                dispatch(Ev::PickedImage(p));
            }
        }
        Modal::Msg(t) => unsafe {
            MessageBoxW(Some(MAIN.get()), &HSTRING::from(t), w!("Madify"), MB_OK | MB_ICONINFORMATION);
        },
        Modal::Private => {
            let r = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg("--private").spawn());
            if let Err(e) = r {
                run_modal(Modal::Msg(format!("{}\n\n{e}", tr("Jendela privat gagal dibuka."))));
            }
        }
        Modal::Destroy => {
            let _ = unsafe { DestroyWindow(MAIN.get()) };
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pintasan() {
        assert_eq!(map_key(VK_T.0, true, false, false), Some(Cmd::NewTab));
        assert_eq!(map_key(VK_T.0, true, true, false), Some(Cmd::Reopen));
        assert_eq!(map_key(VK_E.0, true, true, false), Some(Cmd::Burn));
        assert_eq!(map_key(VK_P.0, false, false, true), Some(Cmd::Pip));
        assert_eq!(map_key(VK_P.0, true, false, false), Some(Cmd::Print));
        assert_eq!(map_key(VK_F12.0, false, false, false), Some(Cmd::DevTools));
        assert_eq!(map_key(VK_I.0, true, true, false), Some(Cmd::DevTools));
        assert_eq!(map_key(0x39, true, false, false), Some(Cmd::TabN(8)));
        assert_eq!(map_key(VK_T.0, false, false, false), None);
        // AltGr (Ctrl+Alt) dipakai untuk mengetik, bukan pintasan.
        assert_eq!(map_key(VK_D.0, true, false, true), None);
    }

    fn parse_chord(s: &str) -> Chord {
        let (mut ctrl, mut shift, mut alt, mut vk) = (false, false, false, 0u16);
        for part in s.split('+') {
            match part {
                "Ctrl" => ctrl = true,
                "Shift" => shift = true,
                "Alt" => alt = true,
                "Tab" => vk = VK_TAB.0,
                "Home" => vk = VK_HOME.0,
                "Left" => vk = VK_LEFT.0,
                "Right" => vk = VK_RIGHT.0,
                "F5" => vk = VK_F5.0,
                "F3" => vk = VK_F3.0,
                "F11" => vk = VK_F11.0,
                "F12" => vk = VK_F12.0,
                "=" => vk = VK_OEM_PLUS.0,
                "-" => vk = VK_OEM_MINUS.0,
                "," => vk = VK_OEM_COMMA.0,
                "" => {}
                k if k.len() == 1 => vk = k.as_bytes()[0].to_ascii_uppercase() as u16,
                other => panic!("tombol tidak dikenal: {other}"),
            }
        }
        assert_ne!(vk, 0, "pintasan kosong: {s}");
        Chord { vk, ctrl, shift, alt }
    }

    #[test]
    fn tabel_pintasan() {
        let mut seen = std::collections::HashSet::new();
        for s in SHORTCUTS {
            assert!(!s.chords.is_empty(), "tanpa tombol: {}", s.label);
            let shown = parse_chord(s.keys);
            assert!(s.chords.contains(&shown), "label {} tidak cocok dengan chord {}", s.keys, s.label);
            for ch in s.chords {
                assert!(seen.insert(*ch), "tombol ganda pada {}", s.label);
                assert_eq!(map_key(ch.vk, ch.ctrl, ch.shift, ch.alt), Some(s.cmd), "gagal untuk {}", s.label);
            }
        }
        assert!(SHORTCUTS.iter().any(|s| s.cmd == Cmd::Find));
    }

    #[test]
    fn label_pencarian() {
        assert_eq!(find_label(17, 2, true, false), "3/17");
        assert_eq!(find_label(0, 0, true, false), tr("Tidak ada hasil"));
        assert_eq!(find_label(1, 0, false, false), tr("Ditemukan"));
        assert_eq!(find_label(0, 0, false, false), tr("Tidak ada hasil"));
        assert_eq!(find_label(5, 0, true, true), tr("Perlu WebView2 yang lebih baru"));
    }

    #[test]
    fn bersihkan_data() {
        let m = clean_marks(vec![
            Bookmark { url: " https://a.com ".into(), title: "A".into() },
            Bookmark { url: "".into(), title: "kosong".into() },
            Bookmark { url: "https://a.com".into(), title: "A lagi".into() },
            Bookmark { url: "https://b.com".into(), title: "  ".into() },
        ]);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].url, "https://a.com");
        assert_eq!(m[0].title, "A");
        assert_eq!(m[1].title, "b.com");

        let h = clean_history(vec![
            Visit { url: "https://a.com/1".into(), title: "".into(), time: 5 },
            Visit { url: "  ".into(), title: "x".into(), time: 6 },
            Visit { url: "https://a.com/2".into(), title: "y".into(), time: u64::MAX },
        ]);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].title, "a.com");
        assert!(h[1].time <= now());
        let many: Vec<Visit> = (0..HISTORY_MAX + 10).map(|i| Visit { url: format!("https://x/{i}"), title: "t".into(), time: i as u64 }).collect();
        let kept = clean_history(many);
        assert_eq!(kept.len(), HISTORY_MAX);
        assert_eq!(kept[0].url, "https://x/10");

        let z: HashMap<String, f64> =
            [("A.com".to_string(), 1.5), ("ok.com".into(), 0.0), ("b c".into(), 2.0), ("d.com".into(), f64::NAN), ("e.com".into(), 1.0)].into();
        let z = clean_zoom(z);
        assert_eq!(z.get("a.com"), Some(&1.5));
        assert_eq!(z.get("ok.com"), None);
        assert_eq!(z.get("e.com"), None);
        assert_eq!(z.len(), 1);
    }

    #[test]
    fn saring_daftar() {
        let rows = vec![("YouTube".to_string(), "https://youtube.com".to_string()), ("Rust".to_string(), "https://rust-lang.org".to_string())];
        assert_eq!(filter_rows("", &rows), vec![0, 1]);
        assert_eq!(filter_rows("you", &rows), vec![0]);
        assert_eq!(filter_rows("LANG", &rows), vec![1]);
        assert!(filter_rows("tidak ada", &rows).is_empty());
    }

    #[test]
    fn ekspor_bookmark() {
        let v = vec![Bookmark { url: "https://a.com/?x=1&y=2".into(), title: "A <b>".into() }, Bookmark { url: "https://b.com".into(), title: "B".into() }];
        let h = netscape_bookmarks(&v);
        assert!(h.starts_with("<!DOCTYPE NETSCAPE-Bookmark-file-1>"));
        assert!(h.contains("<A HREF=\"https://a.com/?x=1&amp;y=2\">A &lt;b&gt;</A>"));
        assert!(h.trim_end().ends_with("</DL><p>"));
        assert_eq!(h.matches("<DT>").count(), 2);
    }

    #[test]
    fn penyaring_cepat() {
        assert_eq!(fuzzy("", "apa saja"), Some(0));
        assert!(fuzzy("set", "Settings").unwrap() > fuzzy("set", "Bookmarks settings").unwrap());
        assert_eq!(fuzzy("zzz", "abc"), None);
        assert!(fuzzy("YTB", "youtube").is_some());
        let rows = vec![
            switch_row(0, "Tab", "YouTube", "youtube.com"),
            switch_row(0, "Tab", "GitHub", "github.com"),
            switch_row(4, "Perintah", "Pengaturan", "Ctrl+,"),
            switch_row(2, "Riwayat", "Rust", "rust-lang.org"),
        ];
        assert_eq!(switch_filter(&rows, "").len(), 4);
        assert_eq!(switch_filter(&rows, ">pen"), vec![2]);
        assert_eq!(switch_filter(&rows, "@git"), vec![1]);
        assert_eq!(switch_filter(&rows, "git").first(), Some(&1));
        assert!(switch_filter(&rows, ">git").is_empty());
        assert!(switch_filter(&rows, "qqq").is_empty());
    }

    #[test]
    fn zoom_situs() {
        assert_eq!(zoom_target(1.0, 0.1), 1.1);
        assert_eq!(zoom_target(1.0, 0.0), 1.0);
        assert_eq!(zoom_target(4.0, 0.5), 4.0);
        assert_eq!(zoom_target(0.3, -0.5), 0.3);
        assert_eq!(zoom_target(2.0, -0.1), 1.9);
        let mut m = HashMap::new();
        zoom_map_set(&mut m, "a.com", 1.25);
        assert_eq!(m.get("a.com"), Some(&1.25));
        zoom_map_set(&mut m, "a.com", 1.0);
        assert!(m.is_empty());
        zoom_map_set(&mut m, "b.com", 1.234);
        assert_eq!(m.get("b.com"), Some(&1.23));
        for i in 0..600 {
            zoom_map_set(&mut m, &format!("{i}.com"), 1.5);
        }
        assert!(m.len() <= 500);
    }

    #[test]
    fn halaman_internal() {
        assert!(Page::from_url("madify://HISTORY/") == Page::History);
        assert!(Page::from_url("madify://pengaturan") == Page::Settings);
        assert!(Page::from_url("madify://ngawur") == Page::Home);
        assert_eq!(cr(0x112233).0, 0x332211);
    }
}
