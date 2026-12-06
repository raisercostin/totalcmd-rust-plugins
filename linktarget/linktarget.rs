//DESCRIPTION shows the target of symlinks and junctions; Total Commander content plugin
//DEPS windows-sys:0.59:Win32_Foundation,Win32_Storage_FileSystem,Win32_System_SystemServices
//OUTPUT ${NAME}.wdx64
//PACKAGE ${NAME}.zip
//FILE pluginst.inf [plugininstall]
//FILE pluginst.inf description=${NAME} - ${DESCRIPTION}
//FILE pluginst.inf type=wdx
//FILE pluginst.inf file=${NAME}.wdx
//FILE pluginst.inf defaultdir=${NAME}
//FILE pluginst.inf version=${VERSION}

//! linktarget - Total Commander content plugin (WDX) that shows where a
//! symbolic link or junction points.
//!
//! An rbang script that builds a DLL (`#![crate_type = "cdylib"]`); pluginst.inf is inline above:
//!   rbang build linktarget.rs        # linktarget.wdx64 and the install package linktarget.zip
//!   rbang test linktarget.rs         # tests (real symlinks: Developer Mode or admin rights)
#![crate_type = "cdylib"]

const VERSION: &str = "0.1.0";

/// The full version from the builder (rbang, scoopix); a plain rustc or cargo build shows VERSION alone.
fn full_version() -> &'static str {
    option_env!("SCRIPT_VERSION").unwrap_or(VERSION)
}

/// Plugin fields, in the index order Total Commander asks for them.
mod fields {
    pub const TARGET: i32 = 0;
    pub const KIND: i32 = 1;
    pub const TARGET_EXISTS: i32 = 2;
    pub const VERSION: i32 = 3;

    // Total Commander field and result codes (contplug.h).
    pub const FT_NOMOREFIELDS: i32 = 0;
    pub const FT_BOOLEAN: i32 = 6;
    pub const FT_STRING: i32 = 8;
    pub const FT_STRINGW: i32 = 11;
    pub const FT_NOSUCHFIELD: i32 = -1;
    pub const FT_FIELDEMPTY: i32 = -3;

    /// (name, type) for each field index.
    pub const ALL: &[(&str, i32)] = &[
        ("Target", FT_STRINGW),
        ("Type", FT_STRING),
        ("Target exists", FT_BOOLEAN),
        ("Plugin version", FT_STRING),
    ];
}

/// What a path is, as far as links are concerned.
mod link {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FindClose, FindFirstFileW, WIN32_FIND_DATAW};
    use windows_sys::Win32::System::SystemServices::{IO_REPARSE_TAG_MOUNT_POINT, IO_REPARSE_TAG_SYMLINK};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Kind {
        Symlink,
        Junction,
        OtherReparse,
    }

    impl Kind {
        pub fn label(self) -> &'static str {
            match self {
                Kind::Symlink => "symlink",
                Kind::Junction => "junction",
                Kind::OtherReparse => "reparse",
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Link {
        pub kind: Kind,
        /// Target as stored in the link, without the `\\?\` / `\??\` prefix.
        pub target: Option<PathBuf>,
        pub target_exists: bool,
    }

    /// Reparse tag of `path` itself (not following it), or None when it is no reparse point.
    fn reparse_tag(path: &Path) -> Option<u32> {
        let wide: Vec<u16> = OsStr::new(path).encode_wide().chain(Some(0)).collect();
        // SAFETY: zeroed is a valid bit pattern for this plain C struct.
        let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
        // SAFETY: `wide` is NUL-terminated and `data` is a writable WIN32_FIND_DATAW.
        let handle = unsafe { FindFirstFileW(wide.as_ptr(), &mut data) };
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        // SAFETY: handle came from FindFirstFileW.
        unsafe { FindClose(handle) };
        // dwReserved0 holds the reparse tag when the reparse-point attribute is set.
        (data.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0).then_some(data.dwReserved0)
    }

    fn strip_verbatim(target: PathBuf) -> PathBuf {
        let text = target.to_string_lossy();
        for prefix in [r"\\?\UNC\", r"\??\UNC\"] {
            if let Some(rest) = text.strip_prefix(prefix) {
                return PathBuf::from(format!(r"\\{rest}"));
            }
        }
        for prefix in [r"\\?\", r"\??\"] {
            if let Some(rest) = text.strip_prefix(prefix) {
                return PathBuf::from(rest);
            }
        }
        target
    }

    /// Inspect `path`; None when it is not a link at all.
    pub fn inspect(path: &Path) -> Option<Link> {
        // FindFirstFileW treats a trailing separator as "list this dir"; drop it.
        let text = path.to_string_lossy();
        let trimmed = text.trim_end_matches(['\\', '/']);
        if trimmed.is_empty() || trimmed.ends_with("..") {
            return None;
        }
        let path = Path::new(trimmed);
        let kind = match reparse_tag(path)? {
            IO_REPARSE_TAG_SYMLINK => Kind::Symlink,
            IO_REPARSE_TAG_MOUNT_POINT => Kind::Junction,
            _ => Kind::OtherReparse,
        };
        let target = std::fs::read_link(path).ok().map(strip_verbatim);
        let target_exists = path.exists(); // follows the link
        Some(Link { kind, target, target_exists })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn strips_verbatim_prefixes() {
            assert_eq!(strip_verbatim(r"\\?\E:\work".into()), PathBuf::from(r"E:\work"));
            assert_eq!(strip_verbatim(r"\??\E:\work".into()), PathBuf::from(r"E:\work"));
            assert_eq!(strip_verbatim(r"\\?\UNC\nas\x".into()), PathBuf::from(r"\\nas\x"));
            assert_eq!(strip_verbatim(r"..\rel".into()), PathBuf::from(r"..\rel"));
        }
    }
}

/// The C ABI Total Commander calls (contplug.h). Every entry point catches panics:
/// unwinding into Total Commander would abort it.
mod wdx {
    use super::fields::*;
    use super::link;
    use std::ffi::{CStr, OsString, c_char, c_int, c_void};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::panic::catch_unwind;
    use std::path::PathBuf;

    fn write_ansi(dest: *mut c_char, maxlen: c_int, text: &str) {
        if dest.is_null() || maxlen <= 0 {
            return;
        }
        let bytes: Vec<u8> = text.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect();
        let n = bytes.len().min(maxlen as usize - 1);
        // SAFETY: caller guarantees `maxlen` writable bytes at `dest`; n + 1 <= maxlen.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), dest.cast::<u8>(), n);
            *dest.add(n) = 0;
        }
    }

    /// `maxlen` is in bytes, per contplug.h.
    fn write_wide(dest: *mut c_void, maxlen: c_int, text: &OsString) {
        let cap = (maxlen.max(0) as usize) / 2;
        if dest.is_null() || cap == 0 {
            return;
        }
        let wide: Vec<u16> = text.encode_wide().collect();
        let n = wide.len().min(cap - 1);
        let dest = dest.cast::<u16>();
        // SAFETY: caller guarantees `maxlen` writable bytes; n + 1 <= cap u16 slots.
        unsafe {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), dest, n);
            *dest.add(n) = 0;
        }
    }

    /// Shared body of ContentGetValue / ContentGetValueW.
    /// `wide_ok` = the caller accepts ft_stringw results.
    pub fn get_value(path: PathBuf, field: c_int, value: *mut c_void, maxlen: c_int, wide_ok: bool) -> c_int {
        if field == VERSION {
            write_ansi(value.cast(), maxlen, super::full_version());
            return FT_STRING;
        }
        if !(0..ALL.len() as c_int).contains(&field) {
            return FT_NOSUCHFIELD;
        }
        let Some(found) = link::inspect(&path) else {
            return FT_FIELDEMPTY;
        };
        match field {
            TARGET => {
                let Some(target) = found.target else { return FT_FIELDEMPTY };
                if wide_ok {
                    write_wide(value, maxlen, &target.into_os_string());
                    FT_STRINGW
                } else {
                    write_ansi(value.cast(), maxlen, &target.to_string_lossy());
                    FT_STRING
                }
            }
            KIND => {
                write_ansi(value.cast(), maxlen, found.kind.label());
                FT_STRING
            }
            TARGET_EXISTS => {
                if !value.is_null() && maxlen >= 4 {
                    // SAFETY: TC passes at least an int-sized buffer for ft_boolean.
                    unsafe { *value.cast::<c_int>() = found.target_exists as c_int };
                }
                FT_BOOLEAN
            }
            _ => FT_NOSUCHFIELD,
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ContentGetSupportedField(
        field_index: c_int,
        field_name: *mut c_char,
        units: *mut c_char,
        maxlen: c_int,
    ) -> c_int {
        catch_unwind(|| {
            write_ansi(units, maxlen, "");
            match usize::try_from(field_index).ok().and_then(|i| ALL.get(i)) {
                Some((name, kind)) => {
                    write_ansi(field_name, maxlen, name);
                    *kind
                }
                None => FT_NOMOREFIELDS,
            }
        })
        .unwrap_or(FT_NOMOREFIELDS)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ContentGetValue(
        file_name: *const c_char,
        field_index: c_int,
        _unit_index: c_int,
        field_value: *mut c_void,
        maxlen: c_int,
        _flags: c_int,
    ) -> c_int {
        catch_unwind(|| {
            if file_name.is_null() {
                return FT_FIELDEMPTY;
            }
            // SAFETY: TC passes a NUL-terminated ANSI path.
            let name = unsafe { CStr::from_ptr(file_name) }.to_string_lossy().into_owned();
            get_value(PathBuf::from(name), field_index, field_value, maxlen, false)
        })
        .unwrap_or(FT_FIELDEMPTY)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn ContentGetValueW(
        file_name: *const u16,
        field_index: c_int,
        _unit_index: c_int,
        field_value: *mut c_void,
        maxlen: c_int,
        _flags: c_int,
    ) -> c_int {
        catch_unwind(|| {
            if file_name.is_null() {
                return FT_FIELDEMPTY;
            }
            // SAFETY: TC passes a NUL-terminated UTF-16 path.
            let len = (0..).take_while(|&i| unsafe { *file_name.add(i) } != 0).count();
            let slice = unsafe { std::slice::from_raw_parts(file_name, len) };
            get_value(PathBuf::from(OsString::from_wide(slice)), field_index, field_value, maxlen, true)
        })
        .unwrap_or(FT_FIELDEMPTY)
    }
}

#[cfg(test)]
mod tests {
    use super::fields::*;
    use super::wdx::*;
    use std::ffi::{OsString, c_char, c_int, c_void};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use std::process::Command;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("linktarget-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Ask the plugin like Total Commander does (Unicode entry point).
    fn value_w(path: &Path, field: c_int) -> (c_int, String, c_int) {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut buf = [0u16; 1024];
        let kind = ContentGetValueW(wide.as_ptr(), field, 0, buf.as_mut_ptr().cast::<c_void>(), 2048, 0);
        let as_int = buf[0] as c_int | (buf[1] as c_int) << 16;
        let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
        let mut text = OsString::from_wide(&buf[..len]).to_string_lossy().into_owned();
        if kind == FT_STRING {
            let bytes: Vec<u8> = buf.iter().flat_map(|c| c.to_le_bytes()).collect();
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(0);
            text = String::from_utf8_lossy(&bytes[..end]).into_owned();
        }
        (kind, text, as_int)
    }

    #[test]
    fn lists_fields_then_stops() {
        let mut name = [0 as c_char; 64];
        let mut units = [0 as c_char; 64];
        let names: Vec<(String, c_int)> = (0..)
            .map(|i| {
                let kind = ContentGetSupportedField(i, name.as_mut_ptr(), units.as_mut_ptr(), 64);
                let text = name.iter().take_while(|&&c| c != 0).map(|&c| c as u8 as char).collect();
                (text, kind)
            })
            .take_while(|(_, kind)| *kind != FT_NOMOREFIELDS)
            .collect();
        assert_eq!(names.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["Target", "Type", "Target exists", "Plugin version"]);
    }

    #[test]
    fn plain_dir_has_no_target() {
        let dir = scratch("plain");
        assert_eq!(value_w(&dir, TARGET).0, FT_FIELDEMPTY);
        assert_eq!(value_w(&dir, KIND).0, FT_FIELDEMPTY);
    }

    #[test]
    fn dir_symlink_shows_target_and_type() {
        let dir = scratch("symlink");
        let target = dir.join("real dir ă");
        std::fs::create_dir(&target).unwrap();
        let link = dir.join("link");
        std::os::windows::fs::symlink_dir(&target, &link).expect("symlinks need Developer Mode or admin");
        assert_eq!(value_w(&link, TARGET), (FT_STRINGW, target.to_string_lossy().into_owned(), value_w(&link, TARGET).2));
        assert_eq!(value_w(&link, KIND).1, "symlink");
        assert_eq!(value_w(&link, TARGET_EXISTS).2, 1);
        // TC sometimes passes directory names with a trailing backslash.
        let trailing = PathBuf::from(format!("{}\\", link.display()));
        assert_eq!(value_w(&trailing, KIND).1, "symlink");
    }

    #[test]
    fn junction_shows_target_and_type() {
        let dir = scratch("junction");
        let target = dir.join("real");
        std::fs::create_dir(&target).unwrap();
        let link = dir.join("junc");
        let ok = Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(&link).arg(&target).output().unwrap();
        assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
        assert_eq!(value_w(&link, TARGET).1, target.to_string_lossy());
        assert_eq!(value_w(&link, KIND).1, "junction");
    }

    #[test]
    fn broken_link_reports_missing_target() {
        let dir = scratch("broken");
        let link = dir.join("dangling");
        std::os::windows::fs::symlink_dir(dir.join("gone"), &link).unwrap();
        assert_eq!(value_w(&link, TARGET).1, dir.join("gone").to_string_lossy());
        assert_eq!(value_w(&link, TARGET_EXISTS), (FT_BOOLEAN, String::new(), 0));
    }

    #[test]
    fn version_field_and_unknown_field() {
        assert_eq!(value_w(Path::new("x"), VERSION).1, super::full_version());
        assert_eq!(value_w(Path::new("x"), 99).0, FT_NOSUCHFIELD);
    }
}
