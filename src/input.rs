//! Subclass untuk kotak `EDIT` (alamat, dialog, pencarian): Pilih semua, hapus kata, menu klik kanan, dan Enter/Esc.
use crate::app::{post, Ev};
use crate::lang::tr;
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
use windows::Win32::UI::Controls::{EM_CANUNDO, EM_GETSEL, EM_REPLACESEL, EM_SETSEL, EM_UNDO};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Role {
    Address = 1,
    Dialog = 2,
    Find = 3,
    Switch = 4,
    ListEdit = 5,
}

#[derive(Clone, Copy)]
pub struct EditState {
    pub can_undo: bool,
    pub has_sel: bool,
    pub has_text: bool,
    pub can_paste: bool,
}

const SUB_ID: usize = 0x4D44_4950;
const CF_UNICODETEXT: u32 = 13;

/// Rentang UTF-16 yang dihapus oleh Ctrl+Backspace atau Ctrl+Delete.
pub fn word_delete(text: &[u16], start: usize, end: usize, backwards: bool) -> (usize, usize) {
    let n = text.len();
    let (a, b) = (start.min(end).min(n), start.max(end).min(n));
    if a != b {
        return (a, b);
    }
    if backwards {
        let mut i = a;
        while i > 0 && !is_word_char(text[i - 1]) {
            i -= 1;
        }
        while i > 0 && is_word_char(text[i - 1]) {
            i -= 1;
        }
        (i, a)
    } else {
        let mut i = a;
        if i < n && is_word_char(text[i]) {
            while i < n && is_word_char(text[i]) {
                i += 1;
            }
            while i < n && matches!(text[i], 0x20 | 0x09) {
                i += 1;
            }
        } else {
            while i < n && !is_word_char(text[i]) {
                i += 1;
            }
        }
        (a, i)
    }
}

/// Butir menu konteks aktif: Urungkan, Potong, Salin, Tempel, Hapus, Pilih semua.
pub fn menu_enabled(state: EditState) -> [bool; 6] {
    [state.can_undo, state.has_sel, state.has_sel, state.can_paste, state.has_sel, state.has_text]
}

pub fn attach(hwnd: HWND, role: Role) {
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(edit_proc), SUB_ID, role as usize);
    }
}

fn is_word_char(u: u16) -> bool {
    char::from_u32(u as u32).is_some_and(|c| c.is_alphanumeric() || c == '_')
}

fn read_text(hwnd: HWND) -> Vec<u16> {
    unsafe {
        let n = GetWindowTextLengthW(hwnd).max(0) as usize;
        if n == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u16; n + 1];
        let got = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
        buf.truncate(got);
        buf
    }
}

fn get_sel(hwnd: HWND) -> (usize, usize) {
    let (mut a, mut b) = (0u32, 0u32);
    unsafe {
        let _ = SendMessageW(hwnd, EM_GETSEL, Some(WPARAM(&mut a as *mut _ as usize)), Some(LPARAM(&mut b as *mut _ as isize)));
    }
    (a as usize, b as usize)
}

unsafe fn show_menu(hwnd: HWND, lparam: LPARAM) {
    let can_undo = SendMessageW(hwnd, EM_CANUNDO, None, None).0 != 0;
    let (a, b) = get_sel(hwnd);
    let has_sel = a != b;
    let has_text = GetWindowTextLengthW(hwnd) > 0;
    let can_paste = IsClipboardFormatAvailable(CF_UNICODETEXT).is_ok();
    let en = menu_enabled(EditState { can_undo, has_sel, has_text, can_paste });

    let Ok(menu) = CreatePopupMenu() else { return };
    let labels = ["Urungkan", "Potong", "Salin", "Tempel", "Hapus", "Pilih semua"];
    for (i, label) in labels.iter().enumerate() {
        if i == 1 || i == 5 {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        }
        let flags = if en[i] { MF_STRING } else { MF_STRING | MF_GRAYED };
        let text = HSTRING::from(tr(label));
        let _ = AppendMenuW(menu, flags, i + 1, &text);
    }

    let (mut x, mut y) = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
    if x == -1 && y == -1 {
        let mut r = RECT::default();
        let _ = GetWindowRect(hwnd, &mut r);
        x = (r.left + r.right) / 2;
        y = (r.top + r.bottom) / 2;
    }

    let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, x, y, Some(0), hwnd, None).0 as usize;
    let _ = DestroyMenu(menu);
    match picked {
        1 => {
            let _ = SendMessageW(hwnd, EM_UNDO, None, None);
        }
        2 => {
            let _ = SendMessageW(hwnd, WM_CUT, None, None);
        }
        3 => {
            let _ = SendMessageW(hwnd, WM_COPY, None, None);
        }
        4 => {
            let _ = SendMessageW(hwnd, WM_PASTE, None, None);
        }
        5 => {
            let _ = SendMessageW(hwnd, WM_CLEAR, None, None);
        }
        6 => {
            let _ = SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
        _ => {}
    }
}

unsafe extern "system" fn edit_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, data: usize) -> LRESULT {
    match msg {
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(edit_proc), SUB_ID);
            return DefSubclassProc(hwnd, msg, wp, lp);
        }
        WM_CONTEXTMENU => {
            show_menu(hwnd, lp);
            return LRESULT(0);
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = VIRTUAL_KEY(wp.0 as u16);
            let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
            let alt = GetKeyState(VK_MENU.0 as i32) < 0;
            if ctrl && !alt && vk == VK_A {
                let _ = SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                return LRESULT(0);
            }
            if ctrl && !alt && (vk == VK_BACK || vk == VK_DELETE) {
                let text = read_text(hwnd);
                let (s, e) = get_sel(hwnd);
                let (a, b) = word_delete(&text, s, e, vk == VK_BACK);
                if a != b {
                    let _ = SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(a)), Some(LPARAM(b as isize)));
                    let empty = [0u16];
                    let _ = SendMessageW(hwnd, EM_REPLACESEL, Some(WPARAM(1)), Some(LPARAM(empty.as_ptr() as isize)));
                }
                return LRESULT(0);
            }
            if data == Role::Dialog as usize && matches!(vk, VK_RETURN | VK_ESCAPE) {
                post(Ev::DlgKey(vk.0));
                return LRESULT(0);
            }
            if data == Role::Find as usize && matches!(vk, VK_RETURN | VK_ESCAPE | VK_F3) {
                post(Ev::FindKey(vk.0));
                return LRESULT(0);
            }
            if data == Role::Switch as usize && matches!(vk, VK_UP | VK_DOWN | VK_RETURN | VK_ESCAPE | VK_TAB) {
                post(Ev::SwitchKey(vk.0));
                return LRESULT(0);
            }
            if data == Role::ListEdit as usize && vk == VK_ESCAPE {
                post(Ev::ListEsc);
                return LRESULT(0);
            }
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16s(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn hapus_kata() {
        let t = u16s("hello world");
        assert_eq!(word_delete(&t, 11, 11, true), (6, 11));
        assert_eq!(word_delete(&t, 5, 5, true), (0, 5));
        assert_eq!(word_delete(&t, 0, 0, true), (0, 0));
        assert_eq!(word_delete(&t, 0, 0, false), (0, 6));
        assert_eq!(word_delete(&t, 11, 11, false), (11, 11));
        assert_eq!(word_delete(&t, 2, 5, true), (2, 5));
        assert_eq!(word_delete(&[], 0, 0, true), (0, 0));
        assert_eq!(word_delete(&[], 0, 0, false), (0, 0));
    }

    #[test]
    fn menu_sesuai_keadaan() {
        let kosong = EditState { can_undo: false, has_sel: false, has_text: false, can_paste: false };
        assert_eq!(menu_enabled(kosong), [false; 6]);

        let penuh = EditState { can_undo: true, has_sel: true, has_text: true, can_paste: true };
        assert_eq!(menu_enabled(penuh), [true; 6]);

        let tanpa_pilih = EditState { can_undo: true, has_sel: false, has_text: true, can_paste: false };
        assert_eq!(menu_enabled(tanpa_pilih), [true, false, false, false, false, true]);
    }
}
