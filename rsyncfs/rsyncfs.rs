//DESCRIPTION browse ssh hosts with instant folder sizes (gdu or du in the background) and rsync copies; Total Commander file-system plugin
//DEPS serde_json:1 windows-sys:0.59:Win32_Foundation,Win32_Storage_FileSystem,Win32_System_LibraryLoader,Win32_UI_WindowsAndMessaging
//ICON <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
//ICON <rect x="3" y="3" width="26" height="9" rx="2" fill="#25313d"/>
//ICON <rect x="3" y="14" width="26" height="9" rx="2" fill="#25313d"/>
//ICON <circle cx="8" cy="7.5" r="1.6" fill="#5fd38d"/><circle cx="8" cy="18.5" r="1.6" fill="#5fd38d"/>
//ICON <path d="M13 6.5h12v2H13zM13 17.5h12v2H13z" fill="#8fd0fa"/>
//ICON <path d="M16 24v4.5M11 28.5h10" stroke="#f5c443" stroke-width="2.4" fill="none"/></svg>
//OUTPUT ${NAME}.wfx64
//PACKAGE ${NAME}.zip
//FILE pluginst.inf [plugininstall]
//FILE pluginst.inf description=${NAME} - ${DESCRIPTION}
//FILE pluginst.inf type=wfx
//FILE pluginst.inf file=${NAME}.wfx
//FILE pluginst.inf defaultdir=${NAME}
//FILE pluginst.inf version=${VERSION}

//! rsyncfs - Total Commander file-system plugin (WFX) for ssh hosts: the hosts of ~/.ssh/config, browsed over one
//! long-lived `ssh <host> sh` per host (your keys, agent, config and known_hosts, as plain ssh uses them).
//!
//! Folder sizes are fast:
//! - the Size column shows a folder's last known size at once (kept in memory and on disk) and, when it is
//!   older than SizeMaxAgeMinutes, refreshes it in the background with gdu on the server, else `du -b`, else
//!   `du -k`: one run per listed folder covers all its subfolders;
//! - Space (calculate size), F5 on folders and search fetch the folder's whole tree with one `find` and answer
//!   Total Commander's folder-by-folder listings from memory: one round trip instead of one per folder.
//!
//! Copies to the PC: small new files stream over the open ssh connection; large files and files that already
//! exist locally go through rsync (delta, resumable). Read-only: nothing on the server is changed.
//!
//!   rbang build rsyncfs.rs                         # rsyncfs.wfx64 and the install package rsyncfs.zip
//!   rbang test rsyncfs.rs                          # unit tests
//!   rbang test rsyncfs.rs --ignored --nocapture    # live: against RSYNCFS_TEST_HOST (default raisercostin3.synology.me)
#![crate_type = "cdylib"]

const VERSION: &str = "0.1.0";

/// The full version from the builder (rbang, scoopix); a plain rustc or cargo build shows VERSION alone.
fn full_version() -> &'static str {
    option_env!("SCRIPT_VERSION").unwrap_or(VERSION)
}

pub const ROOT_NAME: &str = "rsync ssh";

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    /// Nanoseconds since 1970, 0 when unknown.
    pub mtime_ns: u64,
}

impl Entry {
    pub fn folder(name: impl Into<String>) -> Self {
        Entry { name: name.into(), dir: true, size: 0, mtime_ns: 0 }
    }
    pub fn message(text: &str) -> Self {
        Entry { name: paths::to_win_name(&format!("! {text} (rsyncfs {VERSION})")), dir: false, size: 0, mtime_ns: 0 }
    }
}

fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A line per useful action in %LOCALAPPDATA%\rsyncfs\rsyncfs.log (labels as in the user's tools: info> fail> call>).
mod log {
    use std::io::Write;
    use std::path::PathBuf;

    pub fn dir() -> PathBuf {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("rsyncfs")
    }

    /// Size runs, copies and listings log from several threads: one line at a time.
    static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    pub fn line(label: &str, msg: &str) {
        let _one_at_a_time = WRITE.lock().unwrap_or_else(|e| e.into_inner());
        let d = dir();
        let _ = std::fs::create_dir_all(&d);
        let p = d.join("rsyncfs.log");
        if std::fs::metadata(&p).is_ok_and(|m| m.len() > 2_000_000) {
            let _ = std::fs::rename(&p, d.join("rsyncfs.log.1"));
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
            let _ = writeln!(f, "{} {label} {msg}", crate::now_unix());
        }
    }

    /// A line about one host: in the log file and in Total Commander's connection log for that host.
    pub fn host(host: &str, label: &str, msg: &str) {
        line(label, &format!("{host}: {msg}"));
        if label == "fail>" { crate::tclog::error(host, msg) } else { crate::tclog::details(host, &format!("{label} {msg}")) }
    }
}

/// While Total Commander waits for the plugin (listing a folder, connecting), a wait longer than half a second
/// shows its progress dialog with Cancel, as Secure FTP does when it connects. Only on the thread Total Commander
/// called from; background size runs never show it.
mod waiting {
    use std::cell::RefCell;
    use std::ffi::c_int;
    use std::time::Duration;

    pub type ProgressProcW = extern "system" fn(c_int, *const u16, *const u16, c_int) -> c_int;

    thread_local! {
        static DIALOG: RefCell<Option<(c_int, ProgressProcW, String)>> = const { RefCell::new(None) };
    }

    /// Runs `f` with the progress dialog available, titled `what`.
    pub fn with<T>(nr: c_int, proc_: Option<ProgressProcW>, what: String, f: impl FnOnce() -> T) -> T {
        let Some(p) = proc_ else { return f() };
        DIALOG.with(|d| *d.borrow_mut() = Some((nr, p, what)));
        let r = f();
        DIALOG.with(|d| *d.borrow_mut() = None);
        r
    }

    /// Still waiting for `host`; false when the user pressed Cancel.
    pub fn tick(host: &str, waited: Duration, limit: Duration) -> bool {
        if waited < Duration::from_millis(500) {
            return true;
        }
        let Some((nr, p, what)) = DIALOG.with(|d| d.borrow().clone()) else { return true };
        let from: Vec<u16> = format!("{what} ({host})").encode_utf16().chain(Some(0)).collect();
        let to: Vec<u16> = format!("waiting {} s of {} s", waited.as_secs(), limit.as_secs()).encode_utf16().chain(Some(0)).collect();
        let percent = (waited.as_millis() * 100 / limit.as_millis().max(1)).min(99) as c_int;
        p(nr, from.as_ptr(), to.as_ptr(), percent) == 0
    }
}

/// Total Commander's connection log (the panel Secure FTP and FTP show): each host is a connection, and the
/// commands run for it, with their results, show there as they happen.
mod tclog {
    use std::ffi::c_int;
    use std::sync::Mutex;

    pub type LogProcW = extern "system" fn(c_int, c_int, *const u16);
    pub static PROC: Mutex<Option<(c_int, LogProcW)>> = Mutex::new(None);
    static CONNECTED: Mutex<Vec<String>> = Mutex::new(Vec::new());

    // fsplugin.h MSGTYPE_*
    const CONNECT: c_int = 1;
    const DISCONNECT: c_int = 2;
    const DETAILS: c_int = 3;
    const IMPORTANT_ERROR: c_int = 6;

    /// The thread Total Commander initialised the plugin on (its main window's thread).
    pub static MAIN: Mutex<Option<std::thread::ThreadId>> = Mutex::new(None);
    /// Lines from other threads (background size runs), on their way to the main thread (see `wake`).
    static LATER: Mutex<Vec<(c_int, String)>> = Mutex::new(Vec::new());

    pub fn on_main_thread() -> bool {
        *MAIN.lock().unwrap() == Some(std::thread::current().id())
    }

    /// Total Commander's log callback works through its main window: called from another thread while the main
    /// thread waits for the plugin, both wait for ever. So only the main thread calls it.
    fn send(kind: c_int, text: &str) {
        if !on_main_thread() {
            let mut l = LATER.lock().unwrap();
            if l.len() < 1000 {
                l.push((kind, text.to_string()));
            }
            drop(l);
            wake();
            return;
        }
        flush();
        call(kind, text);
    }

    // A hidden window on the main thread: other threads post to it (without waiting) and it shows their lines as
    // soon as Total Commander handles its messages, so a background command appears the moment it starts.
    // A system class ("STATIC") with a replaced window procedure: a class of our own would outlive the DLL.
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, CreateWindowExW, GWLP_WNDPROC, HWND_MESSAGE, PostMessageW, SetWindowLongPtrW, WM_APP, WNDPROC,
    };
    static WINDOW: AtomicIsize = AtomicIsize::new(0);
    static OLD_PROC: AtomicIsize = AtomicIsize::new(0);
    const WM_FLUSH: u32 = WM_APP + 0x52;

    unsafe extern "system" fn window_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg == WM_FLUSH {
            let _ = std::panic::catch_unwind(flush);
            return 0;
        }
        // SAFETY: OLD_PROC holds the STATIC class procedure this window had before.
        let old: WNDPROC = unsafe { std::mem::transmute(OLD_PROC.load(Ordering::SeqCst)) };
        unsafe { CallWindowProcW(old, h, msg, w, l) }
    }

    /// Creates the hidden window; on the main thread, once.
    pub fn init_window() {
        if WINDOW.load(Ordering::SeqCst) != 0 {
            return;
        }
        let class: Vec<u16> = "STATIC".encode_utf16().chain(Some(0)).collect();
        // SAFETY: a message-only window of a system class; its procedure is replaced right after.
        unsafe {
            let h = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            if h.is_null() {
                return;
            }
            let old = SetWindowLongPtrW(h, GWLP_WNDPROC, window_proc as *const () as isize);
            OLD_PROC.store(old, Ordering::SeqCst);
            WINDOW.store(h as isize, Ordering::SeqCst);
        }
    }

    fn wake() {
        let h = WINDOW.load(Ordering::SeqCst);
        if h != 0 {
            // SAFETY: posting never waits for the main thread
            unsafe { PostMessageW(h as HWND, WM_FLUSH, 0, 0) };
        }
    }

    /// Shows the lines queued by other threads; on the main thread only.
    pub fn flush() {
        if !on_main_thread() {
            return;
        }
        let queued = std::mem::take(&mut *LATER.lock().unwrap());
        for (kind, text) in queued {
            call(kind, &text);
        }
    }

    fn call(kind: c_int, text: &str) {
        // the callback is copied out: no lock is held while Total Commander runs it
        let p = *PROC.lock().unwrap();
        if let Some((nr, f)) = p {
            let w: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
            f(nr, kind, w.as_ptr());
        }
    }

    /// `CONNECT \host`: Total Commander opens the log panel for the host's folder, with a Disconnect button.
    pub fn connect(host: &str) {
        {
            let mut c = CONNECTED.lock().unwrap();
            if c.iter().any(|h| h == host) {
                return;
            }
            c.push(host.to_string());
        }
        send(CONNECT, &format!("CONNECT \\{host}"));
    }

    pub fn details(host: &str, text: &str) {
        if CONNECTED.lock().unwrap().iter().any(|h| h == host) {
            send(DETAILS, text);
        }
    }

    pub fn error(host: &str, text: &str) {
        if CONNECTED.lock().unwrap().iter().any(|h| h == host) {
            send(IMPORTANT_ERROR, text);
        }
    }

    pub fn disconnect(host: &str) {
        CONNECTED.lock().unwrap().retain(|h| h != host);
        send(DISCONNECT, &format!("DISCONNECT \\{host}"));
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};

        static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

        extern "system" fn total_commander_log(_nr: c_int, _kind: c_int, text: *const u16) {
            let n = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
            SEEN.lock().unwrap().push(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, n) }));
            assert_eq!(*MAIN.lock().unwrap(), Some(std::thread::current().id()), "the log callback runs on the main thread");
        }

        #[test]
        fn a_background_command_shows_in_the_log_while_the_main_thread_is_idle() {
            *PROC.lock().unwrap() = Some((1, total_commander_log));
            *MAIN.lock().unwrap() = Some(std::thread::current().id());
            init_window();
            CONNECTED.lock().unwrap().push("bg-host".into());
            std::thread::spawn(|| details("bg-host", "call> du -b /x")).join().unwrap();
            assert!(SEEN.lock().unwrap().is_empty(), "nothing runs on the background thread");
            // what Total Commander's message loop does when idle
            let started = std::time::Instant::now();
            while SEEN.lock().unwrap().is_empty() && started.elapsed() < std::time::Duration::from_secs(2) {
                let mut msg: MSG = unsafe { std::mem::zeroed() };
                while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
                    unsafe { DispatchMessageW(&msg) };
                }
            }
            assert_eq!(*SEEN.lock().unwrap(), ["call> du -b /x"]);
        }
    }
}

/// Total Commander paths (`\host\a\b`) and remote paths (`/a/b`).
mod paths {
    /// Characters Windows file names can't hold, and the look-alikes shown instead (mapped back on the way out).
    const MAP: [(char, char); 8] =
        [('\\', '＼'), (':', '：'), ('*', '＊'), ('?', '？'), ('"', '＂'), ('<', '＜'), ('>', '＞'), ('|', '｜')];

    pub fn to_win_name(name: &str) -> String {
        name.chars().map(|c| MAP.iter().find(|(a, _)| *a == c).map_or(if c.is_control() { '_' } else { c }, |(_, b)| *b)).collect()
    }

    fn from_win_name(name: &str) -> String {
        name.chars().map(|c| MAP.iter().find(|(_, b)| *b == c).map_or(c, |(a, _)| *a)).collect()
    }

    /// `\host\a\b` → ("host", "/a/b"); `\host` → ("host", "/"); `\` → None.
    pub fn split(path: &str) -> Option<(String, String)> {
        let parts: Vec<&str> = path.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
        let (host, rest) = parts.split_first()?;
        let rest: Vec<String> = rest.iter().map(|p| from_win_name(p)).collect();
        Some((host.to_string(), format!("/{}", rest.join("/"))))
    }

    /// A word for sh: single-quoted.
    pub fn q(s: &str) -> String {
        format!("'{}'", s.replace('\'', "'\\''"))
    }

    pub fn parent(remote: &str) -> String {
        match remote.rfind('/') {
            Some(0) | None => "/".into(),
            Some(i) => remote[..i].into(),
        }
    }

    pub fn name(remote: &str) -> &str {
        remote.rsplit('/').next().unwrap_or("")
    }

    pub fn join(dir: &str, name: &str) -> String {
        if dir == "/" { format!("/{name}") } else { format!("{dir}/{name}") }
    }

    /// `path` is `root` or inside it.
    pub fn under(path: &str, root: &str) -> bool {
        root == "/" || path == root || path.strip_prefix(root).is_some_and(|r| r.starts_with('/'))
    }

    /// `C:\x\y` → `/c/x/y` for MSYS2 rsync (a `C:` would be read as a host).
    pub fn to_msys(local: &str) -> String {
        let s = local.replace('\\', "/");
        let b = s.as_bytes();
        if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
            format!("/{}{}", (b[0] as char).to_ascii_lowercase(), &s[2..])
        } else {
            s
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn paths_split_into_host_and_remote() {
            assert_eq!(split("\\"), None);
            assert_eq!(split("\\nas"), Some(("nas".into(), "/".into())));
            assert_eq!(split("\\root@1.2.3.4\\var\\log\\"), Some(("root@1.2.3.4".into(), "/var/log".into())));
            assert_eq!(split(&format!("\\nas\\{}", to_win_name("a:b?.txt"))), Some(("nas".into(), "/a:b?.txt".into())));
        }

        #[test]
        fn remote_path_helpers() {
            assert_eq!(q("it's"), "'it'\\''s'");
            assert_eq!(parent("/a/b"), "/a");
            assert_eq!(parent("/a"), "/");
            assert_eq!(name("/a/b c"), "b c");
            assert_eq!(join("/", "a"), "/a");
            assert_eq!(join("/a", "b"), "/a/b");
            assert!(under("/a/b", "/a") && under("/a", "/a") && under("/x", "/"));
            assert!(!under("/ab", "/a"));
            assert_eq!(to_msys("C:\\Users\\x\\a b.txt"), "/c/Users/x/a b.txt");
            assert_eq!(to_msys("\\\\srv\\share\\f"), "//srv/share/f");
        }
    }
}

/// The hosts in ~/.ssh/config: every `Host` pattern without wildcards.
mod sshconfig {
    pub fn hosts(text: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            let (key, rest) = match line.split_once(|c: char| c.is_whitespace() || c == '=') {
                Some(kv) => kv,
                None => continue,
            };
            if !key.eq_ignore_ascii_case("host") {
                continue;
            }
            for h in rest.trim_start_matches(['=', ' ', '\t']).split_whitespace() {
                if h.starts_with('#') {
                    break;
                }
                if !h.contains(['*', '?', '!']) && !out.iter().any(|o| o == h) {
                    out.push(h.to_string());
                }
            }
        }
        out
    }

    pub fn path() -> std::path::PathBuf {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
        std::path::PathBuf::from(home).join(".ssh").join("config")
    }

    pub fn read_hosts() -> Result<Vec<String>, String> {
        let p = path();
        let text = std::fs::read_to_string(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
        Ok(hosts(&text))
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn concrete_hosts_only() {
            let cfg = "Host nas nas2 # two\n  Port 22\nHost *\n  User root\nhost=web\nHost !bad *.lan box?\nHostName x\nHost nas\n";
            assert_eq!(super::hosts(cfg), ["nas", "nas2", "web"]);
        }
    }
}

/// ssh and rsync: the MSYS2 pair (rsync must never drive Windows OpenSSH). Found through RSYNCFS_RSYNC /
/// RSYNCFS_SSH, else the scoopix or scoop rsync bundle, else PATH.
mod tools {
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn home() -> PathBuf {
        PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
    }

    fn on_path(exe: &str) -> Option<PathBuf> {
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join(exe)).find(|p| p.is_file())
    }

    pub fn rsync_exe() -> Option<PathBuf> {
        if let Some(p) = std::env::var_os("RSYNCFS_RSYNC") {
            return Some(PathBuf::from(p));
        }
        let scoop = std::env::var_os("SCOOP").map(PathBuf::from).unwrap_or_else(|| home().join("scoop"));
        [
            home().join(".scoopix/apps/rsync/current/usr/bin/rsync.exe"),
            scoop.join("apps/rsync-msys2/current/usr/bin/rsync.exe"),
            scoop.join("apps/rsync-msys2/current/bin/rsync.exe"),
        ]
        .into_iter()
        .find(|p| p.is_file())
        .or_else(|| on_path("rsync.exe"))
    }

    pub fn ssh_exe() -> PathBuf {
        if let Some(p) = std::env::var_os("RSYNCFS_SSH") {
            return PathBuf::from(p);
        }
        rsync_exe()
            .and_then(|r| r.parent().map(|d| d.join("ssh.exe")))
            .filter(|p| p.is_file())
            .or_else(|| on_path("ssh.exe"))
            .unwrap_or_else(|| PathBuf::from("ssh.exe"))
    }

    /// No console window; HOME for MSYS2 programs (they look for ~/.ssh there).
    pub fn command(exe: impl Into<PathBuf>) -> Command {
        let mut c = Command::new(exe.into());
        c.creation_flags(CREATE_NO_WINDOW);
        if std::env::var_os("HOME").is_none() {
            c.env("HOME", home());
        }
        c
    }

    pub const SSH_OPTIONS: [&str; 11] = [
        "-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=5", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=3", "-o",
        "LogLevel=ERROR",
    ];

    pub fn ssh(host: &str) -> Command {
        let mut c = command(ssh_exe());
        c.args(SSH_OPTIONS).arg(host);
        c
    }

    /// The --rsh value for rsync: the bundled ssh with the same options.
    pub fn rsh() -> String {
        format!("'{}' {}", ssh_exe().display().to_string().replace('\\', "/"), SSH_OPTIONS.join(" "))
    }
}

/// One long-lived `ssh <host> sh` per host; commands go to its stdin, their output ends with a NUL marker that
/// carries the exit code and a per-session nonce.
mod session {
    use crate::tools;
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::process::{Child, ChildStdin, Stdio};
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    pub struct Session {
        host: String,
        child: Child,
        stdin: ChildStdin,
        /// stdout, read by its own thread: a server that stops answering can't block Total Commander for long.
        out: Receiver<Vec<u8>>,
        idle: Duration,
        pending: Vec<u8>,
        err: Arc<Mutex<Vec<String>>>,
        nonce: String,
        pub dead: bool,
        /// Gave up waiting: don't try again at once (that would freeze Total Commander a second time).
        pub timed_out: bool,
        /// GNU find with -printf.
        pub printf: bool,
        /// Where rsync is on the server, when it is.
        pub rsync: Option<String>,
    }

    impl Drop for Session {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    impl Session {
        pub fn open(host: &str) -> Result<Session, String> {
            let started = std::time::Instant::now();
            let mut child = tools::ssh(host)
                .arg("sh")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("cannot start {}: {e}", tools::ssh_exe().display()))?;
            let err = Arc::new(Mutex::new(Vec::new()));
            let stderr = child.stderr.take().unwrap();
            let sink = err.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    let mut v = sink.lock().unwrap();
                    v.push(line);
                    if v.len() > 20 {
                        v.remove(0);
                    }
                }
            });
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) as u64;
            let nonce = format!("rsyncfs{:016x}", seed ^ ((std::process::id() as u64) << 32));
            let stdin = child.stdin.take().unwrap();
            let mut stdout = child.stdout.take().unwrap();
            let (tx, out) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut chunk = vec![0u8; 256 * 1024];
                while let Ok(n) = stdout.read(&mut chunk) {
                    if n == 0 || tx.send(chunk[..n].to_vec()).is_err() {
                        break;
                    }
                }
            });
            let idle = Duration::from_secs(crate::config::timeout_secs());
            let mut s = Session {
                host: host.to_string(),
                child,
                stdin,
                out,
                idle,
                pending: Vec::new(),
                err,
                nonce,
                dead: false,
                timed_out: false,
                printf: false,
                rsync: None,
            };
            let (caps, _) = s.run("find / -maxdepth 0 -printf 'printf\\n' 2>/dev/null; command -v rsync 2>/dev/null || true")?;
            let caps = String::from_utf8_lossy(&caps).into_owned();
            s.printf = caps.lines().any(|l| l == "printf");
            s.rsync = caps.lines().find(|l| l.starts_with('/') && l.ends_with("rsync")).map(str::to_string);
            crate::log::host(
                host,
                "info>",
                &format!("connected in {:.2}s with {} (find -printf: {}, rsync on the server: {})", started.elapsed().as_secs_f64(), tools::ssh_exe().display(), s.printf, s.rsync.as_deref().unwrap_or("-")),
            );
            Ok(s)
        }

        pub fn last_error(&self) -> String {
            let v = self.err.lock().unwrap();
            v.iter().rev().find(|l| !l.trim().is_empty()).cloned().unwrap_or_default()
        }

        fn broken(&mut self, what: &str) -> String {
            self.dead = true;
            let mut e = self.last_error();
            if e.is_empty() {
                // stderr comes through its own pipe: give it a moment to arrive
                std::thread::sleep(Duration::from_millis(200));
                e = self.last_error();
            }
            if e.is_empty() { format!("ssh connection closed ({what})") } else { e }
        }

        fn send(&mut self, script: &str) -> Result<(), String> {
            self.err.lock().unwrap().clear();
            let wrapped = format!("( {script}\n) </dev/null\nprintf '\\000%s %d\\000' {} $?\n", self.nonce);
            if let Err(e) = self.stdin.write_all(wrapped.as_bytes()).and_then(|_| self.stdin.flush()) {
                return Err(self.broken(&e.to_string()));
            }
            Ok(())
        }

        /// Reads more output into `pending`; false at the end of the stream.
        fn fill(&mut self) -> Result<(), String> {
            let waited = Instant::now();
            let step = Duration::from_millis(250);
            let received = loop {
                let left = self.idle.saturating_sub(waited.elapsed());
                match self.out.recv_timeout(left.min(step)) {
                    Err(RecvTimeoutError::Timeout) if !left.is_zero() => {
                        if !crate::waiting::tick(&self.host, waited.elapsed(), self.idle) {
                            self.dead = true;
                            self.timed_out = true; // cancelled by the user: same as a timeout, no retry at once
                            let _ = self.child.kill();
                            return Err(format!("cancelled while waiting for {}", self.host));
                        }
                    }
                    other => break other,
                }
            };
            match received {
                Ok(chunk) => {
                    self.pending.extend_from_slice(&chunk);
                    Ok(())
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.dead = true;
                    self.timed_out = true;
                    let _ = self.child.kill();
                    Err(format!("no answer from {} for {} s (TimeoutSeconds in [rsyncfs] of fsplugin.ini)", self.host, self.idle.as_secs()))
                }
                Err(RecvTimeoutError::Disconnected) => Err(self.broken("end of output")),
            }
        }

        /// Reads up to the end marker: (output before it, exit code).
        fn finish(&mut self) -> Result<(Vec<u8>, i32), String> {
            let pat = format!("\0{} ", self.nonce).into_bytes();
            let mut from = 0;
            loop {
                if let Some(i) = self.pending[from..].windows(pat.len()).position(|w| w == pat.as_slice()).map(|i| i + from) {
                    let after = i + pat.len();
                    if let Some(j) = self.pending[after..].iter().position(|&b| b == 0) {
                        let code = String::from_utf8_lossy(&self.pending[after..after + j]).trim().parse().unwrap_or(-1);
                        let rest = self.pending.split_off(after + j + 1);
                        let mut out = std::mem::replace(&mut self.pending, rest);
                        out.truncate(i);
                        return Ok((out, code));
                    }
                }
                from = self.pending.len().saturating_sub(pat.len());
                self.fill()?;
            }
        }

        pub fn run(&mut self, script: &str) -> Result<(Vec<u8>, i32), String> {
            self.send(script)?;
            self.finish()
        }

        /// Streams one remote file into `sink`: exactly the size it had when the copy started (padded with zeros
        /// if it shrank meanwhile, so the stream stays in step). `progress(done, total)` false = abort (the
        /// connection is then dropped: the rest of the file is still on its way).
        pub fn cat(&mut self, remote: &str, sink: &mut dyn Write, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<Option<u64>, String> {
            let f = crate::paths::q(remote);
            self.send(&format!("n=$(wc -c < {f}) && n=$((n+0)) && echo \"#$n\" && {{ head -c $n -- {f}; cat /dev/zero; }} | head -c $n"))?;
            // the header line "#<size>", or straight the end marker when the file can't be read
            let total = loop {
                if self.pending.first() == Some(&0) {
                    let (_, code) = self.finish()?;
                    return Err(format!("cannot read {remote} (exit {code}): {}", self.last_error()));
                }
                if let Some(nl) = self.pending.iter().position(|&b| b == b'\n') {
                    let line = String::from_utf8_lossy(&self.pending[..nl]).into_owned();
                    self.pending.drain(..=nl);
                    break line.trim().trim_start_matches('#').parse::<u64>().map_err(|_| format!("unexpected answer {line:?}"))?;
                }
                self.fill()?;
            };
            let mut done = 0u64;
            while done < total {
                if self.pending.is_empty() {
                    self.fill()?;
                }
                let n = (self.pending.len() as u64).min(total - done) as usize;
                if sink.write_all(&self.pending[..n]).is_err() {
                    self.dead = true;
                    return Err("cannot write the local file".into());
                }
                self.pending.drain(..n);
                done += n as u64;
                if !progress(done, total) {
                    self.dead = true;
                    return Ok(None);
                }
            }
            self.finish()?;
            Ok(Some(total))
        }
    }

    static SESSIONS: Mutex<Option<HashMap<String, Arc<Mutex<Session>>>>> = Mutex::new(None);
    /// Hosts that failed lately: their error comes back at once instead of another wait.
    static FAILED: Mutex<Vec<(String, Instant, String)>> = Mutex::new(Vec::new());
    const RETRY_AFTER: Duration = Duration::from_secs(30);

    fn recent_failure(host: &str) -> Option<String> {
        let mut f = FAILED.lock().unwrap();
        f.retain(|(_, at, _)| at.elapsed() < RETRY_AFTER);
        f.iter().find(|(h, _, _)| h == host).map(|(_, at, e)| format!("{e} (tries again in {} s)", (RETRY_AFTER - at.elapsed()).as_secs().max(1)))
    }

    fn failed(host: &str, e: &str) {
        let mut f = FAILED.lock().unwrap();
        f.retain(|(h, _, _)| h != host);
        f.push((host.to_string(), Instant::now(), e.to_string()));
    }

    fn get(host: &str) -> Result<Arc<Mutex<Session>>, String> {
        if let Some(s) = SESSIONS.lock().unwrap().get_or_insert_with(HashMap::new).get(host) {
            return Ok(s.clone());
        }
        if let Some(e) = recent_failure(host) {
            return Err(e);
        }
        // connect without holding the map: other hosts stay usable meanwhile
        crate::tclog::connect(host);
        let s = match Session::open(host) {
            Ok(s) => Arc::new(Mutex::new(s)),
            Err(e) => {
                crate::log::host(host, "fail>", &format!("cannot connect: {e}"));
                failed(host, &e);
                return Err(e);
            }
        };
        Ok(SESSIONS.lock().unwrap().get_or_insert_with(HashMap::new).entry(host.to_string()).or_insert(s).clone())
    }

    pub fn forget(host: &str) {
        SESSIONS.lock().unwrap().get_or_insert_with(HashMap::new).remove(host);
    }

    /// Runs `f` on the host's session; a broken connection is reopened once.
    pub fn with<T>(host: &str, mut f: impl FnMut(&mut Session) -> Result<T, String>) -> Result<T, String> {
        for attempt in 0..2 {
            let s = get(host)?;
            let mut g = s.lock().unwrap();
            let r = f(&mut g);
            if g.dead {
                let timed_out = g.timed_out;
                drop(g);
                forget(host);
                if let (true, Err(e)) = (timed_out, &r) {
                    failed(host, e);
                    return r;
                }
                if r.is_err() && attempt == 0 {
                    crate::log::host(host, "warn>", "connection lost, reconnecting");
                    continue;
                }
            }
            return r;
        }
        unreachable!()
    }
}

/// Listings and trees on the server.
mod remote {
    use crate::Entry;
    use crate::paths::{self, q};
    use crate::session;
    use std::collections::HashMap;

    fn find_script(printf: bool, root: &str, one_level: bool) -> String {
        let depth = if one_level { "-maxdepth 1" } else { "" };
        if printf {
            format!("find {} -mindepth 1 {depth} -printf '%Y\\t%s\\t%T@\\t%p\\0'", q(root))
        } else {
            // busybox/toybox: no -printf
            format!(
                "find {} -mindepth 1 {depth} -exec sh -c 'for f; do if [ -d \"$f\" ]; then t=d; else t=f; fi; \
                 r=$(stat -L -c \"%s %Y\" -- \"$f\" 2>/dev/null) || r=\"0 0\"; \
                 printf \"%s\\t%s\\t%s\\t%s\\000\" \"$t\" \"${{r% *}}\" \"${{r#* }}\" \"$f\"; done' sh {{}} +",
                q(root)
            )
        }
    }

    /// Seconds with a fraction (`1700000000.123456789`) → nanoseconds.
    fn mtime_ns(s: &str) -> u64 {
        let (secs, frac) = s.split_once('.').unwrap_or((s, ""));
        let frac: String = frac.chars().chain(std::iter::repeat('0')).take(9).collect();
        secs.parse::<u64>().unwrap_or(0) * 1_000_000_000 + frac.parse::<u64>().unwrap_or(0)
    }

    /// NUL-separated `type \t size \t mtime \t path` records → (path relative to root, entry).
    pub fn parse_records(out: &[u8], root: &str) -> Vec<(String, Entry)> {
        let prefix = if root == "/" { "/".to_string() } else { format!("{root}/") };
        let mut v = Vec::new();
        for rec in out.split(|&b| b == 0) {
            if rec.is_empty() {
                continue;
            }
            let rec = String::from_utf8_lossy(rec);
            let mut it = rec.splitn(4, '\t');
            let (Some(t), Some(size), Some(mtime), Some(path)) = (it.next(), it.next(), it.next(), it.next()) else { continue };
            let Some(rel) = path.strip_prefix(&prefix) else { continue };
            if rel.is_empty() {
                continue;
            }
            let dir = t.starts_with('d');
            let name = paths::to_win_name(rel.rsplit('/').next().unwrap_or(rel));
            let e = Entry { name, dir, size: if dir { 0 } else { size.parse().unwrap_or(0) }, mtime_ns: mtime_ns(mtime) };
            v.push((rel.to_string(), e));
        }
        v
    }

    fn fetch(host: &str, root: &str, one_level: bool) -> Result<Vec<(String, Entry)>, String> {
        let started = std::time::Instant::now();
        let r = session::with(host, |s| {
            let script = find_script(s.printf, root, one_level);
            crate::log::host(host, "call>", &script);
            let (out, code) = s.run(&script)?;
            let recs = parse_records(&out, root);
            if recs.is_empty() && code != 0 {
                let mut e = s.last_error();
                if e.is_empty() {
                    // stderr comes through its own pipe: give it a moment to arrive
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    e = s.last_error();
                }
                return Err(if e.is_empty() { format!("cannot list {root} (exit {code})") } else { e });
            }
            Ok(recs)
        });
        let what = if one_level { "list" } else { "tree" };
        match &r {
            Ok(v) => crate::log::host(host, "info>", &format!("{what} {root}: {} entries in {:.2}s", v.len(), started.elapsed().as_secs_f64())),
            Err(e) => crate::log::host(host, "fail>", &format!("{what} {root}: {e}")),
        }
        r
    }

    pub fn list(host: &str, dir: &str) -> Result<Vec<Entry>, String> {
        Ok(fetch(host, dir, true)?.into_iter().map(|(_, e)| e).collect())
    }

    /// Records under root → listing per folder (absolute remote path → entries), empty folders included.
    pub fn group(root: &str, recs: Vec<(String, Entry)>) -> HashMap<String, Vec<Entry>> {
        let mut dirs: HashMap<String, Vec<Entry>> = HashMap::new();
        dirs.insert(root.to_string(), Vec::new());
        for (rel, e) in recs {
            if e.dir {
                dirs.entry(paths::join(root, &rel)).or_default();
            }
            let parent = rel.rsplit_once('/').map_or(root.to_string(), |(p, _)| paths::join(root, p));
            dirs.entry(parent).or_default().push(e);
        }
        dirs
    }

    pub fn tree(host: &str, root: &str) -> Result<HashMap<String, Vec<Entry>>, String> {
        Ok(group(root, fetch(host, root, false)?))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn records_parse_with_odd_names() {
            let out = b"d\t4096\t1700000000.5\t/srv/a\0f\t12\t1700000001.000000001\t/srv/a/x\ty.txt\0f\t3\t1700000002\t/srv/b:c\0";
            let recs = parse_records(out, "/srv");
            assert_eq!(recs.len(), 3);
            assert_eq!(recs[0], ("a".into(), Entry { name: "a".into(), dir: true, size: 0, mtime_ns: 1_700_000_000_500_000_000 }));
            assert_eq!(recs[1].1, Entry { name: "x\ty.txt".replace('\t', "_"), dir: false, size: 12, mtime_ns: 1_700_000_001_000_000_001 });
            assert_eq!(recs[2].1.name, "b：c");
            let root = parse_records(b"d\t0\t0\t/bin\0", "/");
            assert_eq!(root[0].0, "bin");
        }

        #[test]
        fn trees_group_by_folder() {
            let out = b"d\t0\t0\t/r/a\0f\t5\t0\t/r/a/f1\0d\t0\t0\t/r/a/e\0f\t7\t0\t/r/top\0";
            let t = group("/r", parse_records(out, "/r"));
            assert_eq!(t["/r"].iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["a", "top"]);
            assert_eq!(t["/r/a"].len(), 2);
            assert!(t["/r/a/e"].is_empty());
        }

        #[test]
        fn find_scripts_quote_the_root() {
            assert!(find_script(true, "/a b", true).starts_with("find '/a b' -mindepth 1 -maxdepth 1 -printf"));
            assert!(find_script(false, "/x", false).contains("stat -L -c"));
        }
    }
}

/// Folder sizes: kept per host in memory and in %LOCALAPPDATA%\rsyncfs\sizes\<host>.tsv; refreshed in the
/// background by one gdu/du run per folder on the server (its own ssh connection, so browsing stays free).
mod sizes {
    use crate::paths::{self, q};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Condvar, Mutex};

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Size {
        pub bytes: u64,
        /// When it was measured (unix seconds).
        pub scanned: u64,
    }

    static CACHE: Mutex<Option<HashMap<String, HashMap<String, Size>>>> = Mutex::new(None);
    /// Folders waiting to be measured (newest last) and those being measured now.
    struct Jobs {
        queued: Vec<(String, String)>,
        running: Vec<(String, String)>,
    }
    static JOBS: Mutex<Jobs> = Mutex::new(Jobs { queued: Vec::new(), running: Vec::new() });
    /// Runs at once (each its own ssh + du on the server).
    const WORKERS: usize = 3;
    static DONE: Condvar = Condvar::new();
    /// Bumped by FsContentStopGetValue: waiting for a size stops.
    pub static STOP: AtomicU64 = AtomicU64::new(0);

    fn file(host: &str) -> std::path::PathBuf {
        crate::log::dir().join("sizes").join(format!("{}.tsv", crate::paths::to_win_name(host).replace(['/', ' '], "_")))
    }

    fn load(host: &str) -> HashMap<String, Size> {
        let text = std::fs::read_to_string(file(host)).unwrap_or_default();
        text.lines()
            .filter_map(|l| {
                let mut it = l.splitn(3, '\t');
                let bytes = it.next()?.parse().ok()?;
                let scanned = it.next()?.parse().ok()?;
                Some((it.next()?.to_string(), Size { bytes, scanned }))
            })
            .collect()
    }

    fn save(host: &str, map: &HashMap<String, Size>) {
        let mut text = String::new();
        for (p, s) in map {
            if !p.contains(['\t', '\n', '\r']) {
                text.push_str(&format!("{}\t{}\t{p}\n", s.bytes, s.scanned));
            }
        }
        let f = file(host);
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let _ = std::fs::write(f, text);
    }

    fn with_host<T>(host: &str, f: impl FnOnce(&mut HashMap<String, Size>) -> T) -> T {
        let mut cache = CACHE.lock().unwrap();
        let hosts = cache.get_or_insert_with(HashMap::new);
        f(hosts.entry(host.to_string()).or_insert_with(|| load(host)))
    }

    pub fn lookup(host: &str, path: &str) -> Option<Size> {
        with_host(host, |m| m.get(path).copied())
    }

    fn pending(j: &Jobs, host: &str, dir: &str) -> bool {
        j.queued.iter().chain(&j.running).any(|(h, d)| h == host && d == dir)
    }

    /// `dir` is queued or being measured.
    pub fn scanning(host: &str, dir: &str) -> bool {
        pending(&JOBS.lock().unwrap(), host, dir)
    }

    /// Measures `dir` and all folders under it in the background. Each folder gets its own run, so a long one
    /// (a whole volume) never holds up the folder being looked at; the newest request goes first.
    pub fn refresh(host: &str, dir: &str) {
        let mut j = JOBS.lock().unwrap();
        if pending(&j, host, dir) {
            return;
        }
        j.queued.push((host.to_string(), dir.to_string()));
        if j.running.len() < WORKERS {
            let next = j.queued.pop().unwrap();
            j.running.push(next.clone());
            drop(j);
            std::thread::spawn(move || worker(next));
        }
    }

    fn worker(mut next: (String, String)) {
        loop {
            let _ = std::panic::catch_unwind(|| job(&next.0, &next.1));
            let mut j = JOBS.lock().unwrap();
            j.running.retain(|r| r != &next);
            DONE.notify_all();
            match j.queued.pop() {
                Some(n) => {
                    j.running.push(n.clone());
                    next = n;
                }
                None => return,
            }
        }
    }

    /// Waits until `dir` is measured (at most two minutes); false when Total Commander asked to stop waiting.
    pub fn wait(host: &str, dir: &str) -> bool {
        let stop = STOP.load(Ordering::SeqCst);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
        let mut j = JOBS.lock().unwrap();
        while pending(&j, host, dir) {
            j = DONE.wait_timeout(j, std::time::Duration::from_millis(300)).unwrap().0;
            if STOP.load(Ordering::SeqCst) != stop || std::time::Instant::now() > until {
                return false;
            }
        }
        true
    }

    /// /proc, /sys, /dev, /run: no sizes worth measuring.
    pub fn virtual_fs(dir: &str) -> bool {
        ["/proc", "/sys", "/dev", "/run"].iter().any(|v| paths::under(dir, v))
    }

    /// gdu when the server has it, else du in bytes, else du in KiB. The root skips the virtual file systems.
    pub fn script(dir: &str) -> String {
        let du = if dir == "/" {
            "for c in /* /.[!.]*; do case \"$c\" in /proc|/sys|/dev|/run) ;; *) [ -e \"$c\" ] && $DU \"$c\";; esac; done".to_string()
        } else {
            format!("$DU {}", q(dir))
        };
        format!(
            "if command -v gdu >/dev/null 2>&1; then echo '#gdu'; gdu -n -p -o - {}; \
             else if du -b -s /dev/null >/dev/null 2>&1; then echo '#b'; DU='du -b'; else echo '#k'; DU='du -k'; fi; {du}; fi 2>/dev/null",
            q(dir)
        )
    }

    /// gdu's export (ncdu JSON: [major, minor, {meta}, [ {dir info}, files..., [subdir]... ]]) → (path, bytes) per folder.
    pub fn parse_gdu(json: &str) -> Result<Vec<(String, u64)>, String> {
        fn walk(v: &serde_json::Value, parent: &str, out: &mut Vec<(String, u64)>) -> u64 {
            match v {
                serde_json::Value::Array(items) if !items.is_empty() => {
                    let name = items[0].get("name").and_then(|n| n.as_str()).unwrap_or("");
                    let path = if parent.is_empty() { name.trim_end_matches('/').to_string() } else { paths::join(parent, name) };
                    let path = if path.is_empty() { "/".to_string() } else { path };
                    let total = items[1..].iter().map(|it| walk(it, &path, out)).sum();
                    out.push((path, total));
                    total
                }
                serde_json::Value::Object(o) => o.get("asize").and_then(|s| s.as_u64()).unwrap_or(0),
                _ => 0,
            }
        }
        let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("gdu output: {e}"))?;
        let root = v.get(3).ok_or("gdu output has no folder")?;
        let mut out = Vec::new();
        walk(root, "", &mut out);
        Ok(out)
    }

    /// The script's output → (path, bytes) per folder.
    pub fn parse(out: &str) -> Result<Vec<(String, u64)>, String> {
        let (head, rest) = out.split_once('\n').unwrap_or((out, ""));
        let unit = match head.trim() {
            "#gdu" => return parse_gdu(rest),
            "#b" => 1,
            "#k" => 1024,
            other => return Err(format!("unexpected size output {other:?}")),
        };
        Ok(rest
            .lines()
            .filter_map(|l| {
                let (n, p) = l.split_once('\t')?;
                Some((p.to_string(), n.trim().parse::<u64>().ok()? * unit))
            })
            .collect())
    }

    fn job(host: &str, dir: &str) {
        let started = std::time::Instant::now();
        crate::log::host(host, "call>", &format!("in the background: {}", script(dir)));
        let out = crate::tools::ssh(host).arg(format!("sh -c {}", q(&script(dir)))).stdin(std::process::Stdio::null()).output();
        let result = out.map_err(|e| e.to_string()).and_then(|o| parse(&String::from_utf8_lossy(&o.stdout)));
        match result {
            Ok(found) => {
                let n = found.len();
                let now = crate::now_unix();
                with_host(host, |m| {
                    // folders gone since the last run disappear; those outside `dir` stay
                    m.retain(|p, _| !(paths::under(p, dir) && p != dir));
                    for (p, bytes) in found {
                        m.insert(p, Size { bytes, scanned: now });
                    }
                    save(host, m);
                });
                crate::log::host(host, "info>", &format!("sizes under {dir}: {n} folders in {:.2}s", started.elapsed().as_secs_f64()));
            }
            Err(e) => crate::log::host(host, "fail>", &format!("sizes under {dir}: {e}")),
        }
    }

    pub fn human(bytes: u64) -> String {
        const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];
        if bytes < 1024 {
            return format!("{bytes} B");
        }
        let mut v = bytes as f64 / 1024.0;
        let mut u = 0;
        while v >= 1024.0 && u < UNITS.len() - 1 {
            v /= 1024.0;
            u += 1;
        }
        let digits = if v < 10.0 { 2 } else if v < 100.0 { 1 } else { 0 };
        format!("{v:.digits$} {}", UNITS[u])
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn du_output_in_bytes_and_kib() {
            assert_eq!(parse("#b\n10\t/a/b\n30\t/a\n").unwrap(), [("/a/b".to_string(), 10), ("/a".to_string(), 30)]);
            assert_eq!(parse("#k\n2\t/a x\n").unwrap(), [("/a x".to_string(), 2048)]);
            assert!(parse("sh: oops\n").is_err());
        }

        #[test]
        fn gdu_export_sums_folders() {
            let json = r#"[1,2,{"progname":"gdu"},[{"name":"/srv"},{"name":"f","asize":10},[{"name":"sub"},{"name":"g","asize":5},[{"name":"deep"},{"name":"h","asize":1}]]]]"#;
            let mut got = parse(&format!("#gdu\n{json}")).unwrap();
            got.sort();
            assert_eq!(got, [("/srv".to_string(), 16), ("/srv/sub".to_string(), 6), ("/srv/sub/deep".to_string(), 1)]);
        }

        #[test]
        fn sizes_read_like_people_do() {
            assert_eq!(human(5), "5 B");
            assert_eq!(human(1536), "1.50 KB");
            assert_eq!(human(150 * 1024 * 1024), "150 MB");
            assert_eq!(human(12_345_678_901), "11.5 GB");
        }

        #[test]
        fn size_script_picks_gdu_then_du() {
            let s = script("/volume1/x y");
            assert!(s.contains("gdu -n -p -o - '/volume1/x y'") && s.contains("$DU '/volume1/x y'"));
            assert!(script("/").contains("/proc|/sys|/dev|/run"));
            assert!(virtual_fs("/proc") && virtual_fs("/sys/kernel") && !virtual_fs("/procs") && !virtual_fs("/volume1"));
        }
    }
}

/// While Total Commander walks folders on its own (calculate size, copy folders, search), the first listing below
/// the operation's folder fetches the whole tree in one `find`; the rest come from memory until the operation ends.
mod prefetch {
    use crate::Entry;
    use crate::paths;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    type Tree = Arc<HashMap<String, Vec<Entry>>>;
    static OPS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
    static TREES: Mutex<Vec<(String, String, Tree)>> = Mutex::new(Vec::new());

    // fsplugin.h FS_STATUS_OP_*: GET_MULTI 3, CALCSIZE 12, SEARCH 13, SEARCH_TEXT 14, SYNC_SEARCH 15, GET_MULTI_THREAD 19
    pub fn walks_folders(op: i32) -> bool {
        matches!(op, 3 | 12 | 13 | 14 | 15 | 19)
    }

    pub fn start(host: &str, dir: &str) {
        OPS.lock().unwrap().push((host.to_string(), dir.to_string()));
    }

    pub fn end(host: &str, dir: &str) {
        let mut ops = OPS.lock().unwrap();
        if let Some(i) = ops.iter().position(|(h, d)| h == host && d == dir) {
            ops.remove(i);
        }
        if ops.is_empty() {
            TREES.lock().unwrap().clear();
        }
    }

    /// The listing from a fetched tree, fetching it first when an operation walks this folder; None otherwise.
    pub fn list(host: &str, dir: &str) -> Option<Result<Vec<Entry>, String>> {
        if let Some((_, root, t)) = TREES.lock().unwrap().iter().find(|(h, r, _)| h == host && paths::under(dir, r)) {
            let _ = root;
            return Some(Ok(t.get(dir).cloned().unwrap_or_default()));
        }
        if !OPS.lock().unwrap().iter().any(|(h, d)| h == host && paths::under(dir, d)) {
            return None;
        }
        Some(crate::remote::tree(host, dir).map(|t| {
            let list = t.get(dir).cloned().unwrap_or_default();
            TREES.lock().unwrap().push((host.to_string(), dir.to_string(), Arc::new(t)));
            list
        }))
    }
}

/// Plugin settings in Total Commander's fsplugin.ini, section [rsyncfs].
mod config {
    use std::path::PathBuf;
    use std::sync::Mutex;

    pub const SECTION: &str = "rsyncfs";
    pub static INI: Mutex<Option<PathBuf>> = Mutex::new(None);

    pub fn value(text: &str, section: &str, key: &str) -> Option<String> {
        let mut inside = false;
        for line in text.lines() {
            let line = line.trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                inside = name.trim().eq_ignore_ascii_case(section);
            } else if inside {
                if let Some((k, v)) = line.split_once('=') {
                    if k.trim().eq_ignore_ascii_case(key) {
                        return Some(v.split(';').next().unwrap_or("").trim().to_string());
                    }
                }
            }
        }
        None
    }

    fn get(key: &str) -> Option<String> {
        let path = INI.lock().unwrap().clone()?;
        let bytes = std::fs::read(path).ok()?;
        value(&String::from_utf8_lossy(&bytes), SECTION, key)
    }

    /// How old a folder size may be before it is measured again (default 15 minutes).
    pub fn size_max_age_secs() -> u64 {
        get("SizeMaxAgeMinutes").and_then(|v| v.parse::<u64>().ok()).unwrap_or(15) * 60
    }

    /// How long a command may stay silent before the connection is given up (default 20 s).
    pub fn timeout_secs() -> u64 {
        get("TimeoutSeconds").and_then(|v| v.parse::<u64>().ok()).filter(|&v| v > 0).unwrap_or(20)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn values_come_from_their_section() {
            let ini = "[x]\nSizeMaxAgeMinutes=1\n[rsyncfs]\nSizeMaxAgeMinutes = 60 ; an hour\n";
            assert_eq!(super::value(ini, super::SECTION, "sizemaxageminutes").as_deref(), Some("60"));
            assert_eq!(super::value(ini, super::SECTION, "Other"), None);
        }
    }
}

/// Copies to the PC: over the open connection, or with rsync (delta, resumable) for large or existing files.
mod copy {
    use crate::{paths, session, tools};
    use std::io::Read;
    use std::path::Path;
    use std::process::Stdio;

    pub enum End {
        Done,
        Aborted,
        Failed(String),
    }

    /// Above this size a new file goes through rsync too (resumable with --partial).
    const STREAM_MAX: u64 = 64 * 1024 * 1024;

    pub fn use_rsync(size: u64, local_exists: bool, remote_rsync: bool, local_rsync: bool) -> bool {
        remote_rsync && local_rsync && (local_exists || size > STREAM_MAX)
    }

    /// rsync's --progress line: `  1,234,567  45%  1.20MB/s  0:00:10` → 45.
    pub fn progress_percent(line: &str) -> Option<u64> {
        let mut it = line.split_whitespace();
        let bytes = it.next()?;
        let percent = it.next()?.strip_suffix('%')?;
        bytes.replace(',', "").parse::<u64>().ok()?;
        percent.parse().ok()
    }

    pub fn get(host: &str, remote: &str, local: &Path, size: u64, mtime_ns: u64, progress: &mut dyn FnMut(u64) -> bool) -> End {
        let started = std::time::Instant::now();
        let caps = session::with(host, |s| Ok(s.rsync.clone()));
        let remote_rsync = match caps {
            Ok(r) => r,
            Err(e) => return End::Failed(e),
        };
        let rsync = tools::rsync_exe();
        let end = if use_rsync(size, local.exists(), remote_rsync.is_some(), rsync.is_some()) {
            match by_rsync(&rsync.unwrap(), host, remote, local, remote_rsync.as_deref(), progress) {
                // e.g. Synology refuses rsync reads outside the shared folders ("module is write only")
                End::Failed(e) => {
                    crate::log::host(host, "warn>", &format!("rsync {remote}: {e}; copying over ssh instead"));
                    stream(host, remote, local, mtime_ns, progress)
                }
                end => end,
            }
        } else {
            stream(host, remote, local, mtime_ns, progress)
        };
        match &end {
            End::Done => crate::log::host(host, "info>", &format!("copied {remote} ({}) in {:.2}s", crate::sizes::human(size), started.elapsed().as_secs_f64())),
            End::Aborted => crate::log::host(host, "info>", &format!("copy aborted {remote}")),
            End::Failed(e) => crate::log::host(host, "fail>", &format!("copy {remote}: {e}")),
        }
        end
    }

    fn stream(host: &str, remote: &str, local: &Path, mtime_ns: u64, progress: &mut dyn FnMut(u64) -> bool) -> End {
        let Ok(mut file) = std::fs::File::create(local) else { return End::Failed(format!("cannot create {}", local.display())) };
        crate::log::host(host, "call>", &format!("head -c <size> {} (over the open connection)", paths::q(remote)));
        let r = session::with(host, |s| {
            s.cat(remote, &mut file, &mut |done, total| progress(if total == 0 { 100 } else { done * 100 / total }))
        });
        match r {
            Ok(Some(_)) => {
                if mtime_ns != 0 {
                    let _ = file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_nanos(mtime_ns));
                }
                End::Done
            }
            Ok(None) => {
                drop(file);
                let _ = std::fs::remove_file(local);
                End::Aborted
            }
            Err(e) => {
                drop(file);
                let _ = std::fs::remove_file(local);
                End::Failed(e)
            }
        }
    }

    fn by_rsync(exe: &Path, host: &str, remote: &str, local: &Path, rsync_path: Option<&str>, progress: &mut dyn FnMut(u64) -> bool) -> End {
        let mut c = tools::command(exe);
        c.args(["-s", "-t", "--partial", "--progress"]).arg(format!("--rsh={}", tools::rsh()));
        if let Some(p) = rsync_path {
            c.arg(format!("--rsync-path={p}"));
        }
        c.arg(format!("{host}:{remote}")).arg(paths::to_msys(&local.display().to_string()));
        crate::log::host(host, "call>", &format!("rsync -s -t --partial --progress {host}:{remote} {}", paths::to_msys(&local.display().to_string())));
        let mut child = match c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
            Ok(ch) => ch,
            Err(e) => return End::Failed(format!("cannot start {}: {e}", exe.display())),
        };
        let mut stderr = child.stderr.take().unwrap();
        let errors = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = stderr.read_to_string(&mut s);
            s
        });
        let mut out = child.stdout.take().unwrap();
        let mut line = Vec::new();
        let mut buf = [0u8; 4096];
        let mut aborted = false;
        'read: while let Ok(n) = out.read(&mut buf) {
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                if b == b'\r' || b == b'\n' {
                    if let Some(p) = progress_percent(&String::from_utf8_lossy(&line)) {
                        if !progress(p) {
                            aborted = true;
                            let _ = child.kill();
                            break 'read;
                        }
                    }
                    line.clear();
                } else {
                    line.push(b);
                }
            }
        }
        let status = child.wait();
        let errors = errors.join().unwrap_or_default();
        if aborted {
            return End::Aborted; // --partial keeps what arrived: the next copy continues from it
        }
        match status {
            Ok(s) if s.success() => End::Done,
            Ok(s) => End::Failed(format!("rsync exit {}: {}", s.code().unwrap_or(-1), errors.lines().last().unwrap_or("").trim())),
            Err(e) => End::Failed(e.to_string()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn rsync_progress_lines() {
            assert_eq!(progress_percent("    32,768   0%    0.00kB/s    0:00:00"), Some(0));
            assert_eq!(progress_percent("  1,234,567  45%  1.20MB/s  0:00:10"), Some(45));
            assert_eq!(progress_percent("receiving incremental file list"), None);
            assert_eq!(progress_percent("f.txt"), None);
        }

        #[test]
        fn rsync_for_large_or_existing_files_only() {
            assert!(!use_rsync(10, false, true, true));
            assert!(use_rsync(10, true, true, true));
            assert!(use_rsync(STREAM_MAX + 1, false, true, true));
            assert!(!use_rsync(STREAM_MAX + 1, true, false, true), "no rsync on the server");
        }
    }
}

/// The C ABI Total Commander calls (fsplugin.h). Every entry point catches panics: unwinding into Total Commander
/// would abort it. Errors while listing show as one entry whose name is the message.
mod wfx {
    use crate::{Entry, paths, prefetch, remote, sizes, sshconfig};
    use std::collections::HashMap;
    use std::ffi::{CStr, c_char, c_int, c_void};
    use std::panic::catch_unwind;
    use std::sync::{Arc, Mutex};
    use windows_sys::Win32::Foundation::{ERROR_NO_MORE_FILES, ERROR_PATH_NOT_FOUND, FILETIME, SetLastError};
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_READONLY, WIN32_FIND_DATAA, WIN32_FIND_DATAW};

    use crate::waiting::ProgressProcW;
    static PLUGIN: Mutex<(c_int, Option<ProgressProcW>)> = Mutex::new((0, None));

    /// The last listing of each folder: the Size column and copies read file sizes and times from it.
    static LISTINGS: Mutex<Option<HashMap<(String, String), Arc<Vec<Entry>>>>> = Mutex::new(None);

    const INVALID_HANDLE_VALUE: isize = -1;
    const FS_FILE_OK: c_int = 0;
    const FS_FILE_EXISTS: c_int = 1;
    const FS_FILE_NOTFOUND: c_int = 2;
    const FS_FILE_READERROR: c_int = 3;
    const FS_FILE_USERABORT: c_int = 5;
    const FS_FILE_NOTSUPPORTED: c_int = 6;
    const FS_COPYFLAGS_OVERWRITE: c_int = 1;
    const FS_COPYFLAGS_MOVE: c_int = 4;
    const FS_EXEC_OK: c_int = 0;
    const FS_EXEC_ERROR: c_int = 1;
    const FS_EXEC_YOURSELF: c_int = -1;
    const FS_STATUS_START: c_int = 0;

    type FindDataW = WIN32_FIND_DATAW;
    type FindDataA = WIN32_FIND_DATAA;

    fn wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn wide_str(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        // SAFETY: TC passes NUL-terminated UTF-16 strings.
        let len = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len) })
    }

    fn ansi_str(p: *const c_char) -> String {
        if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
    }

    /// Nanoseconds since 1970 as a FILETIME (100 ns since 1601); 0 = unknown (0xFFFFFFFF/0xFFFFFFFE, per fsplugin.h).
    pub fn filetime(ns: u64) -> FILETIME {
        if ns == 0 {
            return FILETIME { dwLowDateTime: 0xFFFF_FFFE, dwHighDateTime: 0xFFFF_FFFF };
        }
        let t = ns / 100 + 116_444_736_000_000_000;
        FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 }
    }

    pub fn fill(data: &mut FindDataW, e: &Entry) {
        // read-only plugin: files show as read-only
        data.dwFileAttributes = if e.dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_READONLY };
        data.ftLastWriteTime = filetime(e.mtime_ns);
        data.ftCreationTime = data.ftLastWriteTime;
        data.ftLastAccessTime = data.ftLastWriteTime;
        data.nFileSizeHigh = (e.size >> 32) as u32;
        data.nFileSizeLow = e.size as u32;
        data.dwReserved0 = 0;
        data.dwReserved1 = 0;
        let wide: Vec<u16> = e.name.encode_utf16().take(259).collect();
        data.cFileName = [0; 260];
        data.cFileName[..wide.len()].copy_from_slice(&wide);
        data.cAlternateFileName = [0; 14];
    }

    fn remember(host: &str, dir: &str, list: &[Entry]) {
        let mut l = LISTINGS.lock().unwrap();
        let map = l.get_or_insert_with(HashMap::new);
        if map.len() > 500 {
            map.clear();
        }
        map.insert((host.to_string(), dir.to_string()), Arc::new(list.to_vec()));
    }

    /// The entry for a remote path, from the last listing of its folder.
    pub fn known(host: &str, remote: &str) -> Option<Entry> {
        let l = LISTINGS.lock().unwrap();
        let list = l.as_ref()?.get(&(host.to_string(), paths::parent(remote)))?.clone();
        drop(l);
        let name = paths::to_win_name(paths::name(remote));
        list.iter().find(|e| e.name == name).cloned()
    }

    pub fn entries(path: &str) -> Vec<Entry> {
        let Some((host, dir)) = paths::split(path) else {
            return match sshconfig::read_hosts() {
                Ok(h) if h.is_empty() => vec![Entry::message(&format!("no Host entries in {}", sshconfig::path().display()))],
                Ok(h) => h.into_iter().map(Entry::folder).collect(),
                Err(e) => vec![Entry::message(&e)],
            };
        };
        crate::tclog::flush();
        let (nr, progress) = *PLUGIN.lock().unwrap();
        let result = crate::waiting::with(nr, progress, format!("Listing {dir}"), || {
            prefetch::list(&host, &dir).unwrap_or_else(|| remote::list(&host, &dir))
        });
        match result {
            Ok(list) => {
                remember(&host, &dir, &list);
                list
            }
            Err(e) => vec![Entry::message(&e)],
        }
    }

    struct Find {
        entries: Vec<Entry>,
        next: usize,
    }

    fn find_first(path: &str, data: &mut FindDataW) -> isize {
        let entries = entries(path);
        let Some(first) = entries.first() else {
            unsafe { SetLastError(ERROR_NO_MORE_FILES) };
            return INVALID_HANDLE_VALUE;
        };
        fill(data, first);
        Box::into_raw(Box::new(Find { entries, next: 1 })) as isize
    }

    fn find_next(handle: isize, data: &mut FindDataW) -> bool {
        if handle == INVALID_HANDLE_VALUE || handle == 0 {
            return false;
        }
        // SAFETY: handle came from find_first and is not closed yet.
        let find = unsafe { &mut *(handle as *mut Find) };
        let Some(e) = find.entries.get(find.next) else { return false };
        fill(data, e);
        find.next += 1;
        true
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsInitW(plugin_nr: c_int, progress: Option<ProgressProcW>, log: Option<crate::tclog::LogProcW>, _request: *const c_void) -> c_int {
        *PLUGIN.lock().unwrap() = (plugin_nr, progress);
        *crate::tclog::PROC.lock().unwrap() = log.map(|l| (plugin_nr, l));
        *crate::tclog::MAIN.lock().unwrap() = Some(std::thread::current().id());
        crate::tclog::init_window();
        0
    }

    fn disconnect(root: &str) -> bool {
        let Some((host, _)) = paths::split(root) else { return false };
        crate::session::forget(&host);
        crate::log::line("info>", &format!("{host}: disconnected"));
        crate::tclog::disconnect(&host);
        true
    }

    /// The Disconnect button of Total Commander's connection bar: closes the host's ssh connection.
    #[unsafe(no_mangle)]
    pub extern "system" fn FsDisconnectW(root: *const u16) -> c_int {
        catch_unwind(|| disconnect(&wide_str(root))).unwrap_or(false) as c_int
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsDisconnect(root: *const c_char) -> c_int {
        catch_unwind(|| disconnect(&ansi_str(root))).unwrap_or(false) as c_int
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsInit(plugin_nr: c_int, _progress: *const c_void, _log: *const c_void, _request: *const c_void) -> c_int {
        PLUGIN.lock().unwrap().0 = plugin_nr;
        0
    }

    #[repr(C)]
    pub struct DefaultParams {
        size: c_int,
        version_low: u32,
        version_high: u32,
        ini: [c_char; 260],
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsSetDefaultParams(params: *const DefaultParams) {
        let _ = catch_unwind(|| {
            if params.is_null() {
                return;
            }
            // SAFETY: TC passes a filled FsDefaultParamStruct with a NUL-terminated ANSI path.
            let ini = unsafe { CStr::from_ptr((*params).ini.as_ptr()) }.to_string_lossy().into_owned();
            if !ini.is_empty() {
                *crate::config::INI.lock().unwrap() = Some(std::path::PathBuf::from(ini));
            }
        });
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsFindFirstW(path: *const u16, data: *mut FindDataW) -> isize {
        catch_unwind(|| {
            if data.is_null() {
                return INVALID_HANDLE_VALUE;
            }
            find_first(&wide_str(path), unsafe { &mut *data })
        })
        .unwrap_or_else(|_| {
            unsafe { SetLastError(ERROR_PATH_NOT_FOUND) };
            INVALID_HANDLE_VALUE
        })
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsFindNextW(handle: isize, data: *mut FindDataW) -> c_int {
        catch_unwind(|| !data.is_null() && find_next(handle, unsafe { &mut *data })).unwrap_or(false) as c_int
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsFindClose(handle: isize) -> c_int {
        if handle != INVALID_HANDLE_VALUE && handle != 0 {
            // SAFETY: handle came from find_first; TC closes it once.
            drop(unsafe { Box::from_raw(handle as *mut Find) });
        }
        0
    }

    fn to_ansi(w: &FindDataW, a: &mut FindDataA) {
        a.dwFileAttributes = w.dwFileAttributes;
        a.ftCreationTime = w.ftCreationTime;
        a.ftLastAccessTime = w.ftLastAccessTime;
        a.ftLastWriteTime = w.ftLastWriteTime;
        a.nFileSizeHigh = w.nFileSizeHigh;
        a.nFileSizeLow = w.nFileSizeLow;
        a.dwReserved0 = 0;
        a.dwReserved1 = 0;
        a.cFileName = [0; 260];
        for (i, &c) in w.cFileName.iter().take_while(|&&c| c != 0).take(259).enumerate() {
            a.cFileName[i] = (if c < 128 { c as u8 } else { b'?' }) as _;
        }
        a.cAlternateFileName = [0; 14];
    }

    fn zeroed_w() -> FindDataW {
        // SAFETY: plain C struct; all-zero is valid.
        unsafe { std::mem::zeroed() }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsFindFirst(path: *const c_char, data: *mut FindDataA) -> isize {
        catch_unwind(|| {
            if path.is_null() || data.is_null() {
                return INVALID_HANDLE_VALUE;
            }
            let mut w = zeroed_w();
            let h = find_first(&ansi_str(path), &mut w);
            to_ansi(&w, unsafe { &mut *data });
            h
        })
        .unwrap_or(INVALID_HANDLE_VALUE)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsFindNext(handle: isize, data: *mut FindDataA) -> c_int {
        catch_unwind(|| {
            let mut w = zeroed_w();
            let ok = !data.is_null() && find_next(handle, &mut w);
            if ok {
                to_ansi(&w, unsafe { &mut *data });
            }
            ok
        })
        .unwrap_or(false) as c_int
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsGetDefRootName(name: *mut c_char, maxlen: c_int) {
        let text = crate::ROOT_NAME.as_bytes();
        if name.is_null() || maxlen <= 0 {
            return;
        }
        let n = text.len().min(maxlen as usize - 1);
        // SAFETY: TC gives `maxlen` writable bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(text.as_ptr(), name.cast::<u8>(), n);
            *name.add(n) = 0;
        }
    }

    fn status(remote_dir: &str, start_end: c_int, op: c_int) {
        if op != 1 {
            // every operation but plain listing: shows what Total Commander does on Space, F5, search
            crate::log::line("dbug>", &format!("FsStatusInfo op {op} {} in {remote_dir}", if start_end == FS_STATUS_START { "start" } else { "end" }));
        }
        if !prefetch::walks_folders(op) {
            return;
        }
        let Some((host, dir)) = paths::split(remote_dir) else { return };
        if start_end == FS_STATUS_START { prefetch::start(&host, &dir) } else { prefetch::end(&host, &dir) }
    }

    /// Start and end of Total Commander operations: those that walk folders get the whole tree in one go.
    #[unsafe(no_mangle)]
    pub extern "system" fn FsStatusInfoW(remote_dir: *const u16, start_end: c_int, op: c_int) {
        let _ = catch_unwind(|| status(&wide_str(remote_dir), start_end, op));
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsStatusInfo(remote_dir: *const c_char, start_end: c_int, op: c_int) {
        let _ = catch_unwind(|| status(&ansi_str(remote_dir), start_end, op));
    }

    pub fn is_message(path: &str) -> bool {
        path.rsplit(['\\', '/']).next().is_some_and(|n| n.starts_with("! "))
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsExecuteFileW(_main_win: isize, remote: *mut u16, verb: *const u16) -> c_int {
        catch_unwind(|| {
            let path = wide_str(remote);
            if is_message(&path) {
                return FS_EXEC_OK; // an error shown as an entry: nothing to open
            }
            if wide_str(verb).eq_ignore_ascii_case("open") { FS_EXEC_YOURSELF } else { FS_EXEC_ERROR }
        })
        .unwrap_or(FS_EXEC_ERROR)
    }

    /// Copy to the PC. Read-only plugin: move is refused.
    pub fn get_file(remote: &str, local: &str, flags: c_int, progress: &mut dyn FnMut(u64) -> bool) -> c_int {
        if flags & FS_COPYFLAGS_MOVE != 0 || is_message(remote) {
            return FS_FILE_NOTSUPPORTED;
        }
        let Some((host, path)) = paths::split(remote) else { return FS_FILE_NOTFOUND };
        let local = std::path::Path::new(local);
        // RESUME (2) is welcome: rsync continues from what is there
        if local.exists() && flags & (FS_COPYFLAGS_OVERWRITE | 2) == 0 {
            return FS_FILE_EXISTS;
        }
        let known = known(&host, &path);
        let (size, mtime) = known.map_or((0, 0), |e| (e.size, e.mtime_ns));
        match crate::copy::get(&host, &path, local, size, mtime, progress) {
            crate::copy::End::Done => FS_FILE_OK,
            crate::copy::End::Aborted => FS_FILE_USERABORT,
            crate::copy::End::Failed(_) => FS_FILE_READERROR,
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsGetFileW(remote: *const u16, local: *const u16, copy_flags: c_int, _info: *const c_void) -> c_int {
        catch_unwind(|| {
            let (nr, proc_) = *PLUGIN.lock().unwrap();
            let mut progress = |percent: u64| -> bool {
                let Some(p) = proc_ else { return true };
                p(nr, remote, local, percent.min(100) as c_int) == 0
            };
            get_file(&wide_str(remote), &wide_str(local), copy_flags, &mut progress)
        })
        .unwrap_or(FS_FILE_READERROR)
    }

    const FS_ICON_USEDEFAULT: c_int = 0;
    const FS_ICON_EXTRACTED_DESTROY: c_int = 2;
    const FS_ICONFLAG_SMALL: c_int = 1;

    fn plugin_module() -> Option<*mut c_void> {
        use windows_sys::Win32::System::LibraryLoader::{
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleHandleExW,
        };
        let mut module = std::ptr::null_mut();
        let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        // SAFETY: asks for the module that contains this function; the handle is not kept.
        (unsafe { GetModuleHandleExW(flags, plugin_module as *const u16, &mut module) } != 0).then_some(module)
    }

    /// Host folders show the plugin's own icon (the one rbang embeds from //ICON).
    #[unsafe(no_mangle)]
    pub extern "system" fn FsExtractCustomIconW(remote: *mut u16, flags: c_int, icon: *mut isize) -> c_int {
        catch_unwind(|| {
            let path = wide_str(remote);
            let is_host = paths::split(&path).is_some_and(|(_, r)| r == "/") && !is_message(&path);
            if !is_host || icon.is_null() {
                return FS_ICON_USEDEFAULT;
            }
            let size = if flags & FS_ICONFLAG_SMALL != 0 { 16 } else { 32 };
            let Some(module) = plugin_module() else { return FS_ICON_USEDEFAULT };
            use windows_sys::Win32::UI::WindowsAndMessaging::{IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW};
            // SAFETY: resource 1 is the icon group rbang embeds; TC destroys the returned icon.
            let h = unsafe { LoadImageW(module, 1 as *const u16, IMAGE_ICON, size, size, LR_DEFAULTCOLOR) };
            if h.is_null() {
                return FS_ICON_USEDEFAULT;
            }
            unsafe { *icon = h as isize };
            FS_ICON_EXTRACTED_DESTROY
        })
        .unwrap_or(FS_ICON_USEDEFAULT)
    }

    // ---- the Size column (content fields of a file-system plugin, contentplug.h) ----

    const FT_NOMOREFIELDS: c_int = 0;
    const FT_NUMERIC_64: c_int = 2;
    const FT_STRING: c_int = 8;
    const FT_DATETIME: c_int = 10;
    const FT_STRINGW: c_int = 11;
    const FT_DELAYED: c_int = 0;
    const FT_FIELDEMPTY: c_int = -3;
    const CONTENT_DELAYIFSLOW: c_int = 1;

    /// (name, type, units)
    pub const FIELDS: [(&str, c_int, &str); 3] =
        [("Size", FT_STRING, ""), ("Bytes", FT_NUMERIC_64, "bytes|KB|MB|GB"), ("Measured", FT_DATETIME, "")];

    #[derive(Debug, PartialEq)]
    pub enum Value {
        Bytes(u64),
        Time(u64),
        Delayed,
        Empty,
    }

    /// The size of a file (from its listing) or a folder (measured on the server, refreshed in the background).
    pub fn size_value(path: &str, field: usize, may_delay: bool) -> Value {
        let Some((host, remote)) = paths::split(path) else { return Value::Empty };
        if remote == "/" || is_message(path) || sizes::virtual_fs(&remote) {
            return Value::Empty;
        }
        let entry = known(&host, &remote);
        if let Some(e) = entry.as_ref().filter(|e| !e.dir) {
            return if field == 2 { Value::Empty } else { Value::Bytes(e.size) };
        }
        let answer = |s: sizes::Size| if field == 2 { Value::Time(s.scanned * 1_000_000_000) } else { Value::Bytes(s.bytes) };
        // One run for the folder being looked at covers all its subfolders; at the top level each folder runs
        // alone (a run over / would measure every volume before showing anything).
        let parent = paths::parent(&remote);
        let job = if parent == "/" { remote.clone() } else { parent };
        if let Some(s) = sizes::lookup(&host, &remote) {
            if crate::now_unix().saturating_sub(s.scanned) > crate::config::size_max_age_secs() {
                sizes::refresh(&host, &job); // show the last value now, a fresh one next time
            }
            return answer(s);
        }
        sizes::refresh(&host, &job);
        if may_delay {
            return Value::Delayed; // Total Commander asks again from a background thread
        }
        if crate::tclog::on_main_thread() {
            return Value::Empty; // never hold up Total Commander's window (sorting asks here): shown next time
        }
        crate::log::line("dbug>", &format!("Size column waits for {host}:{job}"));
        if !sizes::wait(&host, &job) {
            return Value::Empty;
        }
        sizes::lookup(&host, &remote).map_or(Value::Empty, answer)
    }

    fn put_text(value: *mut c_void, maxlen: c_int, text: &str, wide: bool) -> c_int {
        if wide {
            let w: Vec<u16> = text.encode_utf16().take((maxlen as usize / 2).saturating_sub(1)).chain(Some(0)).collect();
            unsafe { std::ptr::copy_nonoverlapping(w.as_ptr(), value.cast::<u16>(), w.len()) };
            FT_STRINGW
        } else {
            let b: Vec<u8> = text.bytes().take((maxlen as usize).saturating_sub(1)).chain(Some(0)).collect();
            unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), value.cast::<u8>(), b.len()) };
            FT_STRING
        }
    }

    fn content_value(path: &str, field: c_int, unit: c_int, value: *mut c_void, maxlen: c_int, flags: c_int, wide: bool) -> c_int {
        if field < 0 || field as usize >= FIELDS.len() || value.is_null() {
            return FT_FIELDEMPTY;
        }
        crate::tclog::flush();
        match size_value(path, field as usize, flags & CONTENT_DELAYIFSLOW != 0) {
            Value::Delayed => FT_DELAYED,
            Value::Empty => FT_FIELDEMPTY,
            Value::Bytes(b) if field == 0 => put_text(value, maxlen, &sizes::human(b), wide),
            Value::Bytes(b) => {
                let v = b >> (10 * unit.clamp(0, 3));
                unsafe { *(value as *mut i64) = v as i64 };
                FT_NUMERIC_64
            }
            Value::Time(ns) => {
                unsafe { *(value as *mut FILETIME) = filetime(ns) };
                FT_DATETIME
            }
        }
    }

    fn put_ansi(dst: *mut c_char, maxlen: c_int, s: &str) {
        if dst.is_null() || maxlen <= 0 {
            return;
        }
        let n = s.len().min(maxlen as usize - 1);
        unsafe {
            std::ptr::copy_nonoverlapping(s.as_ptr(), dst.cast::<u8>(), n);
            *dst.add(n) = 0;
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsContentGetSupportedField(index: c_int, name: *mut c_char, units: *mut c_char, maxlen: c_int) -> c_int {
        catch_unwind(|| {
            let Some((n, t, u)) = usize::try_from(index).ok().and_then(|i| FIELDS.get(i)) else { return FT_NOMOREFIELDS };
            put_ansi(name, maxlen, n);
            put_ansi(units, maxlen, u);
            *t
        })
        .unwrap_or(FT_NOMOREFIELDS)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsContentGetValueW(path: *const u16, field: c_int, unit: c_int, value: *mut c_void, maxlen: c_int, flags: c_int) -> c_int {
        catch_unwind(|| content_value(&wide_str(path), field, unit, value, maxlen, flags, true)).unwrap_or(FT_FIELDEMPTY)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsContentGetValue(path: *const c_char, field: c_int, unit: c_int, value: *mut c_void, maxlen: c_int, flags: c_int) -> c_int {
        catch_unwind(|| content_value(&ansi_str(path), field, unit, value, maxlen, flags, false)).unwrap_or(FT_FIELDEMPTY)
    }

    /// Leaving a folder: stop waiting for sizes (the measuring itself goes on and fills the cache).
    #[unsafe(no_mangle)]
    pub extern "system" fn FsContentStopGetValueW(_path: *const u16) {
        sizes::STOP.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsContentStopGetValue(_path: *const c_char) {
        sizes::STOP.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    /// The columns Total Commander shows inside the plugin by default: name, extension, Size (folders too), date.
    #[unsafe(no_mangle)]
    pub extern "system" fn FsContentGetDefaultView(contents: *mut c_char, headers: *mut c_char, widths: *mut c_char, options: *mut c_char, maxlen: c_int) -> c_int {
        catch_unwind(|| {
            // tc.size is where Total Commander writes the result of Space; Total is the measured folder size
            put_ansi(contents, maxlen, "[=tc.size]\\n[=<fs>.Size]\\n[=tc.writedate] [=tc.writetime]");
            put_ansi(headers, maxlen, "Size\\nTotal\\nDate");
            put_ansi(widths, maxlen, "148,30,-80,-70,120");
            put_ansi(options, maxlen, "-1|0");
            1
        })
        .unwrap_or(0)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn times_convert_to_filetime() {
            let ft = filetime(1_500_000_000_000_000_000);
            let t = (ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64;
            assert_eq!(t, 131_444_736_000_000_000);
            assert_eq!((filetime(0).dwLowDateTime, filetime(0).dwHighDateTime), (0xFFFF_FFFE, 0xFFFF_FFFF));
        }

        #[test]
        fn entries_fill_find_data() {
            let mut d = zeroed_w();
            fill(&mut d, &Entry { name: "Ünïcode.jpg".into(), dir: false, size: 5_000_000_000, mtime_ns: 1 });
            assert_eq!((d.nFileSizeHigh, d.nFileSizeLow), (1, 705_032_704));
            assert_eq!(String::from_utf16_lossy(&d.cFileName[..11]), "Ünïcode.jpg");
            let mut a: FindDataA = unsafe { std::mem::zeroed() };
            to_ansi(&d, &mut a);
            let name: Vec<u8> = a.cFileName[..11].iter().map(|&c| c as u8).collect();
            assert_eq!(&name, b"?n?code.jpg");
        }

        #[test]
        fn root_name_is_written_and_terminated() {
            let mut buf = [1 as c_char; 8];
            FsGetDefRootName(buf.as_mut_ptr(), 8);
            assert_eq!(unsafe { CStr::from_ptr(buf.as_ptr()) }.to_str().unwrap(), "rsync s");
        }

        #[test]
        fn error_entries_are_not_opened_or_copied_and_move_is_refused() {
            assert!(is_message("\\nas\\! cannot connect"));
            assert_eq!(get_file("\\nas\\! cannot connect", "C:\\nope", 0, &mut |_| true), FS_FILE_NOTSUPPORTED);
            assert_eq!(get_file("\\nas\\a", "C:\\nope", FS_COPYFLAGS_MOVE, &mut |_| true), FS_FILE_NOTSUPPORTED);
        }

        #[test]
        fn file_sizes_come_from_the_listing() {
            remember("h", "/d", &[Entry { name: "f".into(), dir: false, size: 42, mtime_ns: 0 }]);
            assert_eq!(size_value("\\h\\d\\f", 0, true), Value::Bytes(42));
            assert_eq!(size_value("\\h", 0, true), Value::Empty);
            let wanted = wide_z("\\h\\d\\f");
            let mut buf = [0u16; 32];
            let t = FsContentGetValueW(wanted.as_ptr(), 0, 0, buf.as_mut_ptr().cast(), 64, 0);
            assert_eq!(t, FT_STRINGW);
            assert_eq!(wide_str(buf.as_ptr()), "42 B");
            let mut n = 0i64;
            assert_eq!(FsContentGetValueW(wanted.as_ptr(), 1, 0, (&mut n as *mut i64).cast(), 8, 0), FT_NUMERIC_64);
            assert_eq!(n, 42);
        }

        #[test]
        fn fields_are_declared() {
            let mut name = [0 as c_char; 64];
            let mut units = [0 as c_char; 64];
            assert_eq!(FsContentGetSupportedField(1, name.as_mut_ptr(), units.as_mut_ptr(), 64), FT_NUMERIC_64);
            assert_eq!(unsafe { CStr::from_ptr(units.as_ptr()) }.to_str().unwrap(), "bytes|KB|MB|GB");
            assert_eq!(FsContentGetSupportedField(3, name.as_mut_ptr(), units.as_mut_ptr(), 64), FT_NOMOREFIELDS);
        }
    }
}

/// Against a real host: `rbang test rsyncfs.rs --ignored --nocapture`, host from RSYNCFS_TEST_HOST.
#[cfg(test)]
mod live {
    use crate::{remote, sizes, wfx};

    fn host() -> String {
        std::env::var("RSYNCFS_TEST_HOST").unwrap_or_else(|_| "raisercostin3.synology.me".into())
    }

    #[test]
    #[ignore]
    fn browses_the_root_and_a_folder() {
        let h = host();
        let t = std::time::Instant::now();
        let root = remote::list(&h, "/").expect("list /");
        println!("/ has {} entries in {:.2}s", root.len(), t.elapsed().as_secs_f64());
        assert!(root.iter().any(|e| e.name == "etc" && e.dir));
        let t = std::time::Instant::now();
        let etc = remote::list(&h, "/etc").expect("list /etc");
        println!("/etc has {} entries in {:.2}s (same connection)", etc.len(), t.elapsed().as_secs_f64());
        assert!(etc.iter().any(|e| !e.dir && e.size > 0 && e.mtime_ns > 0));
        let missing = wfx::entries(&format!("\\{h}\\no-such-folder-rsyncfs"));
        assert!(missing[0].name.starts_with("! "), "{:?}", missing[0].name);
    }

    #[test]
    #[ignore]
    fn a_whole_tree_in_one_call() {
        let h = host();
        let t = std::time::Instant::now();
        let tree = remote::tree(&h, "/etc").expect("tree");
        let files: usize = tree.values().map(|v| v.iter().filter(|e| !e.dir).count()).sum();
        println!("/etc: {} folders, {files} files in {:.2}s", tree.len(), t.elapsed().as_secs_f64());
        assert!(tree.len() > 1);
    }

    #[test]
    #[ignore]
    fn folder_sizes_measured_in_the_background() {
        let h = host();
        sizes::refresh(&h, "/etc");
        assert!(sizes::scanning(&h, "/etc"));
        assert!(sizes::wait(&h, "/etc"));
        let s = sizes::lookup(&h, "/etc").expect("size of /etc");
        println!("/etc = {} ({} bytes)", sizes::human(s.bytes), s.bytes);
        assert!(s.bytes > 0);
    }

    /// An address nobody answers (packets vanish): the connect timeout ends the wait, the next try fails at once.
    #[test]
    #[ignore]
    fn an_unreachable_host_costs_one_short_wait() {
        let h = "root@10.255.255.1";
        let t = std::time::Instant::now();
        let first = wfx::entries(&format!("\\{h}"));
        let first_wait = t.elapsed();
        println!("first: {:?} after {:.1}s", first[0].name, first_wait.as_secs_f64());
        assert!(first[0].name.starts_with("! ") && first_wait.as_secs() < 12);
        let t = std::time::Instant::now();
        let again = wfx::entries(&format!("\\{h}\\etc"));
        println!("again: {:?} after {:.3}s", again[0].name, t.elapsed().as_secs_f64());
        assert!(again[0].name.contains("tries again in") && t.elapsed().as_millis() < 200);
    }

    /// Cancel in Total Commander's progress dialog ends a wait at once.
    #[test]
    #[ignore]
    fn cancel_in_the_progress_dialog_stops_waiting() {
        extern "system" fn cancel(_: std::ffi::c_int, _: *const u16, _: *const u16, _: std::ffi::c_int) -> std::ffi::c_int {
            1
        }
        let h = "root@10.255.255.2";
        let t = std::time::Instant::now();
        let r = crate::waiting::with(0, Some(cancel), "Listing /".into(), || wfx::entries(&format!("\\{h}")));
        println!("{:?} after {:.2}s", r[0].name, t.elapsed().as_secs_f64());
        assert!(t.elapsed().as_secs_f64() < 2.0 && r[0].name.starts_with("! "));
    }

    /// A folder with files the user may read by rsync too (Synology: a home or shared folder, not /etc).
    fn data_dir() -> String {
        std::env::var("RSYNCFS_TEST_DIR").unwrap_or_else(|_| "/var/services/homes/raisercostin".into())
    }

    #[test]
    #[ignore]
    fn copies_a_file_by_stream_and_by_rsync() {
        let h = host();
        let d = data_dir();
        let tc_dir = format!("\\{h}{}", d.replace('/', "\\"));
        let list = wfx::entries(&tc_dir);
        let mut files: Vec<_> = list.iter().filter(|e| !e.dir && e.size > 0 && e.size < 10_000_000).cloned().collect();
        files.sort_by_key(|e| e.size);
        let f = files.first().expect("a small file in the data folder").clone();
        let dir = std::env::temp_dir().join("rsyncfs-test");
        let _ = std::fs::create_dir_all(&dir);
        let local = dir.join(&f.name);
        let _ = std::fs::remove_file(&local);
        let remote = format!("{tc_dir}\\{}", f.name);
        println!("copying {remote} ({} bytes)", f.size);
        assert_eq!(wfx::get_file(&remote, &local.display().to_string(), 0, &mut |_| true), 0, "stream copy");
        assert_eq!(std::fs::metadata(&local).unwrap().len(), f.size);
        // the file exists now: overwrite goes through rsync (delta)
        assert_eq!(wfx::get_file(&remote, &local.display().to_string(), 1, &mut |_| true), 0, "rsync copy");
        assert_eq!(std::fs::metadata(&local).unwrap().len(), f.size);
    }
}
