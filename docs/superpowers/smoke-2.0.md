# Madify 2.0 "Forge" — manual smoke checklist

> **Status:** passed manually by the user on 2026-12-22 (Madify 2.0.0, Windows 11).

Run against a throwaway data folder so real history and settings stay untouched:

```powershell
$env:MADIFY_DATA = "$env:TEMP\madify-smoke"
.\build.ps1
.\dist\Madify.exe
```

## Address bar and text fields

- [ ] Ctrl+A in the address bar selects the whole address; typing replaces it.
- [ ] Right-click in the address bar: Urungkan/Potong/Salin are greyed on empty text, Tempel is greyed with an empty clipboard, Pilih semua always works with text.
- [ ] Copy, cut, paste and delete from that menu behave like the keyboard.
- [ ] Ctrl+Backspace deletes the previous word; Ctrl+Delete the next one; both are safe at the start/end and with a selection.
- [ ] Add bookmark dialog: Ctrl+A in both fields; Enter saves; Esc cancels; clicking outside still works.
- [ ] Rename group dialog: Enter saves, Esc cancels.

## Shortcuts

- [ ] Settings → Pintasan lists exactly the bindings that work (`cargo test -p madify tabel_pintasan` also enforces it).
- [ ] Ctrl+P opens the print dialog on a web page.
- [ ] F12 and Ctrl+Shift+I open DevTools.

## Find in page

- [ ] Ctrl+F opens the bar at the page's top right; typing shows `n/total`.
- [ ] Enter / F3 go to the next match, Shift+Enter / Shift+F3 to the previous one.
- [ ] Esc closes the bar and returns focus to the page.
- [ ] Empty query clears the count; a term with no matches says no results.
- [ ] Switching tabs, reloading, or leaving the page closes the bar.

## Zoom per site

- [ ] Ctrl+=, Ctrl+-, Ctrl+0 change the zoom and show a badge; Ctrl+wheel over a page does the same.
- [ ] Zoom site A, go to site B: B is 100%. Go back to A: A keeps its zoom.
- [ ] `zoom.json` lists A only while A is not 100%.
- [ ] An Ember tab zooms but never writes `zoom.json`.
- [ ] A private window zooms but never writes `zoom.json`.

## Shields

- [ ] The shield in the address bar opens the panel with host, blocked count, and the on/off button.
- [ ] Turning it off reloads the page, and the site appears under "Situs yang dibebaskan" in Settings → Privasi.
- [ ] Removing it there turns blocking back on for that site.
- [ ] An Ember tab shows the state but explains that it is not saved.
- [ ] Cosmetic ad cleanup stops on an allowed site after reload.

## Clear browsing data

- [ ] Settings → Privasi → Hapus data opens the picker with nothing checked and Batal focused.
- [ ] "Hapus data" does nothing until one box is checked.
- [ ] History only clears history; cookies log you out of sites; cache only clears cache.
- [ ] A result message appears, and a failure is reported instead of silently ignored.

## Quick switcher

- [ ] Ctrl+Shift+P opens the centered palette with tabs, closed tabs, history, bookmarks and commands.
- [ ] Typing filters with fuzzy matching; `>` shows commands only; `@` shows tabs only.
- [ ] Up/Down move the selection, Enter opens it, Esc closes.
- [ ] Clicking a row opens it; clicking outside closes the palette.

## Lists

- [ ] History and Bookmarks pages show a search field; typing filters rows live.
- [ ] The X button or Esc clears the filter and returns focus to the page.
- [ ] A query with no matches shows "No results".
- [ ] Right-click a bookmark → Ubah bookmark edits its title and URL; a duplicate URL is not added.
- [ ] Settings → Umum → Ekspor bookmark writes an HTML file that another browser can import.

## Data trust

- [ ] Corrupt a data JSON (write `{rusak` into `bookmark.json`), start Madify: a notice appears once, a `bookmark.json.rusak-*` copy is kept, and the app still starts.
- [ ] After any save, `bookmark.json.bak` holds the previous version.
- [ ] Filling the disk (or making the data folder read-only) shows one warning and retries later instead of crashing.
- [ ] Logging out of Windows with tabs open saves history and the session without a dialog.

## General

- [ ] Existing browsing, tabs, menus, popups, downloads, extensions still work.
- [ ] `Madify.exe` stays under 1,350 KB.
