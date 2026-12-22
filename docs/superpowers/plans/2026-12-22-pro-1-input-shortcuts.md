# Madify 2.0 "Forge" — Plan 1: Build Foundation, Input, Shortcuts, Find, Zoom, DevTools

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Fix the reported address-bar bug and the dead-shortcut cluster, and add find-in-page, per-site zoom memory, and DevTools — while making the repo build from paths containing spaces and adding the first test-enforced shortcut table.

**Architecture:** A new `src/input.rs` subclasses every `EDIT` with `SetWindowSubclass` for Select All, word deletion, edit context menu and dialog key forwarding. Shortcuts move into one `SHORTCUTS` table in `app.rs` that drives both `map_key` and the Settings list. Find uses a dedicated small popup window (`MadifyCari`) hosting an `EDIT`, backed by `ICoreWebView2_28::Find` with a `window.find` fallback. Zoom memory is stored in `zoom.json` keyed by normalized host, applied on host change, and all zoom input (shortcuts, menu, Ctrl+wheel via `window.chrome.webview.postMessage`) routes through `App::zoom_by`; a click-through popup shows the zoom badge. DevTools calls `ICoreWebView2::OpenDevToolsWindow`.

**Tech Stack:** Rust 1.100 / MSVC, existing `windows` 0.62 + `webview2-com` 0.39 crates only, Win32 `EDIT`/subclassing/popups, WebView2 COM interfaces.

**Spec:** `docs/superpowers/specs/2026-12-22-pro-release-design.md` (sections 6.1, 6.2, 5; measured baseline).

## Global Constraints

- Windows 10/11 x64, MSVC toolchain; no new crates.
- All visible strings go through `tr()`/`trf()` and every key exists in `assets/lang.txt` as `id|en|es|zh`; add new keys to all four columns. `lang.rs`'s `semua_kunci_ada` test must include any new module that calls `tr`.
- Data file names and formats stay compatible; `zoom.json` is new and optional.
- Newer WebView2 interfaces are always behind `cast()` with a graceful fallback; nothing panics when missing.
- Do not break existing behavior: address-bar typing/suggestions/paste-and-go, menus, popups, dialog mouse clicks.
- Release binary budget: `Madify.exe` ≤ ~1,350 KB (baseline 1,101,312 bytes).
- `.\build.ps1 -Test` must pass from this working copy (`C:\Users\PC\Documents\Default Project\Madify-main\Madify-Source`, path contains a space).
- Indonesian comments and test names; follow surrounding style. Commit after every task.

## Review Focus

- Pressing Ctrl+A in every text field (address bar, Add bookmark, Rename group, find box) selects all without losing focus or triggering AltGr-driven character input.
- Right-click in an empty versus non-empty edit: impossible actions are greyed, Escape closes only the menu, and selected text survives Copy/Cut/Paste.
- Ctrl+Backspace/Delete at the start/end of text, on empty text, and with a multi-character selection never panics, never deletes past the edges, and leaves the caret sane.
- Find with an empty query, no matches, unicode terms, a closed tab, switching tabs mid-search, or an old WebView2 runtime shows a sensible state instead of a stale count or a crash.
- Zoom navigating A → B (unlisted) resets to 100%, same-host links keep the zoom, Ember/private changes do not write `zoom.json`, and Ctrl+wheel over a page zooms instead of scaling the page.

---

### Task 1: Build script space-path fix, formatter and toolchain

**Files:**
- Modify: `build.ps1:8-11`
- Modify: `build-msix.ps1` (only if it sets `RUSTFLAGS`)
- Create: `rustfmt.toml`
- Create: `rust-toolchain.toml`

**Interfaces:**
- Produces: `.\build.ps1 -Test` works when `$PSScriptRoot` contains spaces; `cargo fmt` and `cargo clippy` use the pinned settings.

- [x] **Step 1: Reproduce the failure** — run `.\build.ps1 -Test` and confirm rustc reports `--remap-path-prefix must contain '='` (the path `Default Project` is split).
- [x] **Step 2: Fix `build.ps1`** — clear `$env:RUSTFLAGS` and set `$env:CARGO_ENCODED_RUSTFLAGS` to the same four flags joined by `[string][char]0x1f`:
  `-C target-feature=+crt-static`, `-C link-arg=/NODEFAULTLIB:libucrt.lib`, `-C link-arg=/DEFAULTLIB:ucrt.lib`, `--remap-path-prefix=$cargoHome=cargo`, `--remap-path-prefix=$PSScriptRoot=madify`. Apply the same fix in `build-msix.ps1` if it sets `RUSTFLAGS`.
- [x] **Step 3: Add `rustfmt.toml`** with `edition = "2021"`, `max_width = 160`, `use_small_heuristics = "Max"`, `newline_style = "Windows"` (matches the existing dense style). Add `rust-toolchain.toml` with channel `stable` and components `rustfmt`, `clippy`.
- [x] **Step 4: Verify** — run `.\build.ps1 -Test`; expected: all 22 existing tests pass and release build completes. Report exe sizes.
- [x] **Step 5: Commit** — `chore: fix build script for paths with spaces, add fmt and toolchain config`.

---

### Task 2: Input helper — Select All, word delete, edit menu, dialog Enter/Esc

**Files:**
- Create: `src/input.rs`
- Modify: `src/main.rs` (add `mod input;`, attach address edit, route dialog keys; `WM_TIMER` cases for new timers later)
- Modify: `src/ui.rs` (`open_add_mark`, `open_rename` attach `Role::Dialog`)
- Modify: `src/app.rs` (new `Ev::DlgKey(u16)`, handle it)
- Modify: `src/lang.rs` (test includes `input.rs`)
- Modify: `assets/lang.txt` (context-menu strings)
- Test: inline `#[cfg(test)] mod tests` in `src/input.rs`

**Interfaces:**
- Produces:
  - `pub enum Role { Address, Dialog, Find }`
  - `pub fn attach(hwnd: HWND, role: Role)`
  - `pub fn menu_enabled(state: EditState) -> [bool; 6]` and `pub fn word_delete(text: &[u16], start: usize, end: usize, backwards: bool) -> (usize, usize)` (pure, tested)
  - `app::Ev::DlgKey(u16)` — sent by `Role::Dialog`; `App::handle` maps Enter → `pop_choose(1)`, Esc → `close_pop()` only when the current popup is `Kind::AddMark` or `Kind::Rename`.
- Consumes: `lang::tr`, `app::post`.

- [x] **Step 1: Write failing tests** in `src/input.rs`:
  - `hapus_kata`: `word_delete(&utf16("hello world"), 11, 11, true) == (6, 11)`; at `(5,5,true)==(0,5)`; at `(0,0,true)==(0,0)`; forward `(0,0,false)==(6,0)?` — assert the range covers `"hello "` and collapses to `(0,0)`; selection `(2,5,true)==(2,5)`; empty slice at 0 returns `(0,0)`.
  - `menu_sesuai_keadaan`: all-false → only no items enabled; full state → all six enabled; text without selection → Copy/Cut/Delete disabled, Select All enabled.
- [x] **Step 2: Run tests** `cargo test -p madify input::` — expected compile failure (module absent).
- [x] **Step 3: Implement `src/input.rs`** — subclass proc using `SetWindowSubclass`/`DefSubclassProc`; `dwRefData` carries `Role`. On `WM_KEYDOWN`/`WM_SYSKEYDOWN`:
  - Ctrl+A (`GetKeyState(VK_CONTROL) < 0`, `VK_MENU` up) → `EM_SETSEL(0,-1)`, return 0.
  - Ctrl+Backspace / Ctrl+Delete (Alt up) → compute selection via `EM_GETSEL`, read text, call `word_delete`, select range and `EM_REPLACESEL(1, empty)`, return 0. Replace only when the range is non-empty.
  - `Role::Dialog`: Enter → `post(Ev::DlgKey(VK_RETURN.0))`; Esc → `post(Ev::DlgKey(VK_ESCAPE.0))`; return 0.
  - `Role::Address`: leave Enter/Esc/Up/Down to `pre_translate`; only handle Ctrl+A/word delete/menu.
  - `Role::Find`: Enter → `post(Ev::FindKey(VK_RETURN.0))`; Esc → `post(Ev::FindKey(VK_ESCAPE.0))`; F3 → `post(Ev::FindKey(if shift { VK_F3 + marker } else { VK_F3 }))` — instead define `Ev::FindKey(u16)` where `VK_RETURN`, `VK_ESCAPE`, `VK_F3` are plain and Shift is read via `GetKeyState(VK_SHIFT)` in the handler; return 0. (F3 can also reach here from the edit.)
  - `WM_CONTEXTMENU`: build native menu via `CreatePopupMenu`/`AppendMenuW`/`TrackPopupMenu(TPM_RETURNCMD)` with labels `tr("Urungkan")`, `tr("Potong")`, `tr("Salin")`, `tr("Tempel")`, `tr("Hapus")`, `tr("Pilih semua")`; enable per `EditState { can_undo, has_sel, has_text, can_paste }` (`EM_CANUNDO`, `EM_GETSEL`, text length, `IsClipboardFormatAvailable(13)`); dispatch `WM_UNDO`/`WM_CUT`/`WM_COPY`/`WM_PASTE`/`WM_CLEAR`/`EM_SETSEL(0,-1)`; destroy menu in every path.
  - Handle `WM_NCDESTROY` → `RemoveWindowSubclass`, then `DefSubclassProc`.
- [x] **Step 4: Wire** — in `main.rs::run` call `input::attach(edit, input::Role::Address)` after creating the address edit; in `ui.rs::open_add_mark` and `open_rename` call `crate::input::attach(e, crate::input::Role::Dialog)` for each created edit. In `app.rs` add `DlgKey(u16)` to `Ev`, handle before mode: if popup is AddMark/Rename, Enter → `ui_pop_choose(1)`, Esc → `close_pop()`; make `pop_choose` `pub(super)`. Add `WM_CTLCOLOREDIT` handling to `menu_proc` using `EDIT_COLORS` so dialog inputs stay themed.
- [x] **Step 5: Translations** — add any missing keys (`Urungkan`, `Potong`, `Salin`, `Tempel`, `Hapus`, `Pilih semua`) to all four columns and include `input.rs` in `lang.rs`'s `semua_kunci_ada`.
- [x] **Step 6: Verify** — `cargo test -p madify` all pass; `.\build.ps1 -Test` passes.
- [x] **Step 7: Commit** — `feat: input helper with select all, word delete, edit menu, dialog keys`.

---

### Task 3: One shortcut table, Settings list from it, Print and DevTools

**Files:**
- Modify: `src/app.rs` (`Cmd`, `SHORTCUTS`, `map_key`, `command`, tests)
- Modify: `src/ui.rs` (Settings section 5 loops `SHORTCUTS`; main menu DevTools item optional)
- Modify: `src/engine.rs` (`View::open_devtools`)
- Modify: `assets/lang.txt`

**Interfaces:**
- Produces:
  - `#[derive(Clone, Copy)] pub struct Chord { pub vk: u16, pub ctrl: bool, pub shift: bool, pub alt: bool }`
  - `pub struct Shortcut { pub label: &'static str, pub keys: &'static str, pub cmd: Cmd, pub chords: &'static [Chord] }`
  - `pub const SHORTCUTS: &[Shortcut]` — covers every row previously in `ui.rs::KEYS`, plus `Cetak` (Ctrl+P) and `Alat pengembang` (F12 / Ctrl+Shift+I).
  - `Cmd::DevTools`; `View::open_devtools(&self)` calls `self.web.OpenDevToolsWindow()`.
- Consumes: `Cmd` existing print handling.

- [x] **Step 1: Write failing tests** in `app.rs`:
  - `pintasan`: update to assert `map_key(VK_P.0, true, false, false) == Some(Cmd::Print)`, `map_key(VK_F12.0, false, false, false) == Some(Cmd::DevTools)`, `map_key(VK_I.0, true, true, false) == Some(Cmd::DevTools)`; keep AltGr safety.
  - `tabel_pintasan`: for every `Shortcut` and every chord, `map_key(chord.vk, chord.ctrl, chord.shift, chord.alt) == Some(shortcut.cmd)`; no chord appears twice; every `shortcut.keys` string parses via a test helper to a chord listed in `shortcut.chords` (support `Ctrl+Shift+I`, `F12`, `Ctrl+Tab`, `Ctrl+Shift+Tab`, etc.); assert `SHORTCUTS.iter().any(|s| s.cmd == Cmd::Find)` only in Task 4 (not yet).
- [x] **Step 2: Run** — fails because `SHORTCUTS`/`DevTools` do not exist.
- [x] **Step 3: Implement** `SHORTCUTS` as the single source for map_key: `map_key` returns the matching table entry's `cmd` (plus the dynamic `Ctrl+1..9` branch or explicit chords in the table). All existing bindings stay. Add `Cmd::DevTools`; extend the existing web-only `match c` in `command()` so `Cmd::DevTools => v.open_devtools()`. Add `View::open_devtools`.
- [x] **Step 4: UI** — replace `KEYS` in `paint_settings` section 5 with iteration over `app::SHORTCUTS` using `s.label`/`s.keys` (existing chip rendering split on '+'; 2-column cards, scrolling already supported). Add translation `Alat pengembang` all four languages; ensure existing labels are dictionary keys.
- [x] **Step 5: Verify** — focused test + `.\build.ps1 -Test`.
- [x] **Step 6: Commit** — `feat: single shortcut table, print and devtools shortcuts`.

---

### Task 4: Find in page

**Files:**
- Modify: `src/engine.rs` (`View.find_start`, `View.find_next`, `View.find_stop`, hook WebMessage for zoom later not here; add find fields)
- Modify: `src/app.rs` (`Cmd::Find/FindNext/FindPrev`, `Ev::Find/FindKey/FindTyped/FindClick/FindClose`, find state, methods, timer safety)
- Modify: `src/ui.rs` (`paint_find`, `find_hits`; find window painting)
- Modify: `src/main.rs` (`FINDWIN` class + `find_proc`, create hidden window, pass HWND to `App::new`; WM_COMMAND/WM_CTLCOLOREDIT/WM_PAINT)
- Modify: `src/input.rs` (`Role::Find` handlers)
- Modify: `assets/lang.txt` (new strings)

**Interfaces:**
- Engine:
  - `View` gains `find: Option<ICoreWebView2Find>` initialized in `new` when `web.cast::<ICoreWebView2_28>().find()` succeeds; if it succeeds, attach `FindMatchCountChangedEventHandler` and `FindActiveMatchIndexChangedEventHandler` once (post `Ev::Find(id, count, index, true)` on each event).
  - `pub fn find_start(&self, id: u64, term: &str)`: with `find` → `CreateFindOptions`, `SetFindTerm`, `SetIsCaseSensitive(false)`, `SetShouldHighlightAllMatches(true)`, `Start` with `FindStartCompletedHandler` (on error post `Ev::Find(id, -1, -1, true)`); without `find` → JS `window.find(JSON-term, false, false, true)` via `CallDevToolsProtocolMethod("Runtime.evaluate")`, post `Ev::Find(id, found?1:0, 0, false)`.
  - `pub fn find_next(&self, id: u64, term: &str, back: bool)`: with `find` → `FindNext`/`FindPrevious`; without → JS `window.find(term, false, back, true)` posting the same fallback event.
  - `pub fn find_stop(&self)`: `find.Stop()` if present.
- App state (fields): `find_hwnd: HWND`, `find_edit: HWND`, `find_open: bool`, `find_tab: u64`, `find_count: i32`, `find_index: i32`, `find_exact: bool`, `find_bad: bool`.
- `Ev::Find(u64, i32, i32, bool)`, `Ev::FindTyped`, `Ev::FindKey(u16)`, `Ev::FindClick(i32, i32)`, `Ev::FindClose`.
- UI: `pub(super) fn paint_find(&self, dc: HDC)`; `fn find_hits(&self, w: i32, h: i32) -> [(RECT, u8); 3]` (prev=0, next=1, close=2).
- `App::new` signature becomes `(hwnd, edit, popup, menu, find_hwnd, dir, private, dpi)`.

- [x] **Step 1: Failing test for UI text helper** — add pure function `pub fn find_label(count: i32, index: i32, exact: bool, bad: bool) -> String` in `app.rs` used by paint; test: exact count 17 index 2 → `"3/17"`; count 0 → `tr("Tidak ada hasil")`; fallback found count 1 → `tr("Ditemukan")`; bad → `tr("Perlu WebView2 yang lebih baru")`. (No test for COM calls; manual smoke covers them.)
- [x] **Step 2: Run** — fails.
- [x] **Step 3: Engine** — add find fields/functions and event handlers as above; use `read`/`flag` helpers; check exact callback closure signatures from `webview2-com` (`|w, _|` for events, `|hr|` for Start). Keep all casts optional.
- [x] **Step 4: Window & input** — in `main.rs` register `FINDWIN` class, create `WS_POPUP`, `WS_EX_TOOLWINDOW` window (hidden) parented to main, add `find_proc`: `WM_PAINT` → `APP` borrow → `a.paint_find(dc)`; `WM_LBUTTONUP` → `Ev::FindClick`; `WM_COMMAND` with `EN_CHANGE` → `Ev::FindTyped`; `WM_CTLCOLOREDIT` like main. Create and attach the child `EDIT` lazily inside `App::open_find` (parent `find_hwnd`, same icon font, `Role::Find`) and position it in `ui::layout_find_edit`. Start/next/prev/close dispatch as per `Ev::FindKey`; Esc closes and calls `view.find_stop()`; Enter/Shift+Enter/F3 run next/prev; empty text stops the search and shows no count.
- [x] **Step 5: App behavior** — add commands to `SHORTCUTS` (Ctrl+F Find; F3 FindNext; Shift+F3 FindPrev; also Ctrl+G next if desired display; keep table consistent) and Settings list automatically picks them up. `Cmd::Find`: if active page Web and view exists → open/focus bar (focus EDIT, select all text); else ignore. `open_find` positions the popup at content top-right in screen coordinates, shows it, and sets `find_tab`. `FindTyped` starts a search via `find_start`. `Find` event updates only when the bar is open for that tab id. `close_find(refocus)` hides popup, stops find, refocuses content. Close automatically when active tab changes (`activate` when id differs), on `Ev::Loading(id)` for the active tab, on `Ev::CloseTab`, on leaving Web pages. Update placement in `sync`. Implement `paint_find`: rounded themed panel, search glyph, count label (`find_label`), prev/next/close glyphs; hit areas in `find_hits`; `FindClick` maps coordinates.
- [x] **Step 6: Translations** — add keys: `Tidak ada hasil`, `Ditemukan`, `Perlu WebView2 yang lebih baru`, `Cari sebelumnya`, `Cari berikutnya`, `Tutup pencarian` (tooltips optional), any others used via `tr`/`trf`.
- [x] **Step 7: Verify** — `cargo test -p madify`, `.\build.ps1 -Test`; manual smoke later.
- [x] **Step 8: Commit** — `feat: find in page bar with counts and fallback`.

---

### Task 5: Per-site zoom memory, Ctrl+wheel, zoom badge

**Files:**
- Modify: `src/store.rs` (`site_key`, test)
- Modify: `src/engine.rs` (`set_zoom`, `zoom`/`zoom_now` via setter, `SetIsZoomControlEnabled(false)` in identity, inject wheel script, `add_WebMessageReceived` posting `Ev::ZoomWheel(i32)`)
- Modify: `src/app.rs` (zoom map fields/load/save, Tab `zoom_host`, `apply_zoom`, `zoom_by`, commands, `Ev::ZoomWheel`, badge state + timer, shortcuts)
- Modify: `src/ui.rs` (`paint_toast`)
- Modify: `src/main.rs` (`TOAST` class + `toast_proc`, create hidden window, pass HWND, `WM_TIMER 5`)
- Modify: `assets/lang.txt`

**Interfaces:**
- `store::site_key(url: &str) -> Option<String>` — `http`/`https` only; lowercase host (port stripped via existing `host_of`), leading `www.` removed; `None` otherwise. Tests for case/port/www/non-http/empty.
- `View::set_zoom(&self, z: f64)`, `View::zoom_now`, existing `View::zoom(step)` uses `set_zoom`.
- App fields: `zoom: HashMap<String, f64>`, `zoom_dirty: bool`, `zoom_badge: Option<(f64, Instant)>`, `toast: HWND`; `Tab.zoom_host: String`.
- `Ev::ZoomWheel(i32)` (delta from page: +1 in, -1 out), `Ev::BadgeEnd`; `Cmd` unchanged.
- `App::new` signature gains `toast: HWND` (after `find_hwnd`).

- [x] **Step 1: Write failing tests** in `store.rs` for `site_key`; in `app.rs` for pure zoom rules `zoom_target(current: f64, step: f64) -> f64` (reset 1.0; clamp 0.3–4.0) and `zoom_map_set(map, host, z)` (1.0 removes entry, values rounded to 2 decimals, map capped at 500).
- [x] **Step 2: Run** — fails.
- [x] **Step 3: Implement engine** — `View::identity` sets `SetIsZoomControlEnabled(false)` on the settings cast (if the interface supports it); add `WHEEL_ZOOM_JS`:
  `addEventListener('wheel', e => { if (e.ctrlKey) { e.preventDefault(); window.chrome.webview.postMessage(e.deltaY < 0 ? 'madify:zoom-in' : 'madify:zoom-out'); } }, { passive: false });`
  inject via `AddScriptToExecuteOnDocumentCreated`; add `add_WebMessageReceived` handler posting `Ev::ZoomWheel(1|-1)` for those two strings. `set_zoom` calls `SetZoomFactor(z)`; `zoom_now` reads current.
- [x] **Step 4: App zoom** — load `zoom.json` as `Vec<(String, f64)>` into `HashMap` in `App::new` when `!private` (validate finite, 0.3..=4.0, drop 1.0). In `Tab` init `zoom_host: String::new()`. `apply_zoom(i, force)` uses `site_key(&t.url)`; sets the view zoom to `map.get(host).copied().unwrap_or(1.0)` when `force` or `t.zoom_host != key`; updates `t.zoom_host`. Call after view creation (before first `go`), on `Ev::Source` after URL update, and in `activate` for the new active tab. `zoom_by(i, step)` computes via `zoom_target`; applies `v.set_zoom`; updates map only when `!private && tabs[i].burn.is_none()` and host is Some (save `zoom.json` immediately via `store::save` when map changed; ignore failure for now, Plan 2 hardens); shows badge via `show_badge(z)` (popup at content top-center, 900 ms timer id 5 → `Ev::BadgeEnd` hides it; re-showing resets). Commands ZoomIn/Out/Reset:
  - if page Web and view exists → `zoom_by` (Reset step 0.0), no `Modal::Msg`; else keep existing "Buka halaman web dulu..." message for all.
  - expose `App::zoom_by` for Ctrl+wheel dispatch (`Ev::ZoomWheel(d)` → if active web `zoom_by(active, d as f64 * 0.1)`).
  - close/hide badge when private? no, just visual.
- [x] **Step 5: Add shortcut rows** — `Perbesar` Ctrl+= (chords ctrl+OEM_PLUS no shift, ctrl+shift+OEM_PLUS, ctrl+ADD), `Perkecil` Ctrl+- (OEM_MINUS ctrl, SUBTRACT ctrl), `Ukuran asli` Ctrl+0 (0 ctrl, NUMPAD0 ctrl). Update table test parser to accept `=`, `-`, `0`. `command()` routing: remove ZoomIn/Out/Reset from the web-only match; handle separately before internal-page error.
- [x] **Step 6: Toast UI** — `TOAST` popup class with `WS_EX_LAYERED|WS_EX_TRANSPARENT|WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW`? (Transparent click-through; if layered without paint updates, avoid `WS_EX_LAYERED`; use `WS_EX_TRANSPARENT|WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW|WS_EX_TOPMOST` and `SetWindowPos(HWND_TOPMOST, SWP_NOACTIVATE|SWP_SHOWWINDOW)`). `toast_proc` paints via `a.paint_toast(dc)`; App method uses `Surface` and draws rounded dark pill with `format!("{:.0}%", z*100.0)` in center. Hide on `BadgeEnd`.
- [x] **Step 7: Translations** — `Perbesar`, `Perkecil`, `Ukuran asli` all four languages.
- [x] **Step 8: Verify** — tests + `.\build.ps1 -Test`; record size.
- [x] **Step 9: Commit** — `feat: per-site zoom memory, shortcuts and badge`.

---

### Task 6: Plan 1 completion check

**Files:** none new.

- [x] **Step 1:** Run `cargo test -p madify` — all tests pass.
- [x] **Step 2:** Run `.\build.ps1 -Test`; record `Madify.exe` size against baseline 1,101,312 bytes (must be ≤ 1,350 KB).
- [x] **Step 3:** `git status` clean; summarise new shortcuts and manual smoke items for the final checklist. Commit any leftover translation/doc tweaks.
