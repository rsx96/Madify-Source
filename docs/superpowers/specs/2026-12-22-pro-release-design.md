# Madify 2.0 "Forge" — the Pro release (Design)

Date: 2026-12-22
Status: approved by the owner (Option B; build a newer open-source Pro version that needs fewer future updates; release name delegated to the builder)

**Release identity.** The installed product keeps the name **Madify** so
existing installs (data folder, single-instance mutex, default-browser
registration, updater repo, WebView2 user-data folder) upgrade in place
without losing anything. The release is **Madify 2.0 "Forge"**, branded as
the Pro release inside the app (About/version string) and in the README and
CHANGELOG. "Forge" is the release codename, not a new binary name. The
project stays **open source under the MIT license** with no new runtime
dependencies, no telemetry, and no accounts.

**Durability objective — fewer future updates.** Beyond shipping features,
this release is built so it does not need a trail of follow-up fixes:
- every new pure rule (shortcuts, site matching, zoom memory, palette
  ranking, filtering, export, storage recovery, limits) is covered by tests;
- storage is crash-safe, backed up and self-explaining instead of silently
  resetting;
- state loaded from disk is validated before use;
- no path depends on one narrow WebView2 version (interface casts with
  fallbacks);
- CI (format, clippy, tests, build) blocks regressions once the fork is
  pushed;
- new features ship complete — no placeholder buttons, no dead shortcuts, no
  half-wired strings — and every visible string exists in all four languages.

Working copy: `Madify-Source` next to the docs/releases repo, cloned from
`https://github.com/madriztra/Madify-Source` at commit `06d542e` (v1.1.2).
All product work happens on a branch in that clone. The docs/releases repo
(`Madify-main\Madify-main`) keeps the README, CHANGELOG and screenshots and is
updated in the release step.

## 1. Why

Madify should become a **lightweight Pro alternative to Chrome and Brave**: a
browser a Chrome or Brave user can switch to without feeling they gave
something up, while keeping Madify's identity — native Rust, hand-drawn
Win32/GDI+ chrome, WebView2 for pages, ~1.4 MB binary, no bundled Chromium, no
Electron, no telemetry, no account.

The owner reported one concrete bug (Select All does nothing in the address
bar). The audits of v1.1.2 found that it sits in a cluster of finish problems:

- The address bar is a plain single-line Win32 `EDIT` (`src/main.rs:149`) with
  no subclassing. `pre_translate` (`src/main.rs:195`) lets Ctrl+A fall through
  to the control, which has no Select All, and no right-click menu is handled
  at all. The same applies to every text input in dialogs (Add bookmark,
  Rename group); Enter does not submit them either.
- `Ctrl+F` (find in page) and `Ctrl+P` (print) are shown in Settings and the
  main menu, but `map_key` (`src/app.rs:456`) never maps them.
- Zoom exists only as a stepper in the main menu (`Cmd::ZoomIn/Out/Reset`); it
  is not saved and has no keyboard shortcuts. There is no DevTools.
- Ad blocking is all-or-nothing: one global switch, one global counter
  (`engine::BLOCK_COUNT`), no per-site control.
- History and bookmarks cannot be searched, edited or exported.
- "Clear browsing data" is one all-or-nothing action whose success is never
  checked (`engine.rs:532`, `app.rs:1382`).
- `store::load` falls back to defaults on any read or parse error, several
  record types lack `#[serde(default)]`, and the single `.rusak` backup is
  overwritten by a second failure.
- Update hardening gaps: the digest format is not validated, the installer is
  downloaded to a predictable temp path and is not re-checked right before it
  is launched, and the `MADIFY_UJI_UPDATE` test override is compiled into
  release builds. (The audit's worry that WinHTTP does not follow redirects
  was checked against Microsoft's documentation and is unfounded: WinHTTP's
  default redirect policy follows HTTPS→HTTPS redirects, so GitHub release
  downloads already work today.)
- 22 tests, no CI, no formatter/linter configuration, no real-window UI tests.

## 2. Goals

1. **Input that behaves like a real browser.** Select All, edit context menu
   and Enter/Esc work in every text field; the shortcuts shown in the UI are
   the shortcuts that exist.
2. **Chrome/Brave table stakes that are missing.** Find in page, print
   shortcut, zoom shortcuts with per-site memory, DevTools.
3. **One signature Pro feature each, done well:**
   - a **Quick Switcher** command palette (tabs, history, bookmarks, commands),
   - **Shields**: Brave-style per-site ad/tracker blocking control with a
     per-page blocked counter and an allowlist.
4. **Privacy you can operate.** Granular clear-browsing-data with truthful
   success or failure feedback.
5. **Organized data.** Search in History and Bookmarks, edit/delete bookmarks,
   export bookmarks as an HTML file that Chrome/Edge/Firefox can import.
6. **Data you can trust.** Atomic, backed-up, recoverable persistence with
   user-visible notice on corruption; validated state on load.
7. **A professional supply chain for what exists.** Update download works
   (redirects, validation, safe temp file, re-verified before launch);
   extension install is bounded and cleaned up on failure.
8. **Quality gate.** Tests for all new pure logic and the hardened storage;
   CI workflow (format, clippy, tests, build); docs and translations updated.
9. **Stay open source and durable.** MIT-licensed source with the full Pro
   work included, no new crates, no telemetry; the completeness, test and CI
   rules above are what keep future updates rare.

### Success criteria

- The reported bug is fixed: Ctrl+A selects all in the address bar; right-click
  gives Undo/Cut/Copy/Paste/Delete/Select All; Enter/Esc work in dialogs.
- Every shortcut listed in Settings works, and a test enforces that the list
  and the key map cannot drift apart.
- Find and print work from the keyboard; zoom survives navigation and restart
  per site; DevTools opens on F12.
- Quick Switcher opens with Ctrl+Shift+P and switches tabs, opens history and
  bookmark entries, and runs commands entirely from the keyboard.
- Turning Shields off for a site stops blocking on that site, survives a
  restart, and is visible in the toolbar counter and panel.
- Clear-data dialog deletes exactly the chosen categories and reports failure
  if WebView2 fails.
- A corrupted main data file no longer resets data when a backup exists; the
  broken file is kept with a unique name and the user is told.
- `.\build.ps1 -Test` passes; `cargo test --workspace` passes; new tests cover
  the new logic; release build size grows by no more than ~250 KB over the
  recorded 1.1.2 baseline (no new crates).
- Manual smoke test of the built exe on this machine passes the checklist in
  section 7.

## 3. Non-goals

- No sync, accounts, telemetry, AI features, VPN, or rewards.
- No new normal windows, profiles, workspaces, split view, bookmark folders or
  sidebar apps.
- No password manager, autofill overhaul, translation, or page screenshot.
- No network search suggestions (keystrokes would leave the machine).
- No paid Authenticode certificate or real Microsoft Store identity; release
  signing steps are only documented.
- No wholesale refactor of `app.rs`/`ui.rs`; extract only what the new features
  need, keep the existing structure and style.
- No full CRX cryptography rewrite; existing extension-ID-from-key matching
  stays the trust anchor, hardened with size/count limits and cleanup.
- No Linux/macOS work.

## 4. Approaches considered (chosen in conversation)

- **A — Polish pass.** Fix input, wire dead shortcuts, zoom persistence, list
  search/export, crash-safe storage, CI and tests. Low risk, but only brings
  Madify up to "Chrome basics done right".
- **B — Pro release (chosen).** A plus Quick Switcher, Shields, granular clear
  data, secure housekeeping. A tight set that makes Madify better than smaller
  than Chrome/Brave, same native stack and footprint.
- **C — Platform expansion.** B plus multi-window, profiles, sync, translate.
  Months of work, more crash surface, loses "lightweight".

Option B was picked because it maximizes how "Pro" the browser feels per unit
of risk and keeps the lightweight promise intact.

## 5. Constraints

- Windows 10/11 64-bit. Rust with the MSVC toolchain; `build.ps1` flags
  (static CRT, path remap) stay. No new crates unless truly unavoidable; extra
  `windows` crate features are acceptable.
- WebView2 runtime on user machines may be older than the SDK: any newer COM
  interface (`ICoreWebView2_28` for Find, `ClearBrowsingData`) is used behind
  a `cast()` with a graceful fallback; nothing panics when an interface is
  missing.
- Keep the codebase's conventions: Indonesian code comments and translation
  keys, `tr()`/`trf()` for every visible string, entries added to
  `assets/lang.txt` as `id|en|es|zh` (tests enforce completeness).
- Web pages must stay rendered by WebView2 only; no hidden webview at startup
  (memory profile). Internal pages stay hand-drawn.
- Existing data files (`pengaturan.json`, `bookmark.json`, `riwayat.json`,
  session) keep their names and stay readable; new fields are optional with
  defaults so a 1.1.2 install upgrades cleanly. `MADIFY_DATA` remains the
  override used for testing.

### Measured baseline (2026-12-22, Rust 1.100.1, VS 2022 Build Tools)

- `cargo test -p madify`: 22 passed, 0 failed.
- Release binaries: `Madify.exe` 1,101,312 bytes (1,075.5 KB), `Madify-Setup.exe`
  1,564,672 bytes (1,528.0 KB). Budget: Madify.exe must stay at or below
  ~1.35 MB (baseline + 250 KB) with no new crates.

## 6. Design

### 6.1 Text inputs (`input` helper)

A small shared helper (new `src/input.rs` plus wiring in `main.rs`) subclasses
every `EDIT` with `SetWindowSubclass` so all text fields behave the same:

- **Ctrl+A** → `EM_SETSEL(0, -1)`, key swallowed.
- **Ctrl+Backspace / Ctrl+Delete** delete the previous/next word if the stock
  control does not already do it (verify on the real control first).
- **Right-click / context-menu key** → `WM_CONTEXTMENU` opens an edit menu:
  Undo, Cut, Copy, Paste, Delete, Select All, with items enabled only when
  applicable (selection non-empty, clipboard has text, undo available).
  Implemented with `CreatePopupMenu` + `TrackPopupMenu(TPM_RETURNCMD)` and the
  edit messages (`WM_UNDO`, `WM_CUT`, `WM_COPY`, `WM_PASTE`, `WM_CLEAR`,
  `EM_SETSEL`) so focus and selection stay intact. The native popup is an
  accepted trade-off for reliability in this release.
- **Enter / Esc in modal inputs** (Add bookmark, Edit bookmark, Rename group)
  trigger the dialog's confirm / cancel path (Enter must not submit while the
  multi-line message modal is open; only single-line inputs).
- **Role-specific keys**: fields that drive a list (find bar, Quick Switcher
  query, page search) forward Up/Down/Enter/Esc to the app as events; other
  keys stay with the edit control.

Text fields inventory after this release: address bar (`main.rs`), find box,
page search box on History/Bookmarks (children of the main window, created
lazily, hidden when unused), Quick Switcher query (child of the popup window),
Add/Edit bookmark and Rename inputs (existing popup dialog edits). Helpers
that need to place a child EDIT inside the main window or read its text are
shared with the existing dialogs.

Key routing in `pre_translate`/`main_proc` must handle the new child windows
(EN_CHANGE by control id, focus changes) without disturbing the address bar's
existing behaviour (`app.rs:198` click-to-focus-and-select-all stays).

### 6.2 Shortcuts, find in page, zoom, DevTools

- **One shortcut table** in `app.rs`: `(Cmd, label key, default chords)` used
  to build `map_key` and to render the Settings shortcut list, so advertised
  and actual bindings cannot diverge. A unit test asserts the table covers
  every presented shortcut and that mappings are what the table says
  (including AltGr safety from the existing test).

  New chords: `Ctrl+F` find bar, `F3` / `Ctrl+G` next match, `Shift+F3` /
  `Shift+Enter` previous, `Ctrl+P` print, `F12` and `Ctrl+Shift+I` DevTools,
  `Ctrl+=` / `Ctrl++` / `Ctrl+Numpad+` zoom in, `Ctrl+-` / `Ctrl+Numpad-`
  zoom out, `Ctrl+0` reset zoom, `Ctrl+Shift+P` Quick Switcher. Ctrl+K keeps
  focusing the address bar. Inside the find box, Enter/F3/Shift+F3 are handled
  by the find bar, not the global map.

- **Find bar.** `Ctrl+F` (or `Cmd::Find`) shows a floating find panel at the
  top-right of the web content with an EDIT, match counter "3/17" or "No
  results", previous/next buttons and a close button; drawn by Madify in the
  current theme. Typing searches incrementally. Focus goes to the EDIT and its
  text is selected (like Chrome). Esc closes the panel, stops the search and
  returns focus to the page. On internal pages, Ctrl+F does nothing (or is
  ignored gracefully). Engine side: cast the active view's core to
  `ICoreWebView2_28`, `Find()`, `CreateFindOptions` with the term,
  case-insensitive, highlight-all on; subscribe to `MatchCountChanged` /
  `ActiveMatchIndexChanged` to feed the counter; `Start` for a new query,
  previous/next via the find session's navigation and `Stop` on close.
  If the runtime has no `ICoreWebView2_28`, fall back to an injected
  `window.find(term, false, backwards, true)` per Enter and show "found" /
  "No results" without counts; if that is unavailable too, show a short
  "needs a newer WebView2" message. Find state belongs to the active tab and
  is cleared when switching tabs or navigating.

- **Zoom.** `Cmd::ZoomIn/Out/Reset` stay the single implementation used by the
  menu stepper and new chords (±0.1, clamped 0.3–4.0 as today). Zoom applies
  to web pages and is **a property of the site, never carried across sites**:
  - The chosen factor is remembered per site (normalized host without `www.`,
    same helper as Shields) in a new `zoom.json` (`Vec<(host, f64)>` or map,
    capped to a sensible size, entries equal to 1.0 removed).
  - Whenever a tab's main frame navigates to a different host, and whenever a
    tab is activated or restored, its zoom is set to the stored factor for the
    host that is now loaded, or to exactly **1.0 if the host has no entry**.
    Same-host navigation keeps the tab's current zoom.
  - Changing zoom updates the tab immediately and writes the host's entry
    (even when the user changed it mid-page); Reset sets 1.0 and removes the
    host entry.
  - **Every zoom input goes through this one path.** WebView2's built-in zoom
    control is turned off (`SetIsZoomControlEnabled(false)`) so nothing can
    bypass per-site memory, and Ctrl+wheel is caught by a small injected
    wheel listener (non-passive, `preventDefault` when `ctrlKey`) that posts a
    zoom-in/out message to the host, which then runs the normal zoom command.
    Touchpad/touchscreen pinch-zoom and the browser's own zoom UI are out of
    scope for 2.0.
  - Switching to an internal page does not alter stored memory. Toggling zoom
    shows a brief "110%" badge over the content; it fades out (reuse the
    animation timer).
  - Private windows keep zoom memory in memory only and never write
    `zoom.json`. **Ember tabs** follow the same rule: zoom changes there apply
    to that tab only, are never written to `zoom.json`, and vanish with the
    tab (they still read stored per-site values on navigation as above).

- **DevTools.** `F12` / `Ctrl+Shift+I` calls `OpenDevToolsWindow` on the active
  web view (WebView2 manages the window; closing/reopening is idempotent).
  Internal pages: no-op. Not intercepted from page content when the page
  itself handles F12? Accelerator keys still route through `key_to_cmd`, so
  this behaves like other browser shortcuts.

### 6.3 Quick Switcher (command palette)

- Opens with `Ctrl+Shift+P` as a centered modal panel hosted by the existing
  `menu` popup window (new popup kind) with its own EDIT at the top, a hint
  row, and a scrolling result list. It is usable entirely by keyboard and also
  by mouse (click a row, click outside or the close button to dismiss).
- **Sources** (recomputed when the query changes; cheap, all in memory):
  1. **Open tabs** — title + host, switches to that tab (also un-collapses
     its group).
  2. **Recently closed** — `self.closed`, restores the tab.
  3. **History** — newest first, title + URL, opens in a new tab (same as
     choosing a history row).
  4. **Bookmarks** — title + URL, opens in a new tab.
  5. **Commands** — New tab, New Ember tab, Private window, History,
     Bookmarks, Downloads, Extensions, Settings (and its sections), Toggle
     vertical tabs, Toggle bookmark bar, Sleep other tabs, Memory details,
     Find in page, Zoom in/out/reset, Print, Reader mode, Full screen,
     DevTools, Clear browsing data, Shields for this site, Reopen closed tab,
     Quit. Commands dispatch through existing `Ev`/`Cmd` paths.
- **Matching and ranking** (pure functions, unit-tested): case-insensitive
  substring first, then ordered subsequence match; shorter targets and
  earlier match positions rank higher; empty query shows top tabs, recently
  closed and a short command list in that order. Every result is a flat,
  navigable list grouped by section headers; Up/Down move, Enter runs,
  Esc closes. Optional prefixes: `>` limits to commands, `@` limits to open
  tabs. Maximum ~12 rows rendered, list scrolls to the selection.
- Result rows show glyph, title, dim subtitle (URL/host/shortcut), and the
  selected row uses the existing accent highlight. No fuzzy history search
  changes to the data; nothing is persisted (optionally the last few chosen
  commands may rank first later — out of scope).
- Switching to a tab from the palette is the same code path as clicking the
  tab. Opening a URL follows existing rules (`resolve`/new tab), and the
  palette closes before navigation. If the active web view has focus, opening
  the palette must not lose the page's state.

### 6.4 Shields

- **Site key.** Pure helpers in `store.rs` (or a small `shields.rs`):
  `site_key(url) -> Option<String>` = lowercase host, leading `www.` removed,
  port dropped, `None` for non-http(s); `shields_allowed(site, allowlist)`
  matching exact entry or any parent domain that is itself an entry (an
  allowlisted `example.com` covers `sub.example.com`; IP addresses match
  exactly). Entries are stored normalized.
- **State.** Settings gains `shields_off: Vec<String>` (serde default empty)
  with a modest cap and dedupe. Private-window allowlist changes work but
  live only in that window's memory and are never written to settings.
  **Ember tabs never change persistent state:** their Shields panel shows the
  state line and the per-page counter, but the per-site toggle is disabled
  with a one-line explanation ("Shields settings can't be changed in Ember
  tabs" — final wording in translations). They still honour the global switch
  and the saved allowlist.
- **Request blocking.** The `WebResourceRequested` handler
  (`engine.rs:352-380`) checks the live global flag and the active
  top-level site: if that site is allowed, no block and no count. The
  handler gets the top-level site for its own view (captured per-view cell
  updated from `SourceChanged`, or `web.Source()`); `ADBLOCK`/allowlist state
  lives in shared engine state updated by the app whenever settings or the
  active navigation changes, and the skip logic is a pure function that can
  be tested.
- **Cosmetic cleaner / YouTube + Spotify script.** `ADCLEAN` is injected per
  view (`engine.rs:434`). It must be a no-op on allowlisted sites: keep the
  allowlist snapshot in the injected script (checked against
  `location.hostname` with the same matching rule) and re-register the script
  when the allowlist changes (remove/re-add by script id), so a reload applies
  it. Global "adblock" off keeps its current behaviour and must also keep the
  allowlist irrelevant.
- **Per-page counter.** Replace the process-wide `BLOCK_COUNT` with a
  per-view counter exposed by the view (`blocked_on_page()`), reset when the
  view's main document changes; total across open tabs stays available for
  the home-page chip.
- **Toolbar entry.** On web pages in the address pill, left of the bookmark
  star, a shield glyph button with a small count badge when the page has
  blocked requests (and a slashed/dim look when Shields are off for the
  site). Click opens the Shields panel; the existing home-page shield chip
  keeps opening Settings.
- **Shields panel** (new popup kind, ~300 px wide, themed):
  - header: shield glyph + site host,
  - state line: "Shields are on for this site" / "off for this site",
  - "N requests blocked on this page",
  - toggle row "Block ads and trackers on this site" (per-site, flips the
    allowlist entry; toggling saves settings immediately, updates live engine
    state and reloads the active web tab so both network and cosmetic
    blocking apply; in private windows it only affects this session),
  - "Manage allowed sites and blocklist" → Settings section (Shields/Privacy),
    where the global switch, blocklist size and the allowed-sites list with
    remove buttons live.
- No changes to the blocklist contents in this release (same ~150 domains).

### 6.5 Clear browsing data

- Settings' clear-data action (and a Quick Switcher command) opens a new
  dialog: three toggle rows — **Browsing history** (Madify's history list and
  in-session recently-closed list), **Cookies and site data**, **Cached files**
  — with Clear / Cancel buttons, Cancel focused by default and disabled Clear
  until something is checked. All three start unchecked (nothing is deleted
  by accident).
- On confirm: history (if selected) is cleared locally through the existing
  history-clearing path. WebView2 work is a new engine function calling
  `ClearBrowsingData(kinds, handler)` with kinds built from the selection:
  cookies+site data → `ALL_SITE` plus `COOKIES` (verify exact coverage of the
  enum and document it in code), cache → `DISK_CACHE` (plus `CACHE_STORAGE`
  if it belongs there per the API docs). Existing `ClearBrowsingDataAll` is
  only used if the newer interface is unavailable (then all-or-nothing with a
  matching message). Requires a running engine; if none exists the dialog
  says so and only history can be cleared.
- The completion handler's HRESULT is checked. On success a short confirmation
  is shown naming what was cleared; on failure a message says what failed and
  what succeeded. The modal never claims success without the handler saying
  so.

### 6.6 History and Bookmarks

- **Search field** at the top of the History and Bookmarks internal pages
  (drawn by the page, backed by an auxiliary EDIT over it). Typing filters
  the visible list live, case-insensitively, matching title or URL; a clear
  (×) button and Esc clear the filter; "No matches" state when empty. The
  filter resets when leaving the page or switching tabs. Filtering helpers are
  pure and tested. (Ctrl+F on internal pages is not required to filter; the
  field is the mechanism.)
- **Bookmarks:**
  - Edit: row context menu gains "Edit bookmark"; the existing Add-bookmark
    dialog (`Kind::AddMark`) is reused in edit mode with fields prefilled and
    validated the same way as add (http/https URL; add scheme/`resolve` the
    same way add does). Enter saves, Esc cancels (via the input helper).
  - Delete: already exists (row menu + Del). Manual add stays.
  - Export: "Export bookmarks" action on the Bookmarks page and in the
    bookmark row/context where sensible; writes Netscape Bookmark HTML
    (`<!DOCTYPE NETSCAPE-Bookmark-file-1>`, one folder "Madify Bookmarks",
    `<A HREF>` + `ADD_DATE` + `<DD>`, HTML-escaped) through the existing save
    dialog to a chosen `.html` path; success/failure shown as a message.
    The exported file must import into Chrome/Edge (and into Madify's own
    importer — round-trip test using the existing parser in `shell.rs`).
  - Import stays as is (Chrome/Edge/Brave/Vivaldi/Opera profiles).
- **History:** search plus existing per-row delete / delete-all. No export.

### 6.7 Crash-safe persistence

New storage contract in `store.rs` (names and on-disk JSON stay compatible):

- `save` writes JSON to a unique temp file in the same folder, flushes it to
  disk (`sync_all`), then replaces the target atomically (`rename`, which on
  Windows replaces the existing file). Before replacing an existing valid
  target, the old target is copied to `{name}.bak` (best effort). Failure
  returns `Err` with context; callers no longer get a bare `bool`.
- `load` returns a richer result instead of `Option`: `Missing` (first run),
  `Ok(value)`, `Corrupt { quarantined_as }`, `Unavailable(io_error)`. On a
  parse error the file is renamed to `{name}.rusak-<unix-seconds>` (unique,
  never overwriting an earlier quarantine), then `{name}.bak` is tried; if it
  parses it is returned as `Recovered(value)` and will replace the main file
  on the next save. An IO error that is not "not found" is `Unavailable`.
- Callers: `Missing` → defaults as today; `Corrupt`/`Recovered` → use the
  recovered value or defaults and show a one-time notice after startup
  explaining what happened (plain language, via the existing message modal,
  and keep the quarantined file name in it); `Unavailable` → use defaults in
  memory but do not save that file for the rest of the session, with a notice,
  so a transient read failure cannot overwrite real data.
- Every persisted record type gets `#[serde(default)]` on its fields (or
  struct-level where appropriate) so missing keys in older/newer files never
  wipe data: `Bookmark`, `Visit`, `Group`, `SavedTab`, `Session`,
  `Settings`. After load, validate: history capped at `HISTORY_MAX`, session
  `active` clamped, tab group ids outside `1..=groups.len()` reset to 0,
  groups count bounded, bookmark URLs non-empty. Pure `sanitize` functions
  with tests.
- Settings and bookmarks that fail their immediate save are retried on the
  periodic/final `save_all` (dirty flags) and a failure is reported once.
- All write/load paths used by tests take a directory argument; tests use
  temp folders (`MADIFY_DATA` remains for manual runs). Tests cover roundtrip,
  `.bak` recovery, unique quarantine names, missing vs. unreadable
  distinction (where the platform allows simulating it), and old-format JSON
  with missing fields.

### 6.8 Safe state and engine edge cases

Small, targeted hardening that supports the goals:

- Session/state validation on load (6.7) and index-safe helpers: clamping in
  `activate`, `save_all`, and tab reorder instead of `len()-1` underflow or
  unchecked `self.tabs[...]` where a malformed saved session could reach them;
  a non-empty tab list invariant enforced at startup.
- `NewWindowRequested` URLs go through a scheme check (allow `http`, `https`,
  `about:blank`; reject `javascript:`, `file:`, `data:`-like schemes the same
  way `resolve` never produces them) before `Ev::OpenTab`.
- Windows logoff/shutdown (`WM_QUERYENDSESSION`/`WM_ENDSESSION`) saves data
  instead of showing a close confirmation modal; the modal quit confirmation
  stays for normal closing when downloads are active.
- `restart_engine` failure path: if re-creating the engine fails, tabs keep
  their state and show the existing error page/recovery rather than going
  silently blank.

### 6.9 Update and extension housekeeping

- **HTTP (`google.rs::http_max`)**: redirects stay WinHTTP's job. Its default
  policy (`WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP`) already
  follows HTTPS→HTTPS redirects such as GitHub's release-asset redirect and
  refuses HTTPS→HTTP downgrades, so `http_max` is **not** rewritten into a
  manual redirect loop; it only gains an explicit `Madify/<version>`
  User-Agent header on the API call (WinHTTP's session agent already says
  Madify) and keeps its per-request size cap and TLS validation. The existing
  mock-server test gains a redirect case (302 to another path on the mock
  server) so reliance on that policy is locked in.
- **Update (`update.rs`, `app.rs`)**: the trusted-host check stays **only on
  the release URL from the GitHub API** (`https://github.com/<repo>/
  releases/download/...`); redirect hops may land on any HTTPS host (GitHub's
  asset CDN is outside the github.com prefix, and WinHTTP refuses any
  HTTPS→HTTP hop). The SHA-256 taken from the API response is the integrity
  anchor: digest must be `sha256:` + 64 hex chars; download into a fresh
  per-run directory under `%TEMP%` with exclusive creation; after download
  verify SHA-256; immediately before launching the installer hash the file
  again and abort with a message if it differs; remove the temp directory on
  any failure. The `MADIFY_UJI_UPDATE` test override is compiled only under
  `cfg(test)`.
- **Extensions (`crx.rs`)**: before extracting, list the archive and reject
  it if entry count, any entry size, total uncompressed size, or CRX download
  size exceed fixed caps (documented constants, e.g. 5,000 entries, 64 MB
  total); reject entries with absolute paths or `..` components; extract only
  into a fresh temp folder, then swap into place and remove the temp folder on
  every failure path. Unit tests build tiny tar/CRX fixtures in memory/temp
  and assert rejection.

### 6.10 Quality gate, docs, release

- **Build script fix found while verifying the baseline:** `build.ps1` puts
  `--remap-path-prefix=$PSScriptRoot=madify` into `RUSTFLAGS` unquoted, so
  rustc's whitespace split breaks whenever the repo path contains a space
  (this working copy lives under `Default Project`). Cargo's `RUSTFLAGS`
  splitting does not honor quotes inside values, so fix `build.ps1` to pass
  the flags through `CARGO_ENCODED_RUSTFLAGS` (unit-separator joined; clear
  `RUSTFLAGS`) instead, and check `build-msix.ps1` for the same issue. The
  script must verify the directory really contains spaces.
- Add `rustfmt.toml` matching the existing style closely (few format-only
  diffs), `rust-toolchain.toml` (stable), and `.github/workflows/ci.yml`
  for `windows-latest`: `cargo fmt --check`, `cargo clippy --workspace
  --all-targets -- -D warnings`, `cargo test --workspace`, `.\build.ps1`.
  Fix or narrowly allow existing lints so the baseline is green; note that CI
  only runs once the fork is pushed to GitHub.
- Tests: add unit tests next to the code following the existing Indonesian
  test naming style for: shortcut table/map, site key + allowlist + shields
  decision, zoom map/apply rules and storage, palette matching/ranking/
  grouping, history/bookmark filtering, bookmark HTML export + round-trip
  through the importer, storage contract (6.7), URL scheme check, update
  digest/hash helpers, CRX limits. Engine/UI interaction is covered by the
  manual checklist.
- Manual smoke checklist (built exe, separate `MADIFY_DATA` test folder so the
  user's real profile is untouched):
  1. Ctrl+A / right-click menu / word delete in the address bar; mouse click,
     typing, suggestions, paste-and-go still work.
  2. Enter/Esc in Add bookmark, Edit bookmark, Rename group.
  3. Ctrl+F find with counts, next/previous, Esc; Ctrl+P opens print UI.
  4. Zoom via shortcuts and menu, per-site memory after reload and restart,
     badge appears, reset works.
  5. F12 opens DevTools.
  6. Quick Switcher: tabs, history, bookmarks, commands, prefixes, mouse,
     arrow keys, Esc.
  7. Shields: counter rises on a site with ads, allowlisting stops blocking
     after reload, persists after restart, removable in Settings; home chip
     total is sensible.
  8. Clear data: each combination, cancel default, failure message path
     (where simulatable), history cleared only when selected.
  9. History/Bookmarks search, bookmark edit, export to HTML and import into
     Madify; check the HTML opens in Chrome/Edge if available.
  10. Corrupt a copy of `riwayat.json`/`bookmark.json` in the test folder:
      quarantine file created, backup restored or defaults used, notice shown.
  11. Update check does not crash and reports failure cleanly offline;
      download path with redirects verified by unit tests (a live update is
      not published in this work).
  12. Size check against baseline; Private window smoke; session restore and
      normal quit still work.
- Release docs: bump version to 2.0.0 in `Cargo.toml` and brand it "Madify
  2.0 Forge" in the About/version string (binary, data folder, mutex and
  update repo stay "Madify" for in-place upgrades); update source README
  (features, shortcuts, project layout for new files), docs repo README
  feature list, shortcut table and CHANGELOG entry; translations for every
  new string in all four languages. Screenshots are refreshed only if the
  owner wants them.

## 7. Build order

1. **Baseline** — branch, record baseline `.\build.ps1 -Test` result and exe
   sizes; add `rustfmt.toml`/toolchain pin.
2. **Input & basics** — input helper, Ctrl+A, context menu, dialog
   Enter/Esc; shortcut table; Ctrl+F find bar; Ctrl+P; zoom shortcuts with
   per-site memory; DevTools. (6.1, 6.2)
3. **Storage trust** — store contract, serde defaults, sanitize, dirty-retry,
   startup notices. (6.7, 6.8) — early, because Shields and zoom persist new
   data.
4. **Pro features** — Quick Switcher, Shields, granular clear data. (6.3–6.5)
5. **History/Bookmarks** — search, bookmark edit, export. (6.6)
6. **Housekeeping** — updater, CRX limits, NewWindow scheme check, logoff
   saving. (6.8, 6.9)
7. **Gate & release** — tests, CI workflow, lint/format pass, manual smoke
   checklist, docs/version/translations. (6.10)

Each step must leave the tree building and the tests green before the next
starts.

## 8. Left to the builder

- Exact visuals (spacing, glyphs, widths) of the find bar, Shields panel,
  Quick Switcher, clear-data dialog and zoom badge, following existing
  drawing helpers and theme tokens; exact wording/translations of new strings.
- Whether Ctrl+Backspace/Delete already work in the stock edition; add
  handling only if missing.
- Which exact `COREWEBVIEW2_BROWSING_DATA_KINDS` combination matches each
  checkbox (verify against the SDK docs) and the same for the Find options.
- The mechanism for refreshing the injected cosmetic-cleaner script when the
  allowlist changes (remove/re-add by script id is the expected approach).
- How per-view blocked counts are plumbed to the app (cell captured by the
  request handler and read through the view) and when the counter resets.
- Notice presentation for storage recovery (existing message modal at startup
  is the expected approach) and palette row data structures.
- Internal function/field names, module split for the new pure helpers, and
  test organization.
