//DESCRIPTION shows Apple property lists (binary and XML .plist) as readable text; Total Commander lister plugin
//DEPS plist:1 windows-sys:0.59:Win32_Foundation,Win32_Graphics_Gdi,Win32_System_LibraryLoader,Win32_UI_WindowsAndMessaging,Win32_UI_Input_KeyboardAndMouse,Win32_UI_Controls
//OUTPUT ${NAME}.wlx64
//PACKAGE ${NAME}.zip
//FILE pluginst.inf [plugininstall]
//FILE pluginst.inf description=${NAME} - ${DESCRIPTION}
//FILE pluginst.inf type=wlx
//FILE pluginst.inf file=${NAME}.wlx
//FILE pluginst.inf defaultdir=${NAME}
//FILE pluginst.inf version=${VERSION}
//ICON <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
//ICON <path d="M7 2h13l6 6v22H7z" fill="#f4f6fa" stroke="#3b4a63" stroke-width="1.5"/>
//ICON <path d="M20 2v6h6" fill="#dfe5ef" stroke="#3b4a63" stroke-width="1.5"/>
//ICON <rect x="10" y="12" width="5" height="2" fill="#3a7bd5"/><rect x="16" y="12" width="7" height="2" fill="#8a96a8"/>
//ICON <rect x="12" y="17" width="5" height="2" fill="#3a7bd5"/><rect x="18" y="17" width="5" height="2" fill="#8a96a8"/>
//ICON <rect x="12" y="22" width="5" height="2" fill="#3a7bd5"/><rect x="18" y="22" width="4" height="2" fill="#8a96a8"/>
//ICON </svg>

//! plistview - Total Commander lister plugin (WLX) that shows Apple property lists (`.plist`, binary `bplist00`
//! or XML) as an indented key: value tree, with embedded binary plists (NSKeyedArchiver blobs) opened inline.
//!
//! An rbang script that builds a DLL (`#![crate_type = "cdylib"]`); pluginst.inf and the icon are inline above:
//!   rbang build plistview.rs                       # plistview.wlx64 and the install package plistview.zip
//!   rbang test plistview.rs                        # unit tests
//!   rbang test plistview.rs --ignored --nocapture  # opens the viewer window on a sample plist
#![crate_type = "cdylib"]

const VERSION: &str = "0.1.0";

/// The full version from the builder (rbang, scoopix); a plain rustc or cargo build shows VERSION alone.
fn full_version() -> &'static str {
    option_env!("SCRIPT_VERSION").unwrap_or(VERSION)
}

/// Property list -> readable text.
mod render {
    use plist::Value;
    use std::path::Path;

    /// The text the viewer shows, or None when the file is not a property list (Total Commander then tries the
    /// next viewer).
    pub fn file(path: &Path) -> Option<String> {
        let bytes = std::fs::read(path).ok()?;
        let value = Value::from_reader(std::io::Cursor::new(&bytes)).ok()?;
        let kind = if bytes.starts_with(b"bplist00") { "binary plist (bplist00)" } else { "XML plist" };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mut out = format!("{name}  -  {kind}, {} bytes  -  plistview {}\n", bytes.len(), crate::full_version());
        if value.as_dictionary().is_some_and(|d| d.contains_key("$archiver")) {
            out.push_str("NSKeyedArchiver archive: $top points into $objects by UID(n), the index in $objects\n");
        }
        out.push('\n');
        value_into(&value, 0, &mut out);
        Some(out)
    }

    /// A value that fits on one line, or None for dictionaries, arrays and embedded plists.
    fn scalar(v: &Value) -> Option<String> {
        Some(match v {
            Value::String(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r")),
            Value::Integer(i) => i.to_string(),
            Value::Real(r) => r.to_string(),
            Value::Boolean(b) => b.to_string(),
            Value::Date(d) => d.to_xml_format(),
            Value::Uid(u) => format!("UID({})", u.get()),
            Value::Data(d) if embedded(d).is_some() => return None,
            Value::Data(d) => data(d),
            Value::Dictionary(d) if d.is_empty() => "{}".into(),
            Value::Array(a) if a.is_empty() => "[]".into(),
            Value::Dictionary(_) | Value::Array(_) => return None,
            _ => "?".into(),
        })
    }

    /// A binary plist stored as data inside a plist (common in NSKeyedArchiver blobs and preferences).
    fn embedded(d: &[u8]) -> Option<Value> {
        if d.starts_with(b"bplist00") { Value::from_reader(std::io::Cursor::new(d)).ok() } else { None }
    }

    /// Data: as text when it is printable UTF-8, else its size and the first bytes in hex.
    pub fn data(d: &[u8]) -> String {
        if let Ok(s) = std::str::from_utf8(d) {
            if !s.is_empty() && s.chars().all(|c| !c.is_control() || c == '\n' || c == '\t') {
                return format!("<data {} bytes, text> \"{}\"", d.len(), s.replace('\n', "\\n"));
            }
        }
        let hex: Vec<String> = d.iter().take(32).map(|b| format!("{b:02x}")).collect();
        let more = if d.len() > 32 { " ..." } else { "" };
        format!("<data {} bytes> {}{more}", d.len(), hex.join(" "))
    }

    fn value_into(v: &Value, indent: usize, out: &mut String) {
        let pad = " ".repeat(indent);
        match v {
            Value::Dictionary(d) => {
                for (k, v) in d {
                    match scalar(v) {
                        Some(s) => out.push_str(&format!("{pad}{k}: {s}\n")),
                        None => {
                            out.push_str(&format!("{pad}{k}:{}\n", nested_note(v)));
                            value_into(v, indent + 2, out);
                        }
                    }
                }
            }
            Value::Array(a) => {
                for (i, v) in a.iter().enumerate() {
                    match scalar(v) {
                        Some(s) => out.push_str(&format!("{pad}[{i}] {s}\n")),
                        None => {
                            out.push_str(&format!("{pad}[{i}]{}\n", nested_note(v)));
                            value_into(v, indent + 2, out);
                        }
                    }
                }
            }
            Value::Data(d) => match embedded(d) {
                Some(inner) => value_into(&inner, indent, out),
                None => out.push_str(&format!("{pad}{}\n", data(d))),
            },
            other => out.push_str(&format!("{pad}{}\n", scalar(other).unwrap_or_default())),
        }
    }

    fn nested_note(v: &Value) -> String {
        match v {
            Value::Dictionary(d) => format!("  ({} keys)", d.len()),
            Value::Array(a) => format!("  ({} items)", a.len()),
            Value::Data(d) => format!("  (embedded binary plist, {} bytes)", d.len()),
            _ => String::new(),
        }
    }

    /// Windows edit controls need CRLF.
    pub fn crlf(s: &str) -> String {
        s.replace('\n', "\r\n")
    }
}

/// The lister window: a read-only edit control with a fixed font, keys Lister needs passed on to it.
mod window {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{CLEARTYPE_QUALITY, CreateFontW, DEFAULT_CHARSET, FF_MODERN, FIXED_PITCH, FW_NORMAL};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Controls::{EM_GETSEL, EM_SCROLLCARET, EM_SETLIMITTEXT, EM_SETSEL};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_F2, VK_F7};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    use windows_sys::w;

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn font() -> isize {
        static FONT: OnceLock<isize> = OnceLock::new();
        // SAFETY: creates one GDI font for all viewer windows; kept for the life of the plugin.
        *FONT.get_or_init(|| unsafe {
            CreateFontW(-14, 0, 0, 0, FW_NORMAL as i32, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, (FIXED_PITCH | FF_MODERN) as u32, w!("Consolas")) as isize
        })
    }

    /// Keys a read-only text view doesn't use but Lister does (close, next/previous file, view modes, search).
    fn for_lister(key: u32) -> bool {
        key == u32::from(VK_ESCAPE)
            || key == u32::from(VK_F2)
            || key == u32::from(VK_F7)
            || matches!(char::from_u32(key), Some('N' | 'P' | '1'..='7'))
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        // SAFETY: GWLP_USERDATA holds the edit control's own window procedure, stored in create().
        unsafe {
            let ctrl = GetKeyState(0x11) < 0; // VK_CONTROL: Ctrl+A, Ctrl+C stay in the edit control
            if (msg == WM_KEYDOWN || msg == WM_CHAR) && !ctrl {
                let key = if msg == WM_CHAR { (wparam as u8).to_ascii_uppercase() as u32 } else { wparam as u32 };
                if for_lister(key) {
                    if msg == WM_KEYDOWN {
                        PostMessageW(GetParent(hwnd), msg, wparam, lparam);
                    }
                    return 0;
                }
            }
            let old: WNDPROC = std::mem::transmute(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
            CallWindowProcW(old, hwnd, msg, wparam, lparam)
        }
    }

    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;

    /// The viewer for `text` inside Lister's window `parent`; wraps lines when `wrap`.
    pub fn create(parent: HWND, text: &str, wrap: bool) -> HWND {
        // SAFETY: plain Win32 window creation on Lister's thread; the window belongs to Lister's window.
        unsafe {
            let mut rect: RECT = std::mem::zeroed();
            GetClientRect(parent, &mut rect);
            let mut style = WS_CHILD | WS_VISIBLE | WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL | ES_NOHIDESEL) as u32;
            if !wrap {
                style |= WS_HSCROLL | ES_AUTOHSCROLL as u32;
            }
            let edit = CreateWindowExW(
                0,
                w!("EDIT"),
                std::ptr::null(),
                style,
                0,
                0,
                rect.right - rect.left,
                rect.bottom - rect.top,
                parent,
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
            if edit.is_null() {
                return edit;
            }
            SendMessageW(edit, WM_SETFONT, font() as usize, 1);
            SendMessageW(edit, EM_SETLIMITTEXT, 0, 0);
            let text = wide(text);
            SetWindowTextW(edit, text.as_ptr());
            let old = SetWindowLongPtrW(edit, GWLP_WNDPROC, proc as *const () as isize);
            SetWindowLongPtrW(edit, GWLP_USERDATA, old);
            edit
        }
    }

    /// The window's text as UTF-16.
    pub fn text(edit: HWND) -> Vec<u16> {
        // SAFETY: the buffer is sized from GetWindowTextLengthW plus the terminator.
        unsafe {
            let len = GetWindowTextLengthW(edit).max(0) as usize;
            let mut buf = vec![0u16; len + 1];
            let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
            buf.truncate(n);
            buf
        }
    }

    pub fn selection(edit: HWND) -> (usize, usize) {
        let (mut start, mut end) = (0u32, 0u32);
        // SAFETY: EM_GETSEL writes two DWORDs.
        unsafe { SendMessageW(edit, EM_GETSEL, &mut start as *mut u32 as usize, &mut end as *mut u32 as isize) };
        (start as usize, end as usize)
    }

    pub fn select(edit: HWND, start: usize, end: usize) {
        // SAFETY: plain messages to our edit control.
        unsafe {
            SendMessageW(edit, EM_SETSEL, start, end as isize);
            SendMessageW(edit, EM_SCROLLCARET, 0, 0);
        }
    }
}

/// Text search the way Lister asks for it (F7, then F3 / Shift+F3 to repeat).
mod search {
    pub const FIRST: i32 = 1;
    pub const MATCH_CASE: i32 = 2;
    pub const WHOLE_WORDS: i32 = 4;
    pub const BACKWARDS: i32 = 8;

    fn fold(c: u16, case: bool) -> u16 {
        if case {
            return c;
        }
        char::from_u32(u32::from(c))
            .and_then(|ch| {
                let mut l = ch.to_lowercase();
                match (l.next(), l.next()) {
                    (Some(one), None) if (one as u32) <= 0xFFFF => Some(one as u32 as u16),
                    _ => None,
                }
            })
            .unwrap_or(c)
    }

    fn word(c: u16) -> bool {
        char::from_u32(u32::from(c)).is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
    }

    /// The (start, end) of the next match in `text`, searching from `from` (forwards) or before it (backwards).
    pub fn find(text: &[u16], needle: &[u16], from: usize, flags: i32) -> Option<(usize, usize)> {
        if needle.is_empty() || needle.len() > text.len() {
            return None;
        }
        let case = flags & MATCH_CASE != 0;
        let at = |i: usize| {
            text[i..i + needle.len()].iter().zip(needle).all(|(a, b)| fold(*a, case) == fold(*b, case))
                && (flags & WHOLE_WORDS == 0
                    || ((i == 0 || !word(text[i - 1])) && (i + needle.len() == text.len() || !word(text[i + needle.len()]))))
        };
        let last = text.len() - needle.len();
        let hit = if flags & BACKWARDS != 0 {
            (0..=from.min(last + 1).saturating_sub(1).min(last)).rev().find(|&i| at(i) && i < from)
        } else {
            (from.min(last + 1)..=last).find(|&i| at(i))
        };
        hit.map(|i| (i, i + needle.len()))
    }
}

/// The exported Lister plugin interface (listplug.h).
mod wlx {
    use crate::{render, search, window};
    use std::ffi::{CStr, c_char};
    use std::panic::catch_unwind;
    use std::path::PathBuf;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Controls::EM_SETSEL;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, SendMessageW, WM_COPY};

    const LISTPLUGIN_OK: i32 = 0;
    const LISTPLUGIN_ERROR: i32 = 1;
    const LCP_WRAPTEXT: i32 = 1;
    const LC_COPY: i32 = 1;
    const LC_SELECTALL: i32 = 4;

    /// Any .plist, and any file that starts with the binary plist signature.
    pub const DETECT: &str = r#"EXT="PLIST" | ([0]="b" & [1]="p" & [2]="l" & [3]="i" & [4]="s" & [5]="t" & [6]="0" & [7]="0")"#;

    fn from_wide(p: *const u16) -> PathBuf {
        if p.is_null() {
            return PathBuf::new();
        }
        // SAFETY: Total Commander passes a NUL-terminated UTF-16 path.
        let s = unsafe {
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            std::slice::from_raw_parts(p, n)
        };
        PathBuf::from(String::from_utf16_lossy(s))
    }

    fn load(parent: HWND, path: PathBuf, flags: i32) -> HWND {
        catch_unwind(|| match render::file(&path) {
            Some(text) => window::create(parent, &render::crlf(&text), flags & LCP_WRAPTEXT != 0),
            None => std::ptr::null_mut(),
        })
        .unwrap_or(std::ptr::null_mut())
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ListLoadW(parent: HWND, file: *const u16, flags: i32) -> HWND {
        load(parent, from_wide(file), flags)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ListLoad(parent: HWND, file: *const c_char, flags: i32) -> HWND {
        if file.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: Total Commander passes a NUL-terminated ANSI path.
        let path = unsafe { CStr::from_ptr(file) }.to_string_lossy().into_owned();
        load(parent, PathBuf::from(path), flags)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ListCloseWindow(list: HWND) {
        // SAFETY: the window was created by ListLoad(W).
        let _ = catch_unwind(|| unsafe { DestroyWindow(list) });
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ListGetDetectString(out: *mut c_char, maxlen: i32) {
        let _ = catch_unwind(|| {
            let bytes = DETECT.as_bytes();
            if out.is_null() || maxlen <= 0 {
                return;
            }
            let n = bytes.len().min(maxlen as usize - 1);
            // SAFETY: Total Commander gives a buffer of maxlen bytes.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), out as *mut u8, n);
                *out.add(n) = 0;
            }
        });
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ListSearchTextW(list: HWND, needle: *const u16, flags: i32) -> i32 {
        catch_unwind(|| {
            let needle: Vec<u16> = from_wide(needle).to_string_lossy().encode_utf16().collect();
            let text = window::text(list);
            let (start, end) = window::selection(list);
            let from = match (flags & search::FIRST != 0, flags & search::BACKWARDS != 0) {
                (true, false) => 0,
                (true, true) => text.len(),
                (false, false) => end,
                (false, true) => start,
            };
            match search::find(&text, &needle, from, flags) {
                Some((s, e)) => {
                    window::select(list, s, e);
                    LISTPLUGIN_OK
                }
                None => LISTPLUGIN_ERROR,
            }
        })
        .unwrap_or(LISTPLUGIN_ERROR)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ListSendCommand(list: HWND, command: i32, _parameter: i32) -> i32 {
        catch_unwind(|| {
            // SAFETY: standard edit control messages.
            unsafe {
                match command {
                    LC_COPY => drop(SendMessageW(list, WM_COPY, 0, 0)),
                    LC_SELECTALL => drop(SendMessageW(list, EM_SETSEL, 0, -1)),
                    _ => return LISTPLUGIN_ERROR,
                }
            }
            LISTPLUGIN_OK
        })
        .unwrap_or(LISTPLUGIN_ERROR)
    }
}

#[cfg(test)]
mod tests {
    use plist::{Dictionary, Value};
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("plistview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    fn sample() -> Value {
        let mut inner = Dictionary::new();
        inner.insert("#myshelves".into(), Value::from("My Shelves"));
        let mut embedded = Vec::new();
        Value::Dictionary(inner.clone()).to_writer_binary(&mut embedded).unwrap();
        let mut d = Dictionary::new();
        d.insert("cloudProvider".into(), Value::from("dropbox"));
        d.insert("numberOfAppLaunches".into(), Value::from(2u64));
        d.insert("syncNewerBooksThisTime".into(), Value::from(true));
        d.insert("columns".into(), Value::Dictionary(inner));
        d.insert("recent".into(), Value::Array(vec![Value::from("a.epub"), Value::from(1.5)]));
        d.insert("blob".into(), Value::Data(vec![0, 1, 2, 255]));
        d.insert("archived".into(), Value::Data(embedded));
        Value::Dictionary(d)
    }

    #[test]
    fn a_binary_plist_reads_as_an_indented_tree() {
        let path = temp("prefs.plist");
        sample().to_file_binary(&path).unwrap();
        let text = crate::render::file(&path).unwrap();
        assert!(text.starts_with("prefs.plist  -  binary plist (bplist00)"), "{text}");
        for line in [
            "cloudProvider: \"dropbox\"",
            "numberOfAppLaunches: 2",
            "syncNewerBooksThisTime: true",
            "columns:  (1 keys)\n  #myshelves: \"My Shelves\"",
            "recent:  (2 items)\n  [0] \"a.epub\"\n  [1] 1.5",
            "blob: <data 4 bytes> 00 01 02 ff",
            "archived:  (embedded binary plist,",
        ] {
            assert!(text.contains(line), "missing {line:?} in\n{text}");
        }
    }

    #[test]
    fn xml_plists_read_too_and_other_files_are_left_to_other_viewers() {
        let path = temp("prefs.xml.plist");
        sample().to_file_xml(&path).unwrap();
        assert!(crate::render::file(&path).unwrap().contains("XML plist"));
        let other = temp("notes.txt");
        std::fs::write(&other, "just text").unwrap();
        assert_eq!(crate::render::file(&other), None);
    }

    #[test]
    fn data_shows_text_when_it_is_text() {
        assert_eq!(crate::render::data(b"hello"), "<data 5 bytes, text> \"hello\"");
        assert!(crate::render::data(&[0u8; 40]).ends_with(" ..."));
    }

    #[test]
    fn search_finds_forwards_backwards_case_and_whole_words() {
        use crate::search::*;
        let w = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        let text = w("Dropbox dropbox drop");
        assert_eq!(find(&text, &w("dropbox"), 0, FIRST), Some((0, 7)));
        assert_eq!(find(&text, &w("dropbox"), 0, FIRST | MATCH_CASE), Some((8, 15)));
        assert_eq!(find(&text, &w("dropbox"), 7, 0), Some((8, 15)), "next after the selection");
        assert_eq!(find(&text, &w("drop"), 0, WHOLE_WORDS), Some((16, 20)));
        assert_eq!(find(&text, &w("dropbox"), 8, BACKWARDS), Some((0, 7)));
        assert_eq!(find(&text, &w("missing"), 0, FIRST), None);
    }

    #[test]
    fn detect_string_covers_the_extension_and_the_binary_signature() {
        assert!(crate::wlx::DETECT.starts_with("EXT=\"PLIST\""));
        assert!(crate::wlx::DETECT.contains("[7]=\"0\""));
    }

    /// Opens the viewer on a sample plist inside a real window and searches in it.
    #[test]
    #[ignore]
    fn the_viewer_window_shows_the_text_and_searches_it() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_OVERLAPPEDWINDOW};
        let path = temp("live.plist");
        sample().to_file_binary(&path).unwrap();
        // SAFETY: a throwaway top-level window as Lister's stand-in.
        let parent = unsafe {
            CreateWindowExW(0, windows_sys::w!("STATIC"), windows_sys::w!("plistview test"), WS_OVERLAPPEDWINDOW, 0, 0, 600, 400, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null())
        };
        assert!(!parent.is_null());
        let wide = crate::window::wide(&path.to_string_lossy());
        let list = crate::wlx::ListLoadW(parent, wide.as_ptr(), 0);
        assert!(!list.is_null(), "the viewer window was not created");
        let text = String::from_utf16_lossy(&crate::window::text(list));
        assert!(text.contains("cloudProvider: \"dropbox\"\r\n"), "{text}");
        let needle = crate::window::wide("MY SHELVES");
        assert_eq!(crate::wlx::ListSearchTextW(list, needle.as_ptr(), crate::search::FIRST), 0);
        let (s, e) = crate::window::selection(list);
        assert_eq!(String::from_utf16_lossy(&crate::window::text(list)[s..e]), "My Shelves");
        crate::wlx::ListCloseWindow(list);
        // SAFETY: created above.
        unsafe { DestroyWindow(parent) };
    }
}
