//DESCRIPTION install Total Commander plugins from buckets (git repos of rbang scripts), built on your PC with rbang; Total Commander file-system plugin
//DEPS windows-sys:0.59:Win32_Foundation,Win32_Security,Win32_Storage_FileSystem,Win32_System_LibraryLoader,Win32_System_Threading,Win32_UI_WindowsAndMessaging
//ICON <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
//ICON <path d="M4 10l12-6 12 6v13l-12 6-12-6z" fill="#c98a3a"/><path d="M4 10l12 6 12-6M16 16v13" stroke="#7a4f1c" stroke-width="1.6" fill="none"/>
//ICON <circle cx="24" cy="24" r="6.5" fill="#2f9e5b"/><path d="M24 20.5v7M20.5 24h7" stroke="#fff" stroke-width="2.2"/></svg>
//OUTPUT ${NAME}.wfx64
//PACKAGE ${NAME}.zip
//FILE pluginst.inf [plugininstall]
//FILE pluginst.inf description=${NAME} - ${DESCRIPTION}
//FILE pluginst.inf type=wfx
//FILE pluginst.inf file=${NAME}.wfx
//FILE pluginst.inf defaultdir=${NAME}
//FILE pluginst.inf version=${VERSION}

//! ownplugins - a plugin manager inside Total Commander, as a file-system plugin (`\\\ownplugins`):
//!
//! - `Buckets`: git repos of plugins (default: github.com/raisercostin/totalcmd-rust-plugins); `[Add bucket]`,
//!   F8 removes one, `[Update buckets]` pulls them all.
//! - `Available`: every plugin of every bucket: a top-level folder `<name>/` holding the rbang script `<name>.rs`.
//!   Type, version and description come from the script header. Each is a folder with its source, its readme and
//!   `[Build with rbang and install]`: Enter on it builds the plugin on this PC with `rbang build`, then tells Total
//!   Commander to open the built zip, so Total Commander's own install question takes over.
//! - `Installed`: the plugins Total Commander has (wincmd.ini), with their version.
//!
//! Distribution is the script alone: Rust and rbang on the PC build it.
//!
//!   rbang build ownplugins.rs                         # ownplugins.wfx64 and the install package ownplugins.zip
//!   rbang test ownplugins.rs                          # unit tests
//!   rbang test ownplugins.rs --ignored --nocapture    # live: clones the default bucket, builds a plugin
#![crate_type = "cdylib"]

const VERSION: &str = "0.2.1";

pub const ROOT_NAME: &str = "ownplugins";
pub const DEFAULT_BUCKET: &str = "https://github.com/raisercostin/totalcmd-rust-plugins";

pub const AVAILABLE: &str = "Available";
pub const INSTALLED: &str = "Installed";
pub const BUCKETS: &str = "Buckets";
/// Actions are shown in brackets, apart from plugins and files.
/// No dots in action names: Total Commander shows the text after the last dot as the extension.
pub const ADD_BUCKET: &str = "[Add bucket]";
pub const UPDATE_BUCKETS: &str = "[Update buckets]";
/// Inside `Available\<plugin>`: the entry whose Enter builds and installs it.
pub const BUILD: &str = "[ ] Build with rbang and install";
/// Inside `Available\<plugin>` when Total Commander has it: rebuild and update; `[x] Installed ...` uninstalls.
pub const REBUILD: &str = "[Rebuild with rbang and reinstall]";
/// The bucket has a newer version than Total Commander (both in the Version and Installed columns).
pub const UPDATE: &str = "[Update with rbang]";
pub const INSTALLED_MARK: &str = "[x] ";
/// Total Commander's internal command "Conf: Plugins" (TOTALCMD.INC), sent as WM_USER+51.
pub const CM_PLUGINS_CONFIG: usize = 484;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub mtime_ns: u64,
    pub size: u64,
    /// The columns: Version, Installed, Description.
    pub version: String,
    pub installed: String,
    pub description: String,
}

impl Entry {
    pub fn folder(name: &str) -> Self {
        Entry { name: name.into(), dir: true, mtime_ns: 0, size: 0, version: String::new(), installed: String::new(), description: String::new() }
    }
    pub fn file(name: &str, description: &str) -> Self {
        Entry { dir: false, description: description.into(), ..Entry::folder(name) }
    }
    pub fn message(text: &str) -> Self {
        Entry::file(&format!("! {} (ownplugins {VERSION})", text.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|', '\n', '\r'], " ")), "")
    }
}

fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Where the log and the bucket clones live: with Total Commander, in the plugin's own folder
/// (plugins\ownplugins, next to ownplugins.wfx64), so they go where Total Commander's settings go (scoop: its
/// persist folder) and leave with the plugin folder. OWNPLUGINS_DATA overrides it; tests use
/// %LOCALAPPDATA%\ownplugins-test (the test binary's folder is rbang's cache).
fn data_dir() -> std::path::PathBuf {
    if let Some(d) = std::env::var_os("OWNPLUGINS_DATA") {
        return d.into();
    }
    let local = || std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    if cfg!(test) {
        return local().join("ownplugins-test");
    }
    wfx::own_dir().unwrap_or_else(|| local().join("ownplugins"))
}

/// A line per useful action in ownplugins.log, in data_dir.
mod log {
    use std::io::Write;

    pub fn line(label: &str, msg: &str) {
        let d = crate::data_dir();
        let _ = std::fs::create_dir_all(&d);
        let p = d.join("ownplugins.log");
        if std::fs::metadata(&p).is_ok_and(|m| m.len() > 1_000_000) {
            let _ = std::fs::rename(&p, d.join("ownplugins.log.1"));
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
            let _ = writeln!(f, "{} {label} {msg}", crate::now_unix());
        }
    }
}

/// Settings in Total Commander's fsplugin.ini, section [ownplugins]: `Buckets=<url> <url> ...`.
mod config {
    use std::path::PathBuf;
    use std::sync::Mutex;

    pub const SECTION: &str = "ownplugins";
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
                        return Some(v.trim().to_string());
                    }
                }
            }
        }
        None
    }

    /// Ini text with `key=value` set in `[section]`, everything else unchanged (line endings included).
    pub fn set_value(text: &str, section: &str, key: &str, val: &str) -> String {
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let line = format!("{key}={val}");
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        let is_header = |l: &String| l.trim().strip_prefix('[').and_then(|l| l.strip_suffix(']')).is_some_and(|n| n.trim().eq_ignore_ascii_case(section));
        match lines.iter().position(is_header) {
            None => {
                if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.push(format!("[{section}]"));
                lines.push(line);
            }
            Some(h) => {
                let end = lines[h + 1..].iter().position(|l| l.trim().starts_with('[')).map_or(lines.len(), |i| h + 1 + i);
                match (h + 1..end).find(|&i| lines[i].split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))) {
                    Some(i) => lines[i] = line,
                    None => {
                        let at = (h + 1..end).rev().find(|&i| !lines[i].trim().is_empty()).map_or(h + 1, |i| i + 1);
                        lines.insert(at, line);
                    }
                }
            }
        }
        let mut out = lines.join(eol);
        out.push_str(eol);
        out
    }

    fn read() -> String {
        let path = INI.lock().unwrap().clone();
        // byte for byte (Latin-1): other plugins' settings in any ANSI code page stay as they are
        path.and_then(|p| std::fs::read(p).ok()).map(|b| b.iter().map(|&c| c as char).collect()).unwrap_or_default()
    }

    /// The bucket URLs; the default bucket while nothing is saved.
    pub fn buckets() -> Vec<String> {
        match value(&read(), SECTION, "Buckets") {
            Some(v) => v.split_whitespace().map(str::to_string).collect(),
            None => vec![crate::DEFAULT_BUCKET.to_string()],
        }
    }

    pub fn save_buckets(urls: &[String]) -> Result<(), String> {
        let path = INI.lock().unwrap().clone().ok_or("Total Commander did not say where its plugin ini is")?;
        let out: Vec<u8> = set_value(&read(), SECTION, "Buckets", &urls.join(" ")).chars().map(|c| c as u32 as u8).collect();
        std::fs::write(&path, out).map_err(|e| format!("cannot write {}: {e}", path.display()))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn buckets_are_one_line_set_in_place() {
            let ini = "[sftp]\r\nx=1\r\n\r\n[ownplugins]\r\nBuckets=a\r\n\r\n[other]\r\ny=2\r\n";
            assert_eq!(value(ini, SECTION, "buckets").as_deref(), Some("a"));
            assert_eq!(set_value(ini, SECTION, "Buckets", "a b"), "[sftp]\r\nx=1\r\n\r\n[ownplugins]\r\nBuckets=a b\r\n\r\n[other]\r\ny=2\r\n");
            assert_eq!(set_value("", SECTION, "Buckets", "a"), "[ownplugins]\nBuckets=a\n");
        }
    }
}

/// Programs run for the user (git, rbang): no console window, output into a file, Total Commander's progress
/// dialog while they run (Cancel kills them). Synchronous: the plugin starts no threads of its own.
mod run {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    pub type Progress<'a> = &'a mut dyn FnMut(&str, u64) -> bool;

    /// A program on PATH (`name.exe`, `.cmd`, `.bat`), or the path in the environment variable `env`.
    pub fn find(name: &str, env: &str) -> Option<PathBuf> {
        if let Some(p) = std::env::var_os(env).map(PathBuf::from).filter(|p| p.exists()) {
            return Some(p);
        }
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path).flat_map(|d| ["exe", "cmd", "bat"].map(|e| d.join(format!("{name}.{e}")))).find(|p| p.is_file())
    }

    pub struct Ran {
        pub ok: bool,
        pub output: String,
    }

    /// Runs `exe args` in `dir`; `progress(what, seconds)` is asked every 200 ms, false = cancel.
    pub fn run(exe: &Path, args: &[&str], dir: Option<&Path>, what: &str, progress: Progress) -> Result<Ran, String> {
        use std::os::windows::process::CommandExt;
        let shown = format!("{} {}", exe.file_stem().unwrap_or_default().to_string_lossy(), args.join(" "));
        crate::log::line("call>", &shown);
        let out_path = std::env::temp_dir().join(format!("ownplugins-{}-{}.log", std::process::id(), crate::now_unix()));
        let out = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
        let err = out.try_clone().map_err(|e| e.to_string())?;
        let mut c = Command::new(exe);
        c.args(args).stdin(Stdio::null()).stdout(out).stderr(err).creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        if let Some(d) = dir {
            c.current_dir(d);
        }
        let started = Instant::now();
        let mut child = c.spawn().map_err(|e| format!("cannot start {}: {e}", exe.display()))?;
        let status = loop {
            if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
                break Some(s);
            }
            if !progress(what, started.elapsed().as_secs()) {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(200));
        };
        let output = String::from_utf8_lossy(&std::fs::read(&out_path).unwrap_or_default()).into_owned();
        let _ = std::fs::remove_file(&out_path);
        let secs = started.elapsed().as_secs_f64();
        match status {
            None => {
                crate::log::line("warn>", &format!("{shown}: cancelled after {secs:.1}s"));
                Err("cancelled".into())
            }
            Some(s) => {
                let label = if s.success() { "info>" } else { "fail>" };
                crate::log::line(label, &format!("{shown}: exit {} in {secs:.1}s", s.code().unwrap_or(-1)));
                Ok(Ran { ok: s.success(), output })
            }
        }
    }

    /// The last non-empty lines of an output, for an error message.
    pub fn tail(output: &str, n: usize) -> String {
        let lines: Vec<&str> = output.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
        lines[lines.len().saturating_sub(n)..].join("\n")
    }
}

/// Buckets: git repos with one plugin per top-level folder, cloned into buckets\ in data_dir.
mod bucket {
    use std::path::{Path, PathBuf};

    /// `https://github.com/raisercostin/totalcmd-rust-plugins(.git)` → `totalcmd-rust-plugins`.
    pub fn name(url: &str) -> String {
        url.trim_end_matches('/').rsplit(['/', '\\', ':']).next().unwrap_or(url).trim_end_matches(".git").to_string()
    }

    pub fn dir(url: &str) -> PathBuf {
        crate::data_dir().join("buckets").join(name(url))
    }

    #[derive(Clone, Debug, PartialEq)]
    pub struct Plugin {
        pub name: String,
        pub kind: String,
        pub version: String,
        pub description: String,
        pub script: PathBuf,
        pub bucket: String,
    }

    /// Type, version, description and package name from a script header.
    pub fn header(text: &str) -> (String, String, String, Option<String>) {
        let (mut kind, mut version, mut description, mut package) = (String::new(), String::new(), String::new(), None);
        for line in text.lines() {
            if let Some(d) = line.strip_prefix("//DESCRIPTION ") {
                description = d.trim().to_string();
            } else if let Some(t) = line.strip_prefix("//FILE pluginst.inf type=") {
                kind = t.trim().to_string();
            } else if let Some(p) = line.strip_prefix("//PACKAGE ") {
                package = Some(p.trim().to_string());
            } else if let Some(v) = line.trim_start_matches("pub ").strip_prefix("const VERSION: &str = \"") {
                if version.is_empty() {
                    version = v.trim_end_matches(['"', ';']).to_string();
                }
            }
        }
        // the description says what it does; "; Total Commander ... plugin" is the type, shown apart
        if let Some((what, _)) = description.rsplit_once("; Total Commander") {
            description = what.to_string();
        }
        (kind, version, description, package)
    }

    /// The plugins of a cloned bucket: every `<name>/<name>.rs`.
    pub fn plugins(url: &str, root: &Path) -> Vec<Plugin> {
        let mut out = Vec::new();
        let Ok(dirs) = std::fs::read_dir(root) else { return out };
        for d in dirs.flatten() {
            let name = d.file_name().to_string_lossy().into_owned();
            let script = d.path().join(format!("{name}.rs"));
            if name.starts_with('.') || !script.is_file() {
                continue;
            }
            let text = std::fs::read_to_string(&script).unwrap_or_default();
            let (kind, version, description, _) = header(&text);
            if kind.is_empty() {
                continue; // a script, but not a Total Commander plugin
            }
            out.push(Plugin { name, kind, version, description, script, bucket: self::name(url) });
        }
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out
    }

    /// The zip `rbang build` writes for a script (its //PACKAGE, `${NAME}` filled in).
    pub fn package(script: &Path) -> Option<PathBuf> {
        let text = std::fs::read_to_string(script).ok()?;
        let name = script.file_stem()?.to_string_lossy().into_owned();
        let pkg = header(&text).3?.replace("${NAME}", &name);
        Some(script.with_file_name(pkg))
    }

    /// Clones the bucket, or pulls it when `force` or its last update is older than an hour.
    pub fn sync(url: &str, force: bool, progress: crate::run::Progress) -> Result<(), String> {
        let dir = dir(url);
        let stamp = dir.join(".git").join("FETCH_HEAD");
        let fresh = std::fs::metadata(&stamp).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() < 3600);
        if dir.join(".git").is_dir() && fresh && !force {
            return Ok(());
        }
        let git = crate::run::find("git", "OWNPLUGINS_GIT").ok_or("git is not on PATH (needed to fetch buckets); install Git for Windows")?;
        let ran = if dir.join(".git").is_dir() {
            // a shallow clone cannot fast-forward once the remote has new commits ("Not possible to
            // fast-forward"): fetch the newest commit alone and move the clone to it. The clone is a cache:
            // nobody commits in it, and reset --hard keeps the untracked build outputs.
            let d = dir.display().to_string();
            let what = format!("Updating bucket {}", name(url));
            let fetched = crate::run::run(&git, &["-C", &d, "fetch", "--depth", "1", "origin"], None, &what, &mut *progress)?;
            if fetched.ok { crate::run::run(&git, &["-C", &d, "reset", "--hard", "FETCH_HEAD"], None, &what, progress)? } else { fetched }
        } else {
            std::fs::create_dir_all(dir.parent().unwrap()).map_err(|e| e.to_string())?;
            let d = dir.display().to_string();
            crate::run::run(&git, &["clone", "--depth", "1", url, &d], None, &format!("Fetching bucket {}", name(url)), progress)?
        };
        if !ran.ok {
            return Err(format!("git: {}", crate::run::tail(&ran.output, 3)));
        }
        // pull leaves FETCH_HEAD; a fresh clone does not: mark it for the hour rule
        let _ = std::fs::write(&stamp, b"");
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn names_and_headers() {
            assert_eq!(name("https://github.com/raisercostin/totalcmd-rust-plugins"), "totalcmd-rust-plugins");
            assert_eq!(name("https://git.example.com/x/y.git/"), "y");
            let h = "//DESCRIPTION shows things; Total Commander lister plugin\n//PACKAGE ${NAME}.zip\n//FILE pluginst.inf type=wlx\nconst VERSION: &str = \"0.3.0\";\n";
            assert_eq!(header(h), ("wlx".into(), "0.3.0".into(), "shows things".into(), Some("${NAME}.zip".into())));
        }

        #[test]
        fn a_bucket_folder_lists_its_plugins() {
            let root = std::env::temp_dir().join(format!("ownplugins-bucket-{}", std::process::id()));
            for (dir, text) in [
                ("zeta", "//DESCRIPTION z; Total Commander content plugin\n//FILE pluginst.inf type=wdx\nconst VERSION: &str = \"1.0.0\";\n"),
                ("Alpha", "//DESCRIPTION a\n//FILE pluginst.inf type=wfx\n"),
                ("tool", "//DESCRIPTION a script, no plugin\n"),
            ] {
                std::fs::create_dir_all(root.join(dir)).unwrap();
                std::fs::write(root.join(dir).join(format!("{dir}.rs")), text).unwrap();
            }
            std::fs::create_dir_all(root.join("empty")).unwrap();
            let got = plugins("https://x/b", &root);
            assert_eq!(got.iter().map(|p| (p.name.as_str(), p.kind.as_str(), p.version.as_str())).collect::<Vec<_>>(), [("Alpha", "wfx", ""), ("zeta", "wdx", "1.0.0")]);
            assert_eq!(got[1].description, "z");
            assert_eq!(got[0].bucket, "b");
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

/// The plugins Total Commander has: wincmd.ini [FileSystemPlugins], [ContentPlugins], [ListerPlugins],
/// [PackerPlugins], with the version from the pluginst.inf next to them (when the install left one).
mod installed {
    use std::path::{Path, PathBuf};

    #[derive(Clone, Debug, PartialEq)]
    pub struct Plugin {
        pub name: String,
        pub kind: String,
        pub path: String,
    }

    /// wincmd.ini: %COMMANDER_INI% (set inside Total Commander), else next to fsplugin.ini.
    pub fn wincmd_ini() -> Option<PathBuf> {
        if let Some(p) = std::env::var_os("COMMANDER_INI").map(PathBuf::from).filter(|p| p.exists()) {
            return Some(p);
        }
        let fs = crate::config::INI.lock().unwrap().clone()?;
        Some(fs.with_file_name("wincmd.ini")).filter(|p| p.exists())
    }

    pub fn parse(text: &str) -> Vec<Plugin> {
        let mut out: Vec<Plugin> = Vec::new();
        let mut kind = "";
        for line in text.lines() {
            let line = line.trim();
            if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                kind = match s.to_ascii_lowercase().as_str() {
                    "filesystemplugins" => "wfx",
                    "contentplugins" => "wdx",
                    "listerplugins" => "wlx",
                    "packerplugins" => "wcx",
                    _ => "",
                };
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let path = match kind {
                "" => continue,
                "wcx" => v.split_once(',').map_or(v, |(_, p)| p),
                "wdx" | "wlx" if !k.chars().all(|c| c.is_ascii_digit()) => continue, // 0_detect=, 0_flags=
                _ => v,
            }
            .trim();
            if path.is_empty() || k.starts_with('$') || out.iter().any(|p| p.path.eq_ignore_ascii_case(path)) {
                continue;
            }
            let name = Path::new(&path.replace('\\', "/")).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            out.push(Plugin { name, kind: kind.into(), path: path.into() });
        }
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out
    }

    pub fn list() -> Result<Vec<Plugin>, String> {
        let ini = wincmd_ini().ok_or("cannot find wincmd.ini (COMMANDER_INI is not set)")?;
        let bytes = std::fs::read(&ini).map_err(|e| format!("{}: {e}", ini.display()))?;
        Ok(parse(&bytes.iter().map(|&c| c as char).collect::<String>()))
    }

    /// `%COMMANDER_PATH%\plugins\x\x.wfx` → a real path.
    pub fn expand(path: &str) -> PathBuf {
        let tc = std::env::var("COMMANDER_PATH").unwrap_or_default();
        PathBuf::from(path.replace("%COMMANDER_PATH%", &tc))
    }

    /// The version= of the pluginst.inf in the plugin's folder.
    pub fn version(p: &Plugin) -> String {
        let inf = expand(&p.path).with_file_name("pluginst.inf");
        let text = std::fs::read(inf).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        text.lines().find_map(|l| l.trim().strip_prefix("version=")).unwrap_or("").trim().to_string()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn plugins_from_every_section() {
            let ini = "[PackerPlugins]\r\niso=192,%COMMANDER_PATH%\\plugins\\wcx\\ISO\\iso.wcx\r\nnrg=192,%COMMANDER_PATH%\\plugins\\wcx\\ISO\\iso.wcx\r\n\
                       [PackerPlugins64]\r\n$checksum$=1\r\nexts=iso*\r\n[ContentPlugins]\r\n0=%COMMANDER_PATH%\\plugins\\etc\\linktarget\\linktarget.wdx\r\n0_detect=\r\n\
                       [ListerPlugins]\r\n0=C:\\p\\SQLiteFreeViewer.wlx\r\n0_detect=\"EXT=\"DB\"\"\r\n[FileSystemPlugins]\r\nownrsyncssh=%COMMANDER_PATH%\\plugins\\ownrsyncssh\\ownrsyncssh.wfx\r\n\
                       [FileSystemPlugins64]\r\n$checksum$=2\r\nownrsyncssh=1\r\n[left]\r\npath=c:\\\r\n";
            let got: Vec<(String, String)> = parse(ini).into_iter().map(|p| (p.name, p.kind)).collect();
            let want = [("iso", "wcx"), ("linktarget", "wdx"), ("ownrsyncssh", "wfx"), ("SQLiteFreeViewer", "wlx")];
            assert_eq!(got, want.map(|(a, b)| (a.to_string(), b.to_string())));
        }
    }
}

/// The folders: listings, and what Enter / F3 / F8 do in them.
mod view {
    use crate::{ADD_BUCKET, AVAILABLE, BUCKETS, BUILD, Entry, INSTALLED, INSTALLED_MARK, REBUILD, UPDATE, UPDATE_BUCKETS, bucket, config, installed};

    /// `\Available\x.wfx` → ["Available", "x.wfx"].
    pub fn parts(path: &str) -> Vec<String> {
        path.split(['\\', '/']).filter(|p| !p.is_empty()).map(str::to_string).collect()
    }

    pub fn available(progress: crate::run::Progress) -> Vec<(Entry, Option<bucket::Plugin>)> {
        let have = installed::list().unwrap_or_default();
        let mut out = Vec::new();
        for url in config::buckets() {
            if let Err(e) = bucket::sync(&url, false, &mut *progress) {
                out.push((Entry::message(&format!("{}: {e}", bucket::name(&url))), None));
            }
            for p in bucket::plugins(&url, &bucket::dir(&url)) {
                let mut e = Entry::folder(&format!("{}.{}", p.name, p.kind));
                e.description = p.description.clone();
                e.version = p.version.clone();
                e.installed = have.iter().find(|i| i.name.eq_ignore_ascii_case(&p.name))
                    .map(|i| installed_column(&p.version, &installed::version(i))).unwrap_or_default();
                e.mtime_ns = std::fs::metadata(&p.script).and_then(|m| m.modified()).ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
                out.push((e, Some(p)));
            }
        }
        out
    }

    pub fn installed_entries() -> Vec<Entry> {
        match installed::list() {
            Ok(list) => list
                .iter()
                .map(|p| {
                    let mut e = Entry::file(&format!("{}.{}", p.name, p.kind), &p.path);
                    e.installed = installed::version(p);
                    e
                })
                .collect(),
            Err(e) => vec![Entry::message(&e)],
        }
    }

    pub fn bucket_entries() -> Vec<Entry> {
        let mut out: Vec<Entry> = config::buckets().iter().map(|u| Entry::file(&bucket::name(u), u)).collect();
        out.push(Entry::file(ADD_BUCKET, "Enter: add a git repo of plugins (one <name>/<name>.rs per plugin)"));
        out.push(Entry::file(UPDATE_BUCKETS, "Enter: git pull every bucket now (otherwise at most once an hour)"));
        out
    }

    pub fn root() -> Vec<Entry> {
        let mut a = Entry::folder(AVAILABLE);
        a.description = "plugins in the buckets: each a folder with its source, readme and a build-and-install entry".into();
        let mut i = Entry::folder(INSTALLED);
        i.description = "plugins Total Commander has".into();
        let mut b = Entry::folder(BUCKETS);
        b.description = "git repos of plugins".into();
        vec![a, i, b]
    }

    /// A bucket plugin by its entry name (`x.wfx`), from the clones (no fetching).
    pub fn plugin(entry: &str) -> Option<bucket::Plugin> {
        config::buckets().iter().flat_map(|u| bucket::plugins(u, &bucket::dir(u))).find(|p| format!("{}.{}", p.name, p.kind).eq_ignore_ascii_case(entry))
    }

    /// The readme next to a plugin's script, when its bucket has one.
    fn readme(pl: &bucket::Plugin) -> Option<std::path::PathBuf> {
        ["readme.md", "README.md"].iter().map(|n| pl.script.with_file_name(n)).find(|p| p.is_file())
    }

    /// Screenshots and recordings a bucket keeps for a plugin: images next to its script or in `screenshots/`.
    pub const MEDIA: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

    fn media(pl: &bucket::Plugin) -> Vec<std::path::PathBuf> {
        let Some(dir) = pl.script.parent() else { return Vec::new() };
        let mut out: Vec<std::path::PathBuf> = [dir.to_path_buf(), dir.join("screenshots")]
            .iter()
            .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()))
            .filter(|p| p.is_file() && p.extension().is_some_and(|x| MEDIA.iter().any(|m| x.eq_ignore_ascii_case(m))))
            .collect();
        out.sort();
        out
    }

    /// The real files shown inside `Available\<plugin>`: the script, its readme, its screenshots and recordings.
    fn shown_files(pl: &bucket::Plugin) -> Vec<std::path::PathBuf> {
        std::iter::once(pl.script.clone()).chain(readme(pl)).chain(media(pl)).collect()
    }

    /// The version Total Commander has of a plugin ("" when its folder has no pluginst.inf), None when not installed.
    pub fn installed_version(name: &str) -> Option<String> {
        let have = installed::list().ok()?;
        have.iter().find(|i| i.name.eq_ignore_ascii_case(name)).map(installed::version)
    }

    /// `[x] Installed - Enter to uninstall` (the version is in the Installed column: no dots in the name).
    pub fn uninstall_name() -> String {
        format!("{INSTALLED_MARK}Installed - Enter to uninstall")
    }

    /// The action entries of a plugin folder: `[ ]` build and install when Total Commander does not have it;
    /// `[x]` uninstall and a rebuild-and-update when it does.
    pub fn actions(name: &str, version: &str, installed: Option<&str>) -> Vec<Entry> {
        let Some(have) = installed else {
            let mut build = Entry::file(BUILD, &format!("Enter: builds {name}.rs on this PC with rbang (Rust), then Total Commander asks to install it. F3: details"));
            build.version = version.into();
            return vec![build];
        };
        let mut x = Entry::file(&uninstall_name(), "Enter: opens Total Commander's Plugins settings: Configure, choose the plugin, Remove. F3: details");
        x.version = version.into();
        x.installed = if have.is_empty() { "yes".into() } else { have.into() };
        let mut re = if newer(version, have) {
            Entry::file(UPDATE, &format!("Enter: builds {name}.rs {version} with rbang, then Total Commander asks to update {have} to it"))
        } else {
            Entry::file(REBUILD, &format!("Enter: builds {name}.rs again with rbang (the bucket has the same version), then Total Commander asks to update it"))
        };
        re.version = version.into();
        vec![x, re]
    }

    /// True when the bucket's `version` is above the installed `have` (numeric parts: 0.10.0 > 0.9.1).
    pub fn newer(version: &str, have: &str) -> bool {
        let nums = |v: &str| v.split(['.', '-', '+']).map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
        !have.is_empty() && nums(version) > nums(have)
    }

    /// The Installed column of `Available`: the version, with the update when the bucket has a newer one.
    pub fn installed_column(version: &str, have: &str) -> String {
        match (have.is_empty(), newer(version, have)) {
            (true, _) => "yes".into(),
            (false, true) => format!("{have}, update: {version}"),
            (false, false) => have.into(),
        }
    }

    /// `Available\x.wfx`: what Enter will do (build and install, or uninstall), the source and the readme.
    pub fn plugin_entries(name: &str) -> Vec<Entry> {
        let Some(pl) = plugin(name) else { return vec![Entry::message(&format!("{name} is not in the buckets any more"))] };
        let mut out = actions(&pl.name, &pl.version, installed_version(&pl.name).as_deref());
        for f in shown_files(&pl) {
            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let what = if f == pl.script {
                "the source: the plugin is built from this script alone (Enter or F3 to read)"
            } else if f.extension().is_some_and(|x| MEDIA.iter().any(|m| x.eq_ignore_ascii_case(m))) {
                "screenshot or recording (Enter or F3 to see)"
            } else {
                "how to use it (Enter or F3 to read)"
            };
            let mut e = Entry::file(&name, what);
            if let Ok(m) = std::fs::metadata(&f) {
                e.size = m.len();
                e.mtime_ns = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
            }
            out.push(e);
        }
        out
    }

    /// `\Available\x.wfx\x.rs` → the real file in the bucket clone.
    pub fn local_file(path: &str) -> Option<std::path::PathBuf> {
        let p = parts(path);
        let [folder, name, file] = p.as_slice() else { return None };
        if folder != AVAILABLE {
            return None;
        }
        shown_files(&plugin(name)?).into_iter().find(|f| f.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(file)))
    }

    /// F3 / F5 on an entry: what Build does (Available), what it is (Installed, Buckets).
    pub fn text_of(path: &str) -> Option<String> {
        let p = parts(path);
        match p.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            [AVAILABLE, name, x] if x.starts_with(INSTALLED_MARK) => {
                let pl = plugin(name)?;
                Some(format!(
                    "{} is installed in Total Commander.\r\n\r\nEnter on \"{x}\" opens Total Commander's Plugins settings \
                     (cm_PluginsConfig). There: Configure next to the plugin type ({}), choose {}, Remove.\r\n\
                     Total Commander removes it from its list; the plugin's folder stays on disk.\r\n\r\n\
                     ownplugins does not edit wincmd.ini itself: Total Commander keeps its plugin list in memory while it runs.\r\n",
                    pl.name, pl.kind, pl.name
                ))
            }
            [AVAILABLE, name, b] if *b == BUILD || *b == REBUILD || *b == UPDATE => {
                let pl = plugin(name)?;
                Some(format!(
                    "{} {} ({}) from bucket {}\r\n{}\r\n\r\nEnter on \"{b}\":\r\n\
                     1. rbang build {}\r\n   compiles the script on this PC (needs Rust and rbang; the first build of a plugin takes minutes, later ones seconds)\r\n\
                     2. Total Commander opens the built {}.zip and asks whether to install (or update) it, as when you press Enter on a plugin zip\r\n\r\n\
                     Nothing is installed without that question. The source and the readme are next to this entry.\r\n\r\n\
                     ---- {} ----\r\n\r\n{}",
                    pl.name, pl.version, pl.kind, pl.bucket, pl.description, pl.script.display(), pl.name,
                    readme(&pl).and_then(|f| f.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "no readme".into()),
                    readme(&pl).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default()
                ))
            }
            [INSTALLED, name] => {
                let list = installed::list().ok()?;
                let i = list.iter().find(|i| format!("{}.{}", i.name, i.kind).eq_ignore_ascii_case(name))?;
                Some(format!("{} ({})\r\npath: {}\r\nversion: {}\r\n", i.name, i.kind, i.path, installed::version(i)))
            }
            [BUCKETS, name] => {
                let url = config::buckets().into_iter().find(|u| bucket::name(u).eq_ignore_ascii_case(name))?;
                let n = bucket::plugins(&url, &bucket::dir(&url)).len();
                Some(format!("{url}\r\nclone: {}\r\nplugins: {n}\r\n", bucket::dir(&url).display()))
            }
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_plugin_folder_offers_install_or_uninstall_and_update() {
            let names = |v: Vec<Entry>| v.into_iter().map(|e| e.name).collect::<Vec<_>>();
            assert_eq!(names(actions("x", "0.2.0", None)), ["[ ] Build with rbang and install"]);
            assert_eq!(names(actions("x", "0.2.0", Some("0.1.0"))), ["[x] Installed - Enter to uninstall", UPDATE]);
            assert_eq!(names(actions("x", "0.2.0", Some("0.2.0"))), ["[x] Installed - Enter to uninstall", REBUILD]);
            assert!(newer("0.10.0", "0.9.1") && !newer("0.2.0", "0.2.0") && !newer("0.1.0", "0.2.0") && !newer("1.0.0", ""));
            assert_eq!(installed_column("0.2.0", "0.1.0"), "0.1.0, update: 0.2.0");
            assert_eq!(names(actions("x", "0.2.0", Some(""))), ["[x] Installed - Enter to uninstall", REBUILD]);
            assert_eq!(actions("x", "0.2.0", Some(""))[0].installed, "yes");
            assert!(matches!(crate::wfx::execute("\\Available\\x.wfx\\[x] Installed - Enter to uninstall", "open"), crate::wfx::Exec::TcCommand(484)));
            for e in [actions("x", "0.2.0", None), actions("x", "0.2.0", Some("0.1.0")), actions("x", "0.2.0", Some("0.2.0"))].concat() {
                assert!(!e.name.contains('.'), "{}: Total Commander would split it at the dot", e.name);
            }
            assert!(!ADD_BUCKET.contains('.') && !UPDATE_BUCKETS.contains('.'));
        }

        #[test]
        fn paths_split_into_folder_and_name() {
            assert_eq!(parts("\\Available\\x.wfx"), ["Available", "x.wfx"]);
            assert!(parts("\\").is_empty());
            assert_eq!(root().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), [AVAILABLE, INSTALLED, BUCKETS]);
        }
    }
}

mod wfx {
    use crate::{ADD_BUCKET, AVAILABLE, BUCKETS, BUILD, CM_PLUGINS_CONFIG, Entry, INSTALLED, INSTALLED_MARK, REBUILD, UPDATE, UPDATE_BUCKETS, bucket, config, view};
    use std::collections::HashMap;
    use std::ffi::{CStr, c_char, c_int, c_void};
    use std::panic::catch_unwind;
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::{ERROR_NO_MORE_FILES, ERROR_PATH_NOT_FOUND, FILETIME, SetLastError};
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, WIN32_FIND_DATAA, WIN32_FIND_DATAW};

    type ProgressProcW = extern "system" fn(c_int, *const u16, *const u16, c_int) -> c_int;
    type RequestProcW = extern "system" fn(c_int, c_int, *const u16, *const u16, *mut u16, c_int) -> c_int;
    type FindDataW = WIN32_FIND_DATAW;
    type FindDataA = WIN32_FIND_DATAA;

    static PLUGIN: Mutex<(c_int, Option<ProgressProcW>, Option<RequestProcW>)> = Mutex::new((0, None, None));
    /// The entries of the folders listed last: the columns read from them.
    static LISTED: Mutex<Option<HashMap<String, Entry>>> = Mutex::new(None);

    const INVALID_HANDLE_VALUE: isize = -1;
    const FS_FILE_OK: c_int = 0;
    const FS_FILE_NOTFOUND: c_int = 2;
    const FS_FILE_WRITEERROR: c_int = 4;
    const FS_EXEC_OK: c_int = 0;
    const FS_EXEC_ERROR: c_int = 1;
    const FS_EXEC_YOURSELF: c_int = -1;
    const FS_EXEC_SYMLINK: c_int = -2;
    // fsplugin.h RequestProc types: RT_URL 7, RT_MsgOK 8, RT_MsgYesNo 9
    const RT_URL: c_int = 7;
    const RT_MSGOK: c_int = 8;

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

    fn filetime(ns: u64) -> FILETIME {
        if ns == 0 {
            return FILETIME { dwLowDateTime: 0xFFFF_FFFE, dwHighDateTime: 0xFFFF_FFFF };
        }
        let t = ns / 100 + 116_444_736_000_000_000;
        FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 }
    }

    fn fill(data: &mut FindDataW, e: &Entry) {
        data.dwFileAttributes = if e.dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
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

    /// Total Commander's progress dialog: (what, seconds) → false when the user pressed Cancel.
    fn progress() -> impl FnMut(&str, u64) -> bool {
        let (nr, p, _) = *PLUGIN.lock().unwrap();
        move |what: &str, secs: u64| {
            let Some(p) = p else { return true };
            if secs < 1 {
                return true;
            }
            let from = wide_z(what);
            let to = wide_z(&format!("{secs} s (the first build of a plugin takes a few minutes)"));
            // creeps towards 99 %: a build has no known length
            let percent = (100 - 100 * 60 / (60 + secs)).min(99) as c_int;
            p(nr, from.as_ptr(), to.as_ptr(), percent) == 0
        }
    }

    fn show_message(text: &str) {
        let (nr, _, request) = *PLUGIN.lock().unwrap();
        if let Some(request) = request {
            let title = wide_z("ownplugins");
            let text = wide_z(text);
            // Total Commander reads (and may write) ReturnedText: a null pointer crashes it
            let mut returned = [0u16; 1024];
            request(nr, RT_MSGOK, title.as_ptr(), text.as_ptr(), returned.as_mut_ptr(), returned.len() as c_int);
        }
    }

    fn ask_url() -> Option<String> {
        let (nr, _, request) = *PLUGIN.lock().unwrap();
        let request = request?;
        let title = wide_z("Add bucket");
        let text = wide_z("Git URL of a repo with one <name>/<name>.rs per plugin:");
        let mut returned = [0u16; 1024];
        let ok = request(nr, RT_URL, title.as_ptr(), text.as_ptr(), returned.as_mut_ptr(), returned.len() as c_int) != 0;
        let url = wide_str(returned.as_ptr()).trim().to_string();
        (ok && !url.is_empty()).then_some(url)
    }

    fn remember(folder: &str, list: &[Entry]) {
        let mut l = LISTED.lock().unwrap();
        let map = l.get_or_insert_with(HashMap::new);
        map.retain(|k, _| !k.starts_with(&format!("{folder}\\")));
        for e in list {
            map.insert(format!("{folder}\\{}", e.name).to_lowercase(), e.clone());
        }
    }

    pub fn entries(path: &str) -> Vec<Entry> {
        let p = view::parts(path);
        let list = match p.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            [] => view::root(),
            [AVAILABLE] => view::available(&mut progress()).into_iter().map(|(e, _)| e).collect(),
            [AVAILABLE, name] => view::plugin_entries(name),
            [INSTALLED] => view::installed_entries(),
            [BUCKETS] => view::bucket_entries(),
            _ => Vec::new(),
        };
        remember(&p.join("\\"), &list);
        list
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
    pub extern "system" fn FsInitW(plugin_nr: c_int, progress: Option<ProgressProcW>, _log: *const c_void, request: Option<RequestProcW>) -> c_int {
        *PLUGIN.lock().unwrap() = (plugin_nr, progress, request);
        let _ = catch_unwind(|| own_dir().map(|d| clean_old(&d)));
        0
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
                *config::INI.lock().unwrap() = Some(std::path::PathBuf::from(ini));
            }
        });
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsFindFirstW(path: *const u16, data: *mut FindDataW) -> isize {
        catch_unwind(|| if data.is_null() { INVALID_HANDLE_VALUE } else { find_first(&wide_str(path), unsafe { &mut *data }) }).unwrap_or_else(|_| {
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

    #[unsafe(no_mangle)]
    pub extern "system" fn FsFindFirst(path: *const c_char, data: *mut FindDataA) -> isize {
        catch_unwind(|| {
            if path.is_null() || data.is_null() {
                return INVALID_HANDLE_VALUE;
            }
            // SAFETY: plain C struct; all-zero is valid.
            let mut w: FindDataW = unsafe { std::mem::zeroed() };
            let h = find_first(&ansi_str(path), &mut w);
            to_ansi(&w, unsafe { &mut *data });
            h
        })
        .unwrap_or(INVALID_HANDLE_VALUE)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsFindNext(handle: isize, data: *mut FindDataA) -> c_int {
        catch_unwind(|| {
            let mut w: FindDataW = unsafe { std::mem::zeroed() };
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

    pub enum Exec {
        Nothing,
        /// Total Commander goes to a folder of this plugin.
        Go(String),
        /// Total Commander opens a local folder or zip (a plugin zip: its install question), as its `cd` does.
        Open(String),
        /// Total Commander fetches the file (FsGetFileW) and opens it.
        Yourself,
        /// One of Total Commander's internal commands (cm_..., TOTALCMD.INC).
        TcCommand(usize),
        Error(String),
    }

    /// Builds a bucket plugin with rbang; the zip to open.
    pub fn build(p: &bucket::Plugin, progress: crate::run::Progress) -> Result<std::path::PathBuf, String> {
        let rbang = crate::run::find("rbang", "OWNPLUGINS_RBANG")
            .ok_or("rbang is not on PATH: plugins are built on this PC from their script. Install Rust (rustup.rs) and rbang, or set OWNPLUGINS_RBANG to rbang.exe.")?;
        let zip = bucket::package(&p.script).ok_or(format!("{} has no //PACKAGE line: nothing for Total Commander to install", p.script.display()))?;
        let script = p.script.display().to_string();
        let ran = crate::run::run(&rbang, &["build", &script], p.script.parent(), &format!("Building {} with rbang", p.name), progress)?;
        if !ran.ok {
            return Err(format!("rbang build {} failed:\n\n{}", p.name, crate::run::tail(&ran.output, 12)));
        }
        if !zip.is_file() {
            return Err(format!("rbang built {}, but {} is missing", p.name, zip.display()));
        }
        Ok(zip)
    }

    /// The folder this DLL was loaded from (Total Commander's plugins\ownplugins).
    pub fn own_dir() -> Option<std::path::PathBuf> {
        use windows_sys::Win32::System::LibraryLoader::{
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW,
        };
        let mut module = std::ptr::null_mut();
        let mut buf = [0u16; 1024];
        // SAFETY: plain Win32 calls with a local buffer; the refcount is not changed.
        let n = unsafe {
            if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, own_dir as *const u16, &mut module) == 0 {
                return None;
            }
            GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32)
        };
        std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])).parent().map(|d| d.to_path_buf())
    }

    /// Lets Total Commander's install write over a plugin it has loaded: Windows refuses to overwrite a loaded
    /// DLL but allows renaming it. So `x.wfx64` is renamed to `x.wfx64.old-<time>` (the loaded copy) and copied
    /// back to `x.wfx64`, a plain file the update can replace. If the update is cancelled, the copy is the same
    /// plugin. Old copies no longer loaded are deleted here and at start (clean_old).
    pub fn unlock(dll: &std::path::Path) {
        let Some(dir) = dll.parent() else { return };
        clean_old(dir);
        let stamp = crate::now_unix();
        for f in [dll.to_path_buf(), std::path::PathBuf::from(format!("{}64", dll.display()))] {
            if !f.is_file() {
                continue;
            }
            let old = std::path::PathBuf::from(format!("{}.old-{stamp}", f.display()));
            match std::fs::rename(&f, &old).and_then(|()| std::fs::copy(&old, &f)) {
                Ok(_) => crate::log::line("info>", &format!("unlocked {} for the update (loaded copy: {})", f.display(), old.display())),
                Err(e) => {
                    crate::log::line("warn>", &format!("cannot unlock {}: {e}", f.display()));
                    if !f.exists() {
                        let _ = std::fs::rename(&old, &f);
                    }
                }
            }
        }
    }

    /// Deletes `*.old-<time>` copies left by unlock (those still loaded refuse and stay).
    pub fn clean_old(dir: &std::path::Path) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().contains(".old-") && std::fs::remove_file(e.path()).is_ok() {
                crate::log::line("info>", &format!("deleted {}", e.path().display()));
            }
        }
    }

    pub fn execute(path: &str, verb: &str) -> Exec {
        let p = view::parts(path);
        if p.last().is_some_and(|n| n.starts_with("! ")) || !verb.eq_ignore_ascii_case("open") {
            return Exec::Nothing;
        }
        match p.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            [AVAILABLE, name, b] if *b == BUILD || *b == REBUILD || *b == UPDATE => {
                let Some(pl) = view::plugin(name) else { return Exec::Error(format!("{name} is not in the buckets any more")) };
                match build(&pl, &mut progress()) {
                    Ok(zip) => {
                        // an update replaces files Total Commander may have loaded (ownplugins itself, for one)
                        if let Some(i) = crate::installed::list().unwrap_or_default().iter().find(|i| i.name.eq_ignore_ascii_case(&pl.name)) {
                            unlock(&crate::installed::expand(&i.path));
                        }
                        Exec::Open(format!("{}\\", zip.display()))
                    }
                    Err(e) if e == "cancelled" => Exec::Nothing,
                    Err(e) => Exec::Error(e),
                }
            }
            [AVAILABLE, _, x] if x.starts_with(INSTALLED_MARK) => Exec::TcCommand(CM_PLUGINS_CONFIG),
            [AVAILABLE, _, _] => if view::local_file(path).is_some() { Exec::Yourself } else { Exec::Nothing },
            [INSTALLED, name] => {
                let list = crate::installed::list().unwrap_or_default();
                match list.iter().find(|i| format!("{}.{}", i.name, i.kind).eq_ignore_ascii_case(name)) {
                    Some(i) => match crate::installed::expand(&i.path).parent() {
                        Some(d) => Exec::Open(format!("{}\\", d.display())),
                        None => Exec::Nothing,
                    },
                    None => Exec::Nothing,
                }
            }
            [BUCKETS, ADD_BUCKET] => {
                let Some(url) = ask_url() else { return Exec::Nothing };
                let mut all = config::buckets();
                if !all.iter().any(|u| bucket::name(u).eq_ignore_ascii_case(&bucket::name(&url))) {
                    all.push(url.clone());
                }
                if let Err(e) = config::save_buckets(&all) {
                    return Exec::Error(e);
                }
                match bucket::sync(&url, true, &mut progress()) {
                    Ok(()) => Exec::Go(format!("\\{BUCKETS}")),
                    Err(e) => Exec::Error(format!("Added {url}, but fetching it failed:\n\n{e}")),
                }
            }
            [BUCKETS, UPDATE_BUCKETS] => {
                let mut errors = Vec::new();
                for url in config::buckets() {
                    if let Err(e) = bucket::sync(&url, true, &mut progress()) {
                        errors.push(format!("{}: {e}", bucket::name(&url)));
                    }
                }
                if errors.is_empty() { Exec::Go(format!("\\{AVAILABLE}")) } else { Exec::Error(errors.join("\n")) }
            }
            _ => Exec::Nothing,
        }
    }

    /// Tells Total Commander to open `path` in the active panel, as its own `cd` does: WM_COPYDATA "CD" with the
    /// "S" (source panel) option. A plugin zip opened this way gets Total Commander's install question. It is
    /// sent from a short thread: Total Commander handles it after FsExecuteFileW returned, not inside the call.
    /// (Returning the zip path with FS_EXEC_SYMLINK did nothing.)
    fn open_in_tc(main_win: isize, path: &str) {
        use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
        use windows_sys::Win32::System::LibraryLoader::{
            FreeLibraryAndExitThread, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GetModuleHandleExW,
        };
        use windows_sys::Win32::System::Threading::CreateThread;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor};

        struct Job {
            tc: isize,
            data: Vec<u8>,
            module: HMODULE,
        }
        #[repr(C)]
        struct CopyData {
            dw_data: usize,
            cb_data: u32,
            lp_data: *const u8,
        }
        unsafe extern "system" fn send(param: *mut c_void) -> u32 {
            use windows_sys::Win32::UI::WindowsAndMessaging::{SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COPYDATA};
            // SAFETY: `param` is the Box<Job> leaked by open_in_tc, owned by this thread now.
            let job = unsafe { Box::from_raw(param.cast::<Job>()) };
            let cds = CopyData { dw_data: b'C' as usize + 256 * b'D' as usize, cb_data: job.data.len() as u32, lp_data: job.data.as_ptr() };
            let mut result = 0usize;
            // SAFETY: plain window message; cds and its data live until the call returns.
            unsafe { SendMessageTimeoutW(job.tc as _, WM_COPYDATA, 0, &cds as *const CopyData as isize, SMTO_ABORTIFHUNG, 30_000, &mut result) };
            let module = job.module;
            drop(job);
            // SAFETY: drops the reference open_in_tc took, so the DLL outlives this thread's last instruction.
            unsafe { FreeLibraryAndExitThread(module, 0) }
        }

        // SAFETY: plain Win32 calls; the Job box goes to the thread, or is freed here when it does not start.
        unsafe {
            let tc = GetAncestor(main_win as _, GA_ROOT) as isize;
            let tc = if tc == 0 { main_win } else { tc };
            // "left\rright\0options\0": an ASCII path as is, others as UTF-8 with a BOM
            let mut data: Vec<u8> = if path.is_ascii() { Vec::new() } else { vec![0xEF, 0xBB, 0xBF] };
            data.extend_from_slice(path.as_bytes());
            data.extend_from_slice(b"\r\0S\0");
            let mut module: HMODULE = std::ptr::null_mut();
            if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, open_in_tc as *const u16, &mut module) == 0 {
                return;
            }
            let job = Box::into_raw(Box::new(Job { tc, data, module }));
            let h = CreateThread(std::ptr::null(), 0, Some(send), job.cast(), 0, std::ptr::null_mut());
            if h.is_null() {
                drop(Box::from_raw(job));
                FreeLibrary(module);
            } else {
                windows_sys::Win32::Foundation::CloseHandle(h);
            }
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsExecuteFileW(main_win: isize, remote: *mut u16, verb: *const u16) -> c_int {
        catch_unwind(|| match execute(&wide_str(remote), &wide_str(verb)) {
            Exec::Nothing => FS_EXEC_OK,
            Exec::Yourself => FS_EXEC_YOURSELF,
            Exec::TcCommand(cm) => {
                use windows_sys::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, PostMessageW, WM_USER};
                crate::log::line("info>", &format!("asking Total Commander to run its command {cm}"));
                // SAFETY: plain window messages; posted, so Total Commander runs it after this call returns.
                unsafe {
                    let tc = GetAncestor(main_win as _, GA_ROOT);
                    PostMessageW(if tc.is_null() { main_win as _ } else { tc }, WM_USER + 51, cm, 0);
                }
                FS_EXEC_OK
            }
            Exec::Open(path) => {
                crate::log::line("info>", &format!("asking Total Commander to open {path}"));
                open_in_tc(main_win, &path);
                FS_EXEC_OK
            }
            Exec::Go(target) => {
                let w = wide_z(&target);
                // SAFETY: TC's RemoteName buffer holds MAX_PATH characters.
                unsafe { std::ptr::copy_nonoverlapping(w.as_ptr(), remote, w.len().min(260)) };
                FS_EXEC_SYMLINK
            }
            Exec::Error(e) => {
                crate::log::line("fail>", &e);
                show_message(&e);
                FS_EXEC_ERROR
            }
        })
        .unwrap_or(FS_EXEC_ERROR)
    }

    /// F3 / F5 / Enter: a plugin's source or readme (the real file), or what an entry is.
    pub fn get_file(remote: &str, local: &str) -> c_int {
        let bytes = match view::local_file(remote) {
            Some(f) => match std::fs::read(f) {
                Ok(b) => b,
                Err(_) => return FS_FILE_NOTFOUND,
            },
            None => match view::text_of(remote) {
                Some(t) => t.into_bytes(),
                None => return FS_FILE_NOTFOUND,
            },
        };
        match std::fs::write(local, bytes) {
            Ok(()) => FS_FILE_OK,
            Err(_) => FS_FILE_WRITEERROR,
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsGetFileW(remote: *const u16, local: *const u16, _flags: c_int, _info: *const c_void) -> c_int {
        catch_unwind(|| get_file(&wide_str(remote), &wide_str(local))).unwrap_or(FS_FILE_WRITEERROR)
    }

    /// F8 on a bucket: forget it (its clone too). Nothing else can be deleted.
    pub fn delete(path: &str) -> bool {
        let p = view::parts(path);
        let [folder, name] = p.as_slice() else { return false };
        if folder != BUCKETS || name == ADD_BUCKET || name == UPDATE_BUCKETS {
            return false;
        }
        let all = config::buckets();
        let Some(url) = all.iter().find(|u| bucket::name(u).eq_ignore_ascii_case(name)).cloned() else { return false };
        let rest: Vec<String> = all.into_iter().filter(|u| *u != url).collect();
        if let Err(e) = config::save_buckets(&rest) {
            show_message(&e);
            return false;
        }
        let _ = std::fs::remove_dir_all(bucket::dir(&url));
        crate::log::line("info>", &format!("removed bucket {url}"));
        true
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsDeleteFileW(path: *const u16) -> c_int {
        catch_unwind(|| delete(&wide_str(path))).unwrap_or(false) as c_int
    }

    // ---- columns: Version, Installed, Description ----

    const FT_NOMOREFIELDS: c_int = 0;
    const FT_STRING: c_int = 8;
    const FT_STRINGW: c_int = 11;
    const FT_FIELDEMPTY: c_int = -3;

    pub const FIELDS: [&str; 3] = ["Version", "Installed", "Description"];

    pub fn field_text(path: &str, field: usize) -> Option<String> {
        let key = view::parts(path).join("\\").to_lowercase();
        let l = LISTED.lock().unwrap();
        let e = l.as_ref()?.get(&key)?;
        let t = match field {
            0 => &e.version,
            1 => &e.installed,
            2 => &e.description,
            _ => return None,
        };
        (!t.is_empty()).then(|| t.clone())
    }

    fn put_ansi(dst: *mut c_char, maxlen: c_int, s: &str) {
        if dst.is_null() || maxlen <= 0 {
            return;
        }
        let b: Vec<u8> = s.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect();
        let n = b.len().min(maxlen as usize - 1);
        unsafe {
            std::ptr::copy_nonoverlapping(b.as_ptr(), dst.cast::<u8>(), n);
            *dst.add(n) = 0;
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsContentGetSupportedField(index: c_int, name: *mut c_char, units: *mut c_char, maxlen: c_int) -> c_int {
        catch_unwind(|| {
            let Some(n) = usize::try_from(index).ok().and_then(|i| FIELDS.get(i)) else { return FT_NOMOREFIELDS };
            put_ansi(name, maxlen, n);
            put_ansi(units, maxlen, "");
            FT_STRING
        })
        .unwrap_or(FT_NOMOREFIELDS)
    }

    fn content_value(path: &str, field: c_int, value: *mut c_void, maxlen: c_int, wide: bool) -> c_int {
        if value.is_null() || maxlen <= 2 {
            return FT_FIELDEMPTY;
        }
        let Some(text) = usize::try_from(field).ok().and_then(|f| field_text(path, f)) else { return FT_FIELDEMPTY };
        if wide {
            let w: Vec<u16> = text.encode_utf16().take((maxlen as usize / 2).saturating_sub(1)).chain(Some(0)).collect();
            unsafe { std::ptr::copy_nonoverlapping(w.as_ptr(), value.cast::<u16>(), w.len()) };
            FT_STRINGW
        } else {
            put_ansi(value.cast(), maxlen, &text);
            FT_STRING
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsContentGetValueW(path: *const u16, field: c_int, _unit: c_int, value: *mut c_void, maxlen: c_int, _flags: c_int) -> c_int {
        catch_unwind(|| content_value(&wide_str(path), field, value, maxlen, true)).unwrap_or(FT_FIELDEMPTY)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsContentGetValue(path: *const c_char, field: c_int, _unit: c_int, value: *mut c_void, maxlen: c_int, _flags: c_int) -> c_int {
        catch_unwind(|| content_value(&ansi_str(path), field, value, maxlen, false)).unwrap_or(FT_FIELDEMPTY)
    }

    /// The plugin's own columns as its default view: Version, Installed, Description.
    #[unsafe(no_mangle)]
    pub extern "system" fn FsContentGetDefaultView(contents: *mut c_char, headers: *mut c_char, widths: *mut c_char, options: *mut c_char, maxlen: c_int) -> c_int {
        catch_unwind(|| {
            put_ansi(contents, maxlen, "[=<fs>.Version]\\n[=<fs>.Installed]\\n[=<fs>.Description]");
            put_ansi(headers, maxlen, "Version\\nInstalled\\nDescription");
            put_ansi(widths, maxlen, "160,40,60,70,500");
            put_ansi(options, maxlen, "-1|0");
            1
        })
        .unwrap_or(0)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn columns_come_from_the_last_listing() {
            let mut e = Entry::file("x.wfx", "does x");
            e.version = "0.2.0".into();
            remember("Available", &[e]);
            assert_eq!(field_text("\\Available\\X.wfx", 0).as_deref(), Some("0.2.0"));
            assert_eq!(field_text("\\Available\\x.wfx", 1), None, "not installed: empty");
            assert_eq!(field_text("\\Available\\x.wfx", 2).as_deref(), Some("does x"));
            let w = wide_z("\\Available\\x.wfx");
            let mut buf = [0u16; 64];
            assert_eq!(FsContentGetValueW(w.as_ptr(), 2, 0, buf.as_mut_ptr().cast(), 128, 0), FT_STRINGW);
            assert_eq!(wide_str(buf.as_ptr()), "does x");
        }

        #[test]
        fn a_loaded_plugin_can_be_written_over_after_unlock() {
            use windows_sys::Win32::Foundation::FreeLibrary;
            use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
            let dir = std::env::temp_dir().join(format!("ownplugins-unlock-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            // a real DLL, loaded like Total Commander loads x.wfx64
            let dll = dir.join("x.wfx64");
            std::fs::copy("C:\\Windows\\System32\\version.dll", &dll).unwrap();
            let h = unsafe { LoadLibraryW(wide_z(&dll.display().to_string()).as_ptr()) };
            assert!(!h.is_null());
            assert!(std::fs::write(&dll, b"new").is_err(), "a loaded DLL cannot be overwritten");
            unlock(&dir.join("x.wfx"));
            std::fs::write(&dll, b"new").expect("after unlock the update can write it");
            clean_old(&dir);
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "the loaded old copy stays while loaded");
            unsafe { FreeLibrary(h) };
            clean_old(&dir);
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "then it is deleted");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn only_buckets_can_be_deleted() {
            assert!(!delete("\\Available\\x.wfx"));
            assert!(!delete(&format!("\\Buckets\\{ADD_BUCKET}")));
            assert!(!delete("\\Buckets\\no-such-bucket"));
        }

        #[test]
        fn root_name_is_written_and_terminated() {
            let mut buf = [1 as c_char; 8];
            FsGetDefRootName(buf.as_mut_ptr(), 8);
            assert_eq!(unsafe { CStr::from_ptr(buf.as_ptr()) }.to_str().unwrap(), "ownplug");
        }
    }
}

/// Against the real default bucket on GitHub: clone, list, build one plugin.
#[cfg(test)]
mod live {
    use crate::{bucket, view, wfx};

    #[test]
    #[ignore]
    fn the_default_bucket_lists_and_builds_a_plugin() {
        let url = crate::DEFAULT_BUCKET;
        let mut go = |_: &str, _: u64| true;
        let t = std::time::Instant::now();
        bucket::sync(url, true, &mut go).expect("clone or pull");
        println!("synced {url} in {:.1}s into {}", t.elapsed().as_secs_f64(), bucket::dir(url).display());
        let all = view::available(&mut go);
        for (e, _) in &all {
            println!("{:28} {:8} {}", e.name, e.version, e.description);
        }
        let names: Vec<&str> = all.iter().map(|(e, _)| e.name.as_str()).collect();
        assert!(names.contains(&"linktarget.wdx") && names.contains(&"plistview.wlx"), "{names:?}");
        assert!(!names.iter().any(|n| n.starts_with("! ")), "{names:?}");
        let p = view::plugin("linktarget.wdx").expect("linktarget in the bucket");
        let t = std::time::Instant::now();
        let zip = wfx::build(&p, &mut go).expect("rbang build");
        println!("built {} in {:.1}s", zip.display(), t.elapsed().as_secs_f64());
        assert!(zip.is_file());
        let inside: Vec<String> = view::plugin_entries("linktarget.wdx").into_iter().map(|e| e.name).collect();
        assert_eq!(inside, [crate::BUILD, "linktarget.rs", "readme.md"]);
        assert!(view::text_of(&format!("\\Available\\linktarget.wdx\\{}", crate::BUILD)).unwrap().contains("rbang build"));
        assert!(view::text_of(&format!("\\Available\\linktarget.wdx\\{}", crate::BUILD)).unwrap().contains("---- readme.md ----"));
        assert!(view::local_file("\\Available\\linktarget.wdx\\linktarget.rs").is_some_and(|f| f.is_file()));
    }
}
