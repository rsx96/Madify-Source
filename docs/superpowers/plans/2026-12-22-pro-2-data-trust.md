# Madify 2.0 "Forge" — Plan 2: Trustworthy Data (atomic saves, recovery, validation, retry)

> **For agentic workers:** Use superpowers:executing-plans. Steps use `- [ ]` checkboxes.

**Goal:** Make user data survive crashes, corruption, full disks and shutdown: atomic durable saves with a `.bak`, unique quarantine of corrupt files, validated loaded state, one-time notices, dirty-flag retries, and saving on Windows session end.

**Architecture:** `store` gains a `Load<T>` result (`Missing/Ok/Recovered/Corrupt/Unavailable`) and a hardened `save` (unique temp file, `sync_all`, previous file kept as `{name}.bak`). `app` loads through it, sanitizes every record list, remembers failed writes per file and retries them in `save_all`, and reports each load problem once. `main` saves quietly on `WM_QUERYENDSESSION`/`WM_ENDSESSION`.

**Spec:** `docs/superpowers/specs/2026-12-22-pro-release-design.md` section 6.3 (Data trust) and 6.4 housekeeping item "WM_QUERYENDSESSION".

## Global Constraints

- Same data file names and JSON shapes; older files must still load (`#[serde(default)]`).
- No new crates. Indonesian comments and test names.
- `.\build.ps1 -Test` must pass; `Madify.exe` ≤ ~1,350 KB.
- Nothing in this plan may lose the last good copy of a file.

## Review Focus

- A corrupt `bookmark.json` is moved aside (never overwritten), the app still starts with defaults, and the user is told once.
- Killing the process mid-save leaves the previous file intact (temp file only).
- A full disk keeps the dirty flag set so the next save retries, and only one warning is shown.
- Logging out of Windows saves history and session without any modal dialog.

---

### Task 1: `store` load result, atomic durable save, quarantine

**Files:** `src/store.rs`, tests inline.

**Interfaces:**
- `pub enum Load<T> { Missing, Ok(T), Recovered(T), Corrupt, Unavailable }`
- `pub fn load_checked<T: DeserializeOwned>(dir: &Path, name: &str) -> Load<T>`
- `pub fn load<T>(...) -> Option<T>` stays, now backed by `load_checked` (Ok/Recovered → Some).
- `save` keeps its `bool` signature; internally `write_atomic` (unique temp `{name}.tmp-{pid}-{seq}`, write, `sync_all`, move old main to `{name}.bak`, rename temp to main, restore on failure).

- [ ] **Step 1: failing tests** `simpan_atomik_dan_pulihkan`: save twice → `.bak` exists; corrupt main → `load_checked` gives `Recovered` with the older value and the corrupt file is renamed to a unique `z.json.rusak-*`; missing file → `Missing`; unreadable directory entry → `Unavailable` is hard to force, skip; second corruption quarantines under a different name.
- [ ] **Step 2:** run `cargo test -p madify store::` → fails.
- [ ] **Step 3:** implement; update `simpan_muat_dan_berkas_rusak` to look for the `a.json.rusak-` prefix.
- [ ] **Step 4:** `cargo test -p madify store::` passes. Commit `feat: atomic durable saves and load results`.

### Task 2: serde defaults and sanitizing loaded records

**Files:** `src/store.rs` (attributes), `src/app.rs` (clean helpers + tests).

- [ ] **Step 1: failing tests** `bersihkan_data`: bookmarks with empty URL dropped, duplicates by URL dropped, empty title replaced by host, list capped; history with empty URL dropped, bad time clamped, capped; invalid zoom hosts dropped.
- [ ] **Step 2:** run → fails.
- [ ] **Step 3:** add `#[serde(default)]` to `Bookmark`, `Visit`, `Group` and their fields. Add `fn clean_marks`, `fn clean_history`, `fn clean_zoom` and use them on load; clamp `Settings` fields (`discard_min`, `mem_limit`, `lang`, `dns`, `accent`, `mode`).
- [ ] **Step 4:** tests pass. Commit `feat: validate and sanitize loaded data`.

### Task 3: one-time notices, dirty retry, save on session end

**Files:** `src/app.rs`, `src/main.rs`, `assets/lang.txt`.

- [ ] **Step 1:** `load_or` helper pushes one notice per problem file; `App::new` collects them into a single `Modal::Msg`; `start()` reports session problems the same way.
- [ ] **Step 2:** add `settings_dirty`, `marks_dirty` (zoom already has `zoom_dirty`); each save sets dirty on failure; `save_all` retries every dirty file; only one warning dialog per run (`save_warned`).
- [ ] **Step 3:** `Ev::SaveQuit` → set `save_warned` and `save_all` without dialogs; `main_proc` handles `WM_QUERYENDSESSION` (return TRUE) and `WM_ENDSESSION`.
- [ ] **Step 4:** translations for all new strings in `id|en|es|zh`.
- [ ] **Step 5:** `.\build.ps1 -Test` passes; record size. Commit `feat: data recovery notices, save retries and save on shutdown`.
