//DESCRIPTION browse an iPad or iPhone over USB (media and shared app files); Total Commander file-system plugin
//DEPS libloading:0.8 windows-sys:0.59:Win32_Foundation,Win32_Storage_FileSystem,Win32_System_LibraryLoader,Win32_UI_WindowsAndMessaging
//ICON <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
//ICON <rect x="5" y="1.5" width="22" height="29" rx="3.5" fill="#25313d"/>
//ICON <rect x="7.5" y="4.5" width="17" height="21" rx="1" fill="#8fd0fa"/>
//ICON <path d="M10 11.5h4.6l1.6 1.8H22v8.2H10z" fill="#f5c443"/>
//ICON <path d="M10 14.5h12v7H10z" fill="#e8ad1f"/>
//ICON <circle cx="16" cy="28" r="1.4" fill="#d9e3ec"/></svg>
//OUTPUT ${NAME}.wfx64
//PACKAGE ${NAME}.zip
//FILE pluginst.inf [plugininstall]
//FILE pluginst.inf description=${NAME} - ${DESCRIPTION}
//FILE pluginst.inf type=wfx
//FILE pluginst.inf file=${NAME}.wfx
//FILE pluginst.inf defaultdir=${NAME}
//FILE pluginst.inf version=${VERSION}

//! idevicefs - Total Commander file-system plugin (WFX) to browse an iPad or iPhone over USB, without
//! jailbreak: the media area (AFC: DCIM, Books, Downloads, ...) and the containers of apps that share
//! their files (house_arrest). It talks to the device through libimobiledevice, loaded at run time.
//!
//! An rbang script that builds a DLL (`#![crate_type = "cdylib"]`); pluginst.inf is inline above
//! (`file=idevicefs.wfx`: 64-bit Total Commander appends 64 and loads idevicefs.wfx64):
//!   rbang build idevicefs.rs                         # idevicefs.wfx64 and the install package idevicefs.zip
//!   rbang test idevicefs.rs                          # unit tests
//!   rbang test idevicefs.rs --ignored --nocapture    # live: browses and copies from the connected device
#![crate_type = "cdylib"]

const VERSION: &str = "0.1.0";

/// The full version from the builder (rbang, scoopix); a plain rustc or cargo build shows VERSION alone.
fn full_version() -> &'static str {
    option_env!("SCRIPT_VERSION").unwrap_or(VERSION)
}
const LABEL: &[u8] = b"idevicefs\0";

/// What a Total Commander path inside the plugin points at.
///
/// ```text
/// \                                   devices
/// \iPad (07528eca)                    Media, Apps
/// \iPad (07528eca)\Media\DCIM\...     the media area (AFC)
/// \iPad (07528eca)\Apps               apps
/// \iPad (07528eca)\Apps\VLC (org.videolan.vlc-ios)\Documents\...   one app's container
/// ```
mod location {
    pub const MEDIA: &str = "Media";
    pub const APPS: &str = "Apps";

    #[derive(Debug, PartialEq)]
    pub enum Location {
        Root,
        /// The device folder; `short` is the UDID prefix from its name.
        Device { short: String },
        Media { short: String, path: String },
        Apps { short: String },
        App { short: String, bundle: String, path: String },
    }

    /// The text in the last `( )` of a folder name: the UDID prefix of a device, the bundle id of an app.
    pub fn tag(name: &str) -> Option<&str> {
        let open = name.rfind(" (")?;
        name[open + 2..].strip_suffix(')')
    }

    /// File names can't hold `\ / : * ? " < > |`.
    pub fn clean(name: &str) -> String {
        name.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect::<String>().trim().to_string()
    }

    pub fn device_folder(name: &str, udid: &str) -> String {
        let name = if name.is_empty() { "iOS device".to_string() } else { clean(name) };
        format!("{name} ({})", &udid[..udid.len().min(8)])
    }

    pub fn app_folder(name: &str, bundle: &str) -> String {
        format!("{} ({bundle})", clean(name))
    }

    /// `/a/b` from the parts after the area.
    fn afc_path(rest: &[&str]) -> String {
        format!("/{}", rest.join("/"))
    }

    pub fn parse(path: &str) -> Option<Location> {
        let parts: Vec<&str> = path.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
        let Some((device, rest)) = parts.split_first() else {
            return Some(Location::Root);
        };
        let short = tag(device)?.to_string();
        match rest {
            [] => Some(Location::Device { short }),
            [area, rest @ ..] if *area == MEDIA => Some(Location::Media { short, path: afc_path(rest) }),
            [area] if *area == APPS => Some(Location::Apps { short }),
            [area, app, rest @ ..] if *area == APPS => {
                Some(Location::App { short, bundle: tag(app)?.to_string(), path: afc_path(rest) })
            }
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn paths_map_to_areas() {
            assert_eq!(parse("\\"), Some(Location::Root));
            assert_eq!(parse("\\iPad (07528eca)"), Some(Location::Device { short: "07528eca".into() }));
            assert_eq!(
                parse("\\iPad (07528eca)\\Media\\DCIM\\100APPLE"),
                Some(Location::Media { short: "07528eca".into(), path: "/DCIM/100APPLE".into() })
            );
            assert_eq!(parse("\\iPad (07528eca)\\Media"), Some(Location::Media { short: "07528eca".into(), path: "/".into() }));
            assert_eq!(parse("\\iPad (07528eca)\\Apps"), Some(Location::Apps { short: "07528eca".into() }));
            assert_eq!(
                parse("\\My (old) iPad (07528eca)\\Apps\\VLC (org.videolan.vlc-ios)\\Documents\\a b.mp4"),
                Some(Location::App { short: "07528eca".into(), bundle: "org.videolan.vlc-ios".into(), path: "/Documents/a b.mp4".into() })
            );
            assert_eq!(parse("\\no tag\\Media"), None);
            assert_eq!(parse("\\iPad (07528eca)\\Other"), None);
        }

        #[test]
        fn folder_names_are_valid_and_carry_their_tag() {
            assert_eq!(device_folder("My: iPad/old", "07528eca05a4d8f9fc76caf31dac83e7d13ea323"), "My_ iPad_old (07528eca)");
            assert_eq!(device_folder("", "abc"), "iOS device (abc)");
            assert_eq!(tag(&app_folder("Marvin", "com.appstafarian.Marvin3")), Some("com.appstafarian.Marvin3"));
        }
    }
}

/// libimobiledevice, loaded from the first folder that has imobiledevice.dll and plist.dll: the plugin's own
/// folder, the folder in IDEVICEFS_LIBIMOBILEDEVICE, PATH (also through scoop shims), or scoop's app folder.
mod lib {
    use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
    use std::ffi::{c_char, c_int, c_void};
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW,
    };

    pub type P = *mut c_void;

    macro_rules! api {
        ($($name:ident: fn($($arg:ty),*) -> $ret:ty;)*) => {
            #[allow(non_snake_case)]
            pub struct Api { $(pub $name: unsafe extern "C" fn($($arg),*) -> $ret,)* _libs: Vec<Library> }
            impl Api {
                fn bind(dir: &Path, libs: Vec<Library>) -> Result<Api, String> {
                    Ok(Api { $($name: {
                        let symbol = concat!(stringify!($name), "\0");
                        // SAFETY: the symbol is the libimobiledevice/libplist function with this C signature.
                        libs.iter().find_map(|l| unsafe { l.get::<unsafe extern "C" fn($($arg),*) -> $ret>(symbol.as_bytes()) }.ok().map(|f| *f))
                            .ok_or_else(|| format!("{} has no {}", dir.display(), stringify!($name)))?
                    },)* _libs: libs })
                }
            }
        };
    }

    api! {
        idevice_get_device_list: fn(*mut *mut *mut c_char, *mut c_int) -> c_int;
        idevice_device_list_free: fn(*mut *mut c_char) -> c_int;
        idevice_new: fn(*mut P, *const c_char) -> c_int;
        lockdownd_client_new_with_handshake: fn(P, *mut P, *const c_char) -> c_int;
        lockdownd_get_value: fn(P, *const c_char, *const c_char, *mut P) -> c_int;
        lockdownd_client_free: fn(P) -> c_int;
        lockdownd_start_service: fn(P, *const c_char, *mut P) -> c_int;
        lockdownd_service_descriptor_free: fn(P) -> c_int;
        afc_client_new: fn(P, P, *mut P) -> c_int;
        house_arrest_client_new: fn(P, P, *mut P) -> c_int;
        instproxy_client_new: fn(P, P, *mut P) -> c_int;
        afc_client_free: fn(P) -> c_int;
        afc_read_directory: fn(P, *const c_char, *mut *mut *mut c_char) -> c_int;
        afc_get_file_info: fn(P, *const c_char, *mut *mut *mut c_char) -> c_int;
        afc_dictionary_free: fn(*mut *mut c_char) -> c_int;
        afc_file_open: fn(P, *const c_char, c_int, *mut u64) -> c_int;
        afc_file_read: fn(P, u64, *mut c_char, u32, *mut u32) -> c_int;
        afc_file_close: fn(P, u64) -> c_int;
        afc_file_write: fn(P, u64, *const c_char, u32, *mut u32) -> c_int;
        afc_make_directory: fn(P, *const c_char) -> c_int;
        afc_remove_path: fn(P, *const c_char) -> c_int;
        house_arrest_send_command: fn(P, *const c_char, *const c_char) -> c_int;
        house_arrest_get_result: fn(P, *mut P) -> c_int;
        house_arrest_client_free: fn(P) -> c_int;
        afc_client_new_from_house_arrest_client: fn(P, *mut P) -> c_int;
        instproxy_browse: fn(P, P, *mut P) -> c_int;
        instproxy_client_free: fn(P) -> c_int;
        plist_new_dict: fn() -> P;
        plist_new_array: fn() -> P;
        plist_new_string: fn(*const c_char) -> P;
        plist_array_append_item: fn(P, P) -> ();
        plist_dict_set_item: fn(P, *const c_char, P) -> ();
        plist_dict_get_item: fn(P, *const c_char) -> P;
        plist_array_get_size: fn(P) -> u32;
        plist_array_get_item: fn(P, u32) -> P;
        plist_get_node_type: fn(P) -> c_int;
        plist_get_string_ptr: fn(P, *mut u64) -> *const c_char;
        plist_get_bool_val: fn(P, *mut u8) -> ();
        plist_free: fn(P) -> ();
    }

    /// The plugin DLL's own module handle (for its resources: icon, dialogs).
    pub fn plugin_module() -> Option<P> {
        let mut module = std::ptr::null_mut();
        let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        // SAFETY: asks for the module that contains this function; the handle is not kept.
        if unsafe { GetModuleHandleExW(flags, plugin_module as *const u16, &mut module) } == 0 {
            return None;
        }
        Some(module)
    }

    fn plugin_dir() -> Option<PathBuf> {
        let module = plugin_module()?;
        let mut buf = [0u16; 1024];
        let n = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        PathBuf::from(String::from_utf16_lossy(&buf[..n])).parent().map(Path::to_path_buf)
    }

    /// `path = "D:\...\idevice_id.exe"` in a scoop shim.
    pub fn shim_target(shim: &str) -> Option<PathBuf> {
        let line = shim.lines().find(|l| l.trim_start().starts_with("path"))?;
        let value = line.split_once('=')?.1.trim().trim_matches('"');
        Some(PathBuf::from(value).parent()?.to_path_buf())
    }

    /// Folders to look in, in order.
    pub fn candidates() -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(d) = std::env::var_os("IDEVICEFS_LIBIMOBILEDEVICE") {
            dirs.push(PathBuf::from(d));
        }
        dirs.extend(plugin_dir());
        for d in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
            if let Some(t) = std::fs::read_to_string(d.join("idevice_id.shim")).ok().and_then(|s| shim_target(&s)) {
                dirs.push(t);
            }
            dirs.push(d);
        }
        for root in [std::env::var_os("SCOOP").map(PathBuf::from), std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("scoop"))]
            .into_iter()
            .flatten()
        {
            dirs.push(root.join("apps").join("libimobiledevice").join("current"));
        }
        dirs
    }

    fn load() -> Result<Api, String> {
        let dir = candidates()
            .into_iter()
            .find(|d| d.join("imobiledevice.dll").exists() && d.join("plist.dll").exists())
            .ok_or("libimobiledevice not found: scoop install retools/libimobiledevice, or copy its DLLs next to the plugin")?;
        let mut libs = Vec::new();
        for name in ["imobiledevice.dll", "plist.dll"] {
            // Their own dependencies (libssl, usbmuxd, ...) load from the same folder.
            // SAFETY: loading libimobiledevice runs only its DLL initialisers.
            let lib = unsafe { Library::load_with_flags(dir.join(name), LOAD_WITH_ALTERED_SEARCH_PATH) }
                .map_err(|e| format!("cannot load {}: {e}", dir.join(name).display()))?;
            libs.push(lib);
        }
        Api::bind(&dir, libs)
    }

    pub fn api() -> Result<&'static Api, String> {
        static API: OnceLock<Result<Api, String>> = OnceLock::new();
        API.get_or_init(load).as_ref().map_err(Clone::clone)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn scoop_shims_point_to_the_app_folder() {
            let shim = "path = \"D:\\home\\apps\\libimobiledevice\\current\\idevice_id.exe\"\n";
            assert_eq!(super::shim_target(shim), Some("D:\\home\\apps\\libimobiledevice\\current".into()));
        }
    }
}

/// Devices, their areas and files, with connections kept open and reopened after an error.
mod device {
    use crate::lib::{Api, P, api};
    use crate::location::{self, Location};
    use std::collections::HashMap;
    use std::ffi::{CStr, CString, c_char};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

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
    }

    pub struct App {
        pub bundle: String,
        pub name: String,
        pub sharing: bool,
    }

    struct Handle(P);
    // SAFETY: libimobiledevice handles are used behind a Mutex, one thread at a time.
    unsafe impl Send for Handle {}

    /// An AFC connection: the media area, or one app's container (with the house_arrest client it rides on).
    pub struct Afc {
        afc: Handle,
        house_arrest: Handle,
        /// VendDocuments: only /Documents is readable, listing / is denied.
        documents_only: bool,
    }

    impl Drop for Afc {
        fn drop(&mut self) {
            if let Ok(api) = api() {
                unsafe {
                    (api.afc_client_free)(self.afc.0);
                    if !self.house_arrest.0.is_null() {
                        (api.house_arrest_client_free)(self.house_arrest.0);
                    }
                }
            }
        }
    }

    struct Device {
        udid: String,
        handle: Handle,
        name: String,
        apps: Option<(Instant, Arc<Vec<App>>)>,
        /// None = the media area, Some(bundle) = an app container.
        afcs: HashMap<Option<String>, Arc<Mutex<Afc>>>,
        /// App containers in use order, oldest first: the device allows only a few open services at once.
        recent_apps: Vec<String>,
    }

    /// App containers kept open at once; opening another closes the least recently used one.
    const MAX_OPEN_APPS: usize = 2;

    impl Device {
        fn touch_app(&mut self, bundle: &str) {
            self.recent_apps.retain(|b| b != bundle);
            self.recent_apps.push(bundle.to_string());
        }

        /// Closes app containers until at most `keep` stay open. A copy still running keeps its own until it ends.
        fn close_apps(&mut self, keep: usize) {
            while self.recent_apps.len() > keep {
                let oldest = self.recent_apps.remove(0);
                self.afcs.remove(&Some(oldest));
            }
        }
    }

    static DEVICES: Mutex<Vec<Device>> = Mutex::new(Vec::new());

    fn cstr(s: &str) -> Result<CString, String> {
        CString::new(s).map_err(|_| format!("invalid name {s:?}"))
    }

    fn check(code: i32, what: &str) -> Result<(), String> {
        if code == 0 { Ok(()) } else { Err(format!("{what} failed ({code})")) }
    }

    /// The UDIDs of the connected devices.
    fn udids(api: &Api) -> Result<Vec<String>, String> {
        let mut list: *mut *mut c_char = std::ptr::null_mut();
        let mut count = 0;
        let code = unsafe { (api.idevice_get_device_list)(&mut list, &mut count) };
        if code != 0 {
            return Err("no Apple Mobile Device Service: install Apple Mobile Device Support (winget install Apple.AppleMobileDeviceSupport)".into());
        }
        let mut out = Vec::new();
        for i in 0..count.max(0) as usize {
            let p = unsafe { *list.add(i) };
            if !p.is_null() {
                out.push(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned());
            }
        }
        unsafe { (api.idevice_device_list_free)(list) };
        out.sort();
        out.dedup(); // a device on USB and Wi-Fi shows twice
        Ok(out)
    }

    /// What a lockdown error means for the user (lockdownd_error_t in libimobiledevice).
    pub fn lockdown_error(code: i32) -> String {
        match code {
            -17 => "the device is locked: unlock it and try again".into(),
            -28 | -12 => "the device has too many open connections: close other programs using it (another Total Commander, iTunes, ...) or replug it".into(),
            -4 | -18 | -19 | -20 | -21 | -29 | -31 => "this PC is not trusted: unlock the device and tap Trust".into(),
            -8 => "the device was disconnected".into(),
            -34 | -26 | -27 => "the device refuses this service".into(),
            other => format!("lockdown error {other}"),
        }
    }

    /// Starts a device service through lockdown (so a refusal says why), then `client` makes its client.
    fn start_service(api: &Api, handle: P, service: &CStr, client: unsafe extern "C" fn(P, P, *mut P) -> i32) -> Result<P, String> {
        let mut lockdown: P = std::ptr::null_mut();
        let code = unsafe { (api.lockdownd_client_new_with_handshake)(handle, &mut lockdown, crate::LABEL.as_ptr().cast()) };
        if code != 0 {
            return Err(lockdown_error(code));
        }
        let mut descriptor: P = std::ptr::null_mut();
        let code = unsafe { (api.lockdownd_start_service)(lockdown, service.as_ptr(), &mut descriptor) };
        unsafe { (api.lockdownd_client_free)(lockdown) };
        if code != 0 {
            return Err(format!("{}: {}", service.to_string_lossy(), lockdown_error(code)));
        }
        let mut out: P = std::ptr::null_mut();
        let code = unsafe { client(handle, descriptor, &mut out) };
        unsafe { (api.lockdownd_service_descriptor_free)(descriptor) };
        check(code, &service.to_string_lossy())?;
        Ok(out)
    }

    fn string_of(api: &Api, node: P) -> Option<String> {
        if node.is_null() {
            return None;
        }
        let mut len = 0u64;
        let p = unsafe { (api.plist_get_string_ptr)(node, &mut len) };
        if p.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(p.cast::<u8>(), len as usize) };
        Some(String::from_utf8_lossy(bytes).into_owned())
    }

    fn device_name(api: &Api, handle: P) -> String {
        let mut lockdown: P = std::ptr::null_mut();
        if unsafe { (api.lockdownd_client_new_with_handshake)(handle, &mut lockdown, crate::LABEL.as_ptr().cast()) } != 0 {
            return "not trusted - unlock it and tap Trust".into();
        }
        let mut value: P = std::ptr::null_mut();
        let key = c"DeviceName";
        unsafe { (api.lockdownd_get_value)(lockdown, std::ptr::null(), key.as_ptr(), &mut value) };
        let name = string_of(api, value).unwrap_or_default();
        unsafe {
            if !value.is_null() {
                (api.plist_free)(value);
            }
            (api.lockdownd_client_free)(lockdown);
        }
        name
    }

    /// Refreshes the device list (new devices connected, old ones gone) and returns folder names.
    pub fn list_devices() -> Result<Vec<Entry>, String> {
        let api = api()?;
        let now = udids(api)?;
        let mut devices = DEVICES.lock().unwrap();
        devices.retain(|d| now.contains(&d.udid));
        for udid in &now {
            if devices.iter().any(|d| &d.udid == udid) {
                continue;
            }
            let mut handle: P = std::ptr::null_mut();
            check(unsafe { (api.idevice_new)(&mut handle, cstr(udid)?.as_ptr()) }, "idevice_new")?;
            let name = device_name(api, handle);
            // The handle stays open for the plugin's lifetime: AFC connections refer to it.
            devices.push(Device { udid: udid.clone(), handle: Handle(handle), name, apps: None, afcs: HashMap::new(), recent_apps: Vec::new() });
        }
        Ok(devices.iter().map(|d| Entry::folder(location::device_folder(&d.name, &d.udid))).collect())
    }

    /// Runs `f` on the device whose UDID starts with `short`, listing devices first when it is unknown.
    fn with_device<T>(short: &str, f: impl FnOnce(&Api, &mut Device) -> Result<T, String>) -> Result<T, String> {
        let api = api()?;
        if !DEVICES.lock().unwrap().iter().any(|d| d.udid.starts_with(short)) {
            list_devices()?;
        }
        let mut devices = DEVICES.lock().unwrap();
        let device = devices.iter_mut().find(|d| d.udid.starts_with(short)).ok_or("device not connected")?;
        f(api, device)
    }

    /// User apps, cached for a minute; apps that share their files come first.
    pub fn apps(short: &str) -> Result<Arc<Vec<App>>, String> {
        with_device(short, |api, d| {
            if let Some((at, apps)) = &d.apps {
                if at.elapsed() < Duration::from_secs(60) {
                    return Ok(apps.clone());
                }
            }
            let apps = Arc::new(browse_apps(api, d.handle.0)?);
            d.apps = Some((Instant::now(), apps.clone()));
            Ok(apps)
        })
    }

    fn browse_apps(api: &Api, handle: P) -> Result<Vec<App>, String> {
        let client = start_service(api, handle, c"com.apple.mobile.installation_proxy", api.instproxy_client_new)?;
        let mut result: P = std::ptr::null_mut();
        let code = unsafe {
            let options = (api.plist_new_dict)();
            (api.plist_dict_set_item)(options, c"ApplicationType".as_ptr(), (api.plist_new_string)(c"User".as_ptr()));
            let attributes = (api.plist_new_array)();
            for key in [c"CFBundleIdentifier", c"CFBundleDisplayName", c"CFBundleName", c"UIFileSharingEnabled"] {
                (api.plist_array_append_item)(attributes, (api.plist_new_string)(key.as_ptr()));
            }
            (api.plist_dict_set_item)(options, c"ReturnAttributes".as_ptr(), attributes);
            let code = (api.instproxy_browse)(client, options, &mut result);
            (api.plist_free)(options);
            (api.instproxy_client_free)(client);
            code
        };
        check(code, "listing apps")?;
        let mut apps = Vec::new();
        let n = unsafe { (api.plist_array_get_size)(result) };
        for i in 0..n {
            let item = unsafe { (api.plist_array_get_item)(result, i) };
            let get = |k: &CStr| string_of(api, unsafe { (api.plist_dict_get_item)(item, k.as_ptr()) }).unwrap_or_default();
            let bundle = get(c"CFBundleIdentifier");
            if bundle.is_empty() {
                continue;
            }
            let name = [get(c"CFBundleDisplayName"), get(c"CFBundleName")].into_iter().find(|s| !s.is_empty()).unwrap_or_else(|| bundle.clone());
            let node = unsafe { (api.plist_dict_get_item)(item, c"UIFileSharingEnabled".as_ptr()) };
            let mut sharing = 0u8;
            // PLIST_BOOLEAN = 0
            if !node.is_null() && unsafe { (api.plist_get_node_type)(node) } == 0 {
                unsafe { (api.plist_get_bool_val)(node, &mut sharing) };
            }
            apps.push(App { bundle, name, sharing: sharing != 0 });
        }
        unsafe { (api.plist_free)(result) };
        apps.sort_by(|a, b| b.sharing.cmp(&a.sharing).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        Ok(apps)
    }

    /// Opens AFC on one app's container: VendContainer (the whole container) or, when the device refuses,
    /// VendDocuments (Documents only, for apps with iTunes file sharing).
    fn open_container(api: &Api, handle: P, bundle: &str) -> Result<Afc, String> {
        let id = cstr(bundle)?;
        let mut last = String::new();
        for (command, documents_only) in [(c"VendContainer", false), (c"VendDocuments", true)] {
            let ha = start_service(api, handle, c"com.apple.mobile.house_arrest", api.house_arrest_client_new)?;
            let mut result: P = std::ptr::null_mut();
            let sent = unsafe { (api.house_arrest_send_command)(ha, command.as_ptr(), id.as_ptr()) } == 0
                && unsafe { (api.house_arrest_get_result)(ha, &mut result) } == 0;
            let error = if sent { string_of(api, unsafe { (api.plist_dict_get_item)(result, c"Error".as_ptr()) }) } else { Some("no answer".into()) };
            if !result.is_null() {
                unsafe { (api.plist_free)(result) };
            }
            match error {
                None => {
                    let mut afc: P = std::ptr::null_mut();
                    if unsafe { (api.afc_client_new_from_house_arrest_client)(ha, &mut afc) } == 0 {
                        return Ok(Afc { afc: Handle(afc), house_arrest: Handle(ha), documents_only });
                    }
                    last = "AFC on the container failed".into();
                }
                Some(e) => last = e,
            }
            unsafe { (api.house_arrest_client_free)(ha) };
        }
        Err(format!("{bundle}: the device does not share this app's files ({last})"))
    }

    /// The AFC connection for an area, opened on first use.
    fn afc(short: &str, bundle: Option<&str>) -> Result<Arc<Mutex<Afc>>, String> {
        with_device(short, |api, d| {
            let key = bundle.map(str::to_string);
            if let Some(a) = d.afcs.get(&key).cloned() {
                if let Some(b) = bundle {
                    d.touch_app(b);
                }
                return Ok(a);
            }
            let afc = match bundle {
                None => {
                    let afc = start_service(api, d.handle.0, c"com.apple.afc", api.afc_client_new)?;
                    Afc { afc: Handle(afc), house_arrest: Handle(std::ptr::null_mut()), documents_only: false }
                }
                Some(b) => {
                    d.close_apps(MAX_OPEN_APPS - 1);
                    // Still refused (other programs hold services too): close every app container, try once more.
                    match open_container(api, d.handle.0, b) {
                        Ok(afc) => afc,
                        Err(_) => {
                            d.close_apps(0);
                            open_container(api, d.handle.0, b)?
                        }
                    }
                }
            };
            let afc = Arc::new(Mutex::new(afc));
            d.afcs.insert(key, afc.clone());
            if let Some(b) = bundle {
                d.touch_app(b);
            }
            Ok(afc)
        })
    }

    /// Forgets a connection after an error, so the next call reconnects (device replugged, locked, ...).
    fn forget(short: &str, bundle: Option<&str>) {
        if let Some(d) = DEVICES.lock().unwrap().iter_mut().find(|d| d.udid.starts_with(short)) {
            d.afcs.remove(&bundle.map(str::to_string));
            if let Some(b) = bundle {
                d.recent_apps.retain(|x| x != b);
            }
        }
    }

    /// Runs `f` on the area's AFC connection; on failure reconnects once and tries again.
    fn on_afc<T>(short: &str, bundle: Option<&str>, f: impl Fn(&Api, P, bool) -> Result<T, String>) -> Result<T, String> {
        let api = api()?;
        for attempt in 0..2 {
            let conn = afc(short, bundle)?;
            let conn = conn.lock().unwrap();
            let result = f(api, conn.afc.0, conn.documents_only);
            match result {
                Err(_) if attempt == 0 => forget(short, bundle),
                other => return other,
            }
        }
        unreachable!()
    }

    /// NULL-terminated `char**` from libimobiledevice as strings; frees it.
    fn take_list(api: &Api, list: *mut *mut c_char) -> Vec<String> {
        let mut out = Vec::new();
        if list.is_null() {
            return out;
        }
        let mut i = 0;
        loop {
            let p = unsafe { *list.add(i) };
            if p.is_null() {
                break;
            }
            out.push(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned());
            i += 1;
        }
        unsafe { (api.afc_dictionary_free)(list) };
        out
    }

    /// AFC file info (`st_ifmt S_IFDIR st_size 123 st_mtime <ns> ...`) as an entry.
    pub fn entry_from_info(name: &str, pairs: &[String]) -> Entry {
        let get = |k: &str| pairs.chunks(2).find(|kv| kv[0] == k).and_then(|kv| kv.get(1)).map(String::as_str);
        Entry {
            name: name.to_string(),
            dir: get("st_ifmt") == Some("S_IFDIR"),
            size: get("st_size").and_then(|v| v.parse().ok()).unwrap_or(0),
            mtime_ns: get("st_mtime").and_then(|v| v.parse().ok()).unwrap_or(0),
        }
    }

    fn info(api: &Api, afc: P, path: &str) -> Result<Vec<String>, String> {
        let mut list: *mut *mut c_char = std::ptr::null_mut();
        check(unsafe { (api.afc_get_file_info)(afc, cstr(path)?.as_ptr(), &mut list) }, path)?;
        Ok(take_list(api, list))
    }

    fn join(dir: &str, name: &str) -> String {
        if dir.ends_with('/') { format!("{dir}{name}") } else { format!("{dir}/{name}") }
    }

    /// One folder over AFC. AFC has no bulk stat, so each entry costs one more round trip.
    fn list_afc(short: &str, bundle: Option<&str>, path: &str) -> Result<Vec<Entry>, String> {
        on_afc(short, bundle, |api, afc, documents_only| {
            if documents_only && path == "/" {
                return Ok(vec![Entry::folder("Documents")]);
            }
            let mut list: *mut *mut c_char = std::ptr::null_mut();
            check(unsafe { (api.afc_read_directory)(afc, cstr(path)?.as_ptr(), &mut list) }, path)?;
            let names = take_list(api, list);
            Ok(names
                .iter()
                .filter(|n| *n != "." && *n != "..")
                .map(|n| match info(api, afc, &join(path, n)) {
                    Ok(pairs) => entry_from_info(n, &pairs),
                    Err(_) => Entry { name: n.clone(), dir: false, size: 0, mtime_ns: 0 },
                })
                .collect())
        })
    }

    pub fn list(loc: &Location) -> Result<Vec<Entry>, String> {
        match loc {
            Location::Root => list_devices(),
            Location::Device { short } => with_device(short, |_, _| Ok(vec![Entry::folder(location::MEDIA), Entry::folder(location::APPS)])),
            Location::Media { short, path } => list_afc(short, None, path),
            Location::Apps { short } => Ok(apps(short)?
                .iter()
                .filter(|a| a.sharing)
                .map(|a| Entry::folder(location::app_folder(&a.name, &a.bundle)))
                .collect()),
            Location::App { short, bundle, path } => list_afc(short, Some(bundle), path),
        }
    }

    /// Copies a device file into `out`; `progress(done, total)` returns false to abort.
    pub fn read(loc: &Location, out: &mut dyn std::io::Write, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<ReadEnd, String> {
        let (short, bundle, path) = match loc {
            Location::Media { short, path } => (short, None, path),
            Location::App { short, bundle, path } => (short, Some(bundle.as_str()), path),
            _ => return Err("not a file".into()),
        };
        let api = api()?;
        let conn = afc(short, bundle)?;
        let conn = conn.lock().unwrap();
        let afc = conn.afc.0;
        let total = entry_from_info("", &info(api, afc, path)?).size;
        let mut handle = 0u64;
        // AFC_FOPEN_RDONLY = 1
        check(unsafe { (api.afc_file_open)(afc, cstr(path)?.as_ptr(), 1, &mut handle) }, path)?;
        let mut buf = vec![0u8; 1 << 20];
        let mut done = 0u64;
        let result = loop {
            let mut n = 0u32;
            if unsafe { (api.afc_file_read)(afc, handle, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) } != 0 {
                break Err(format!("reading {path} failed"));
            }
            if n == 0 {
                break Ok(ReadEnd::Done);
            }
            if out.write_all(&buf[..n as usize]).is_err() {
                break Ok(ReadEnd::WriteFailed);
            }
            done += n as u64;
            if !progress(done, total) {
                break Ok(ReadEnd::Aborted);
            }
        };
        unsafe { (api.afc_file_close)(afc, handle) };
        result
    }

    #[derive(Debug, PartialEq)]
    pub enum ReadEnd {
        Done,
        Aborted,
        WriteFailed,
    }

    fn area(loc: &Location) -> Result<(&str, Option<&str>, &str), String> {
        match loc {
            Location::Media { short, path } if path != "/" => Ok((short, None, path)),
            Location::App { short, bundle, path } if path != "/" => Ok((short, Some(bundle.as_str()), path)),
            _ => Err("only files and folders inside Media or an app can be changed".into()),
        }
    }

    /// Copies `size` bytes from `input` into a new device file; `progress(done, total)` returns false to abort,
    /// which removes the partial file.
    pub fn write(loc: &Location, input: &mut dyn std::io::Read, size: u64, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<ReadEnd, String> {
        let (short, bundle, path) = area(loc)?;
        let api = api()?;
        let conn = afc(short, bundle)?;
        let conn = conn.lock().unwrap();
        let afc = conn.afc.0;
        let mut handle = 0u64;
        // AFC_FOPEN_WRONLY = 3: create or truncate
        check(unsafe { (api.afc_file_open)(afc, cstr(path)?.as_ptr(), 3, &mut handle) }, path)?;
        let mut buf = vec![0u8; 1 << 20];
        let mut done = 0u64;
        let result = loop {
            let n = match input.read(&mut buf) {
                Ok(0) => break Ok(ReadEnd::Done),
                Ok(n) => n,
                Err(e) => break Err(format!("reading the local file failed: {e}")),
            };
            let mut written = 0u32;
            if unsafe { (api.afc_file_write)(afc, handle, buf.as_ptr().cast(), n as u32, &mut written) } != 0 || written as usize != n {
                break Ok(ReadEnd::WriteFailed);
            }
            done += n as u64;
            if !progress(done, size) {
                break Ok(ReadEnd::Aborted);
            }
        };
        unsafe { (api.afc_file_close)(afc, handle) };
        if !matches!(result, Ok(ReadEnd::Done)) {
            unsafe { (api.afc_remove_path)(afc, cstr(path)?.as_ptr()) };
        }
        result
    }

    pub fn exists(loc: &Location) -> bool {
        let Ok((short, bundle, path)) = area(loc) else { return false };
        on_afc(short, bundle, |api, afc, _| info(api, afc, path)).is_ok()
    }

    pub fn mkdir(loc: &Location) -> Result<(), String> {
        let (short, bundle, path) = area(loc)?;
        on_afc(short, bundle, |api, afc, _| check(unsafe { (api.afc_make_directory)(afc, cstr(path)?.as_ptr()) }, path))
    }

    /// Removes a file or an empty folder (Total Commander removes a folder's content first).
    pub fn remove(loc: &Location) -> Result<(), String> {
        let (short, bundle, path) = area(loc)?;
        on_afc(short, bundle, |api, afc, _| check(unsafe { (api.afc_remove_path)(afc, cstr(path)?.as_ptr()) }, path))
    }

    /// The modification time of a device file, for the copy.
    pub fn mtime(loc: &Location) -> Option<u64> {
        let (short, bundle, path) = match loc {
            Location::Media { short, path } => (short, None, path),
            Location::App { short, bundle, path } => (short, Some(bundle.as_str()), path),
            _ => return None,
        };
        on_afc(short, bundle, |api, afc, _| Ok(entry_from_info("", &info(api, afc, path)?).mtime_ns)).ok().filter(|&t| t > 0)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn afc_info_becomes_an_entry() {
            let pairs: Vec<String> = ["st_size", "1234", "st_blocks", "8", "st_nlink", "1", "st_ifmt", "S_IFREG", "st_mtime", "1500000000123456789"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            let e = super::entry_from_info("a.jpg", &pairs);
            assert!(!e.dir);
            assert_eq!((e.size, e.mtime_ns), (1234, 1_500_000_000_123_456_789));
            let dir = super::entry_from_info("DCIM", &["st_ifmt".to_string(), "S_IFDIR".to_string()]);
            assert!(dir.dir);
        }
    }
}

/// What the user allows, from `[idevicefs]` in Total Commander's plugin ini (fsplugin.ini, the path Total
/// Commander passes to FsSetDefaultParams). Read on every operation: no restart needed after a change.
mod config {
    use std::path::PathBuf;
    use std::sync::Mutex;

    pub const SECTION: &str = "idevicefs";
    pub const COPY: &str = "AllowCopyToDevice";
    pub const DELETE: &str = "AllowDelete";

    pub static INI: Mutex<Option<PathBuf>> = Mutex::new(None);

    /// `key=1` (or true/yes) in `[section]` of ini text; anything else, or missing, is false.
    pub fn flag(text: &str, section: &str, key: &str) -> bool {
        let mut inside = false;
        for line in text.lines() {
            let line = line.trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                inside = name.trim().eq_ignore_ascii_case(section);
            } else if inside {
                if let Some((k, v)) = line.split_once('=') {
                    if k.trim().eq_ignore_ascii_case(key) {
                        let v = v.split(';').next().unwrap_or("").trim();
                        return matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes");
                    }
                }
            }
        }
        false
    }

    pub fn ini_path() -> String {
        INI.lock().unwrap().as_ref().map_or("fsplugin.ini in the Total Commander folder".to_string(), |p| p.display().to_string())
    }

    pub fn allowed(key: &str) -> bool {
        let path = INI.lock().unwrap().clone();
        let text = path.and_then(|p| std::fs::read(p).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        flag(&text, SECTION, key)
    }

    /// What to tell the user when `key` is off.
    pub fn how_to_allow(action: &str, key: &str) -> String {
        format!(
            "{action} on the device is turned off.\n\nTo allow it, open _Settings in the plugin root (\\\\\\iPad iPhone (USB)\\_Settings): \
             Enter on a setting toggles it, Alt+Enter on _Settings opens the settings dialog.\n\n\
             Or add to {}:\n\n[{SECTION}]\n{key}=1\n\nThe change applies at once.",
            ini_path()
        )
    }

    /// Ini text with `key=0|1` set in `[section]`, everything else unchanged (line endings included).
    pub fn set_flag(text: &str, section: &str, key: &str, on: bool) -> String {
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let value = format!("{key}={}", on as u8);
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        let header = lines.iter().position(|l| l.trim().strip_prefix('[').and_then(|l| l.strip_suffix(']')).is_some_and(|n| n.trim().eq_ignore_ascii_case(section)));
        match header {
            None => {
                if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.push(format!("[{section}]"));
                lines.push(value);
            }
            Some(h) => {
                let end = lines[h + 1..].iter().position(|l| l.trim().starts_with('[')).map_or(lines.len(), |i| h + 1 + i);
                let existing = (h + 1..end).find(|&i| lines[i].split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key)));
                match existing {
                    Some(i) => lines[i] = value,
                    None => {
                        // after the section's last non-empty line
                        let at = (h + 1..end).rev().find(|&i| !lines[i].trim().is_empty()).map_or(h + 1, |i| i + 1);
                        lines.insert(at, value);
                    }
                }
            }
        }
        let mut out = lines.join(eol);
        out.push_str(eol);
        out
    }

    /// Saves a flag into Total Commander's plugin ini. The file is read and written byte for byte (Latin-1), so
    /// other plugins' settings in any ANSI code page stay as they are.
    pub fn save(key: &str, on: bool) -> Result<(), String> {
        let path = INI.lock().unwrap().clone().ok_or("Total Commander did not say where its plugin ini is")?;
        let bytes = std::fs::read(&path).unwrap_or_default();
        let text: String = bytes.iter().map(|&b| b as char).collect();
        let out: Vec<u8> = set_flag(&text, SECTION, key, on).chars().map(|c| c as u32 as u8).collect();
        std::fs::write(&path, out).map_err(|e| format!("cannot write {}: {e}", path.display()))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn flags_are_read_from_their_section_only() {
            let ini = "[other]\nAllowDelete=1\n[idevicefs]\nAllowCopyToDevice = 1 ; comment\nAllowDelete=0\n";
            assert!(flag(ini, SECTION, COPY));
            assert!(!flag(ini, SECTION, DELETE));
            assert!(!flag("", SECTION, COPY));
            assert!(flag("[IDEVICEFS]\nallowdelete=yes", SECTION, DELETE));
            assert!(how_to_allow("Deleting", DELETE).contains("[idevicefs]\nAllowDelete=1"));
        }

        #[test]
        fn flags_are_written_in_place_keeping_the_rest() {
            let ini = "[sftp]\r\nx=1\r\n\r\n[idevicefs]\r\nAllowDelete=0\r\n\r\n[other]\r\ny=2\r\n";
            let out = set_flag(ini, SECTION, DELETE, true);
            assert_eq!(out, "[sftp]\r\nx=1\r\n\r\n[idevicefs]\r\nAllowDelete=1\r\n\r\n[other]\r\ny=2\r\n");
            let out = set_flag(&out, SECTION, COPY, true);
            assert_eq!(out, "[sftp]\r\nx=1\r\n\r\n[idevicefs]\r\nAllowDelete=1\r\nAllowCopyToDevice=1\r\n\r\n[other]\r\ny=2\r\n");
            assert!(flag(&out, SECTION, COPY) && flag(&out, SECTION, DELETE));
            assert_eq!(set_flag("[a]\nk=v\n", SECTION, COPY, false), "[a]\nk=v\n\n[idevicefs]\nAllowCopyToDevice=0\n");
            assert_eq!(set_flag("", SECTION, COPY, true), "[idevicefs]\nAllowCopyToDevice=1\n");
        }
    }
}

/// The settings, reachable like Secure FTP's: `_Settings` in the plugin root. Inside it each setting is an entry
/// (Enter toggles it), plus "Settings dialog..."; Alt+Enter on `_Settings` opens the dialog too.
mod settings {
    use crate::config::{self, COPY, DELETE};
    use crate::device::Entry;
    use std::sync::Mutex;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DialogBoxIndirectParamW, EndDialog, SendDlgItemMessageW};

    pub const FOLDER: &str = "_Settings";
    pub const DIALOG: &str = "Settings dialog...";
    const LABELS: [(&str, &str); 2] = [(COPY, "Allow copying to the device"), (DELETE, "Allow deleting on the device")];

    pub fn entry_name(label: &str, on: bool) -> String {
        format!("[{}] {label}", if on { "x" } else { " " })
    }

    pub fn entries() -> Vec<Entry> {
        let file = |name: String| Entry { name, dir: false, size: 0, mtime_ns: 0 };
        let mut out: Vec<Entry> = LABELS.iter().map(|(key, label)| file(entry_name(label, config::allowed(key)))).collect();
        out.push(file(DIALOG.to_string()));
        out
    }

    /// `\_Settings` itself, or something inside it.
    pub fn is_settings(path: &str) -> bool {
        path.trim_matches(['\\', '/']).split(['\\', '/']).next() == Some(FOLDER)
    }

    pub fn is_folder(path: &str) -> bool {
        path.trim_matches(['\\', '/']) == FOLDER
    }

    /// Enter on an entry inside `_Settings`: toggles a setting, or opens the dialog. True when the list changed.
    pub fn activate(path: &str, parent: isize) -> Result<bool, String> {
        let name = path.rsplit(['\\', '/']).next().unwrap_or("");
        if name == DIALOG {
            return dialog(parent);
        }
        let Some((key, _)) = LABELS.iter().find(|(_, label)| name.ends_with(label)) else { return Ok(false) };
        config::save(key, !config::allowed(key))?;
        Ok(true)
    }

    /// The text F3 shows for an entry in `_Settings`.
    pub fn describe() -> String {
        let mut t = String::from("idevicefs settings\r\n\r\n");
        for (key, label) in LABELS {
            t.push_str(&format!("{}  ({key}={})\r\n", entry_name(label, config::allowed(key)), config::allowed(key) as u8));
        }
        t.push_str(&format!("\r\nSaved in [{}] of {}\r\n", config::SECTION, config::ini_path()));
        t.push_str("Enter on a setting toggles it; Alt+Enter on _Settings opens the settings dialog.\r\n");
        t
    }

    // ---- the dialog: an in-memory template (DLGTEMPLATE), no resource file ----

    const IDOK: u16 = 1;
    const IDCANCEL: u16 = 2;
    const ID_COPY: u16 = 101;
    const ID_DELETE: u16 = 102;
    const BUTTON: u16 = 0x0080;
    const STATIC: u16 = 0x0082;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_TABSTOP: u32 = 0x0001_0000;
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_CAPTION: u32 = 0x00C0_0000;
    const WS_SYSMENU: u32 = 0x0008_0000;
    const DS_SETFONT: u32 = 0x40;
    const DS_MODALFRAME: u32 = 0x80;
    const DS_CENTER: u32 = 0x0800;
    const BS_DEFPUSHBUTTON: u32 = 0x1;
    const BS_AUTOCHECKBOX: u32 = 0x3;
    const WM_INITDIALOG: u32 = 0x0110;
    const WM_COMMAND: u32 = 0x0111;
    const WM_CLOSE: u32 = 0x0010;
    const BM_GETCHECK: u32 = 0x00F0;
    const BM_SETCHECK: u32 = 0x00F1;

    /// The checkbox states while the dialog is open (one modal dialog at a time).
    static STATE: Mutex<[bool; 2]> = Mutex::new([false, false]);

    struct Item<'a> {
        style: u32,
        rect: (i16, i16, i16, i16),
        id: u16,
        class: u16,
        text: &'a str,
    }

    fn push_text(t: &mut Vec<u16>, s: &str) {
        t.extend(s.encode_utf16());
        t.push(0);
    }

    fn align4(t: &mut Vec<u16>) {
        if t.len() % 2 == 1 {
            t.push(0);
        }
    }

    /// DLGTEMPLATE + DLGITEMTEMPLATEs as u32 words (the template must start DWORD-aligned).
    fn template(title: &str, size: (i16, i16), items: &[Item]) -> Vec<u32> {
        let mut t: Vec<u16> = Vec::new();
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_SETFONT | DS_MODALFRAME | DS_CENTER;
        t.extend([style as u16, (style >> 16) as u16, 0, 0]);
        t.push(items.len() as u16);
        t.extend([0, 0, size.0 as u16, size.1 as u16]);
        t.push(0); // no menu
        t.push(0); // default class
        push_text(&mut t, title);
        t.push(9); // font size
        push_text(&mut t, "Segoe UI");
        for it in items {
            align4(&mut t);
            let style = it.style | WS_CHILD | WS_VISIBLE;
            t.extend([style as u16, (style >> 16) as u16, 0, 0]);
            t.extend([it.rect.0 as u16, it.rect.1 as u16, it.rect.2 as u16, it.rect.3 as u16]);
            t.push(it.id);
            t.extend([0xFFFF, it.class]);
            push_text(&mut t, it.text);
            t.push(0); // no creation data
        }
        align4(&mut t);
        t.chunks(2).map(|w| w[0] as u32 | (w[1] as u32) << 16).collect()
    }

    unsafe extern "system" fn proc_(dlg: *mut core::ffi::c_void, msg: u32, wparam: usize, _lparam: isize) -> isize {
        match msg {
            WM_INITDIALOG => {
                let state = *STATE.lock().unwrap();
                for (id, on) in [(ID_COPY, state[0]), (ID_DELETE, state[1])] {
                    unsafe { SendDlgItemMessageW(dlg, id as i32, BM_SETCHECK, on as usize, 0) };
                }
                1
            }
            WM_COMMAND => {
                let id = (wparam & 0xFFFF) as u16;
                if id == IDOK {
                    let checked = |id: u16| unsafe { SendDlgItemMessageW(dlg, id as i32, BM_GETCHECK, 0, 0) } == 1;
                    *STATE.lock().unwrap() = [checked(ID_COPY), checked(ID_DELETE)];
                    unsafe { EndDialog(dlg, 1) };
                    1
                } else if id == IDCANCEL {
                    unsafe { EndDialog(dlg, 0) };
                    1
                } else {
                    0
                }
            }
            WM_CLOSE => {
                unsafe { EndDialog(dlg, 0) };
                1
            }
            _ => 0,
        }
    }

    /// The settings dialog; saves on OK. True when something changed.
    pub fn dialog(parent: isize) -> Result<bool, String> {
        let before = [config::allowed(COPY), config::allowed(DELETE)];
        *STATE.lock().unwrap() = before;
        let saved_in = format!("Saved in [{}] of {}", config::SECTION, config::ini_path());
        let items = [
            Item { style: BS_AUTOCHECKBOX | WS_TABSTOP, rect: (10, 10, 250, 12), id: ID_COPY, class: BUTTON, text: "Allow copying to the device (F5 / F6 to the iPad, F7 new folder)" },
            Item { style: BS_AUTOCHECKBOX | WS_TABSTOP, rect: (10, 26, 250, 12), id: ID_DELETE, class: BUTTON, text: "Allow deleting on the device (F8)" },
            Item { style: 0, rect: (22, 40, 238, 18), id: 0xFFFF, class: STATIC, text: "Careful: deleting in Media\\DCIM removes the photos but not their entries in the Photos database (broken thumbnails)." },
            Item { style: 0, rect: (10, 64, 250, 26), id: 0xFFFF, class: STATIC, text: &saved_in },
            Item { style: BS_DEFPUSHBUTTON | WS_TABSTOP, rect: (154, 96, 50, 14), id: IDOK, class: BUTTON, text: "OK" },
            Item { style: WS_TABSTOP, rect: (210, 96, 50, 14), id: IDCANCEL, class: BUTTON, text: "Cancel" },
        ];
        let words = template("idevicefs settings", (270, 118), &items);
        let module = crate::lib::plugin_module().unwrap_or(std::ptr::null_mut());
        // SAFETY: `words` is a complete, DWORD-aligned dialog template that lives until the modal dialog returns.
        let result = unsafe { DialogBoxIndirectParamW(module, words.as_ptr().cast(), parent as _, Some(proc_), 0) };
        if result != 1 {
            return Ok(false);
        }
        let after = *STATE.lock().unwrap();
        for (i, key) in [COPY, DELETE].iter().enumerate() {
            if after[i] != before[i] {
                config::save(key, after[i])?;
            }
        }
        Ok(after != before)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn settings_paths_and_names() {
            assert!(is_settings("\\_Settings") && is_folder("\\_Settings\\"));
            assert!(is_settings("\\_Settings\\[x] Allow deleting on the device"));
            assert!(!is_settings("\\iPad (07528eca)\\Media"));
            assert_eq!(entry_name("Allow deleting on the device", true), "[x] Allow deleting on the device");
        }

        #[test]
        fn dialog_template_is_dword_aligned_and_counts_items() {
            let items = [Item { style: 0, rect: (1, 2, 3, 4), id: 1, class: BUTTON, text: "OK" }];
            let words = template("T", (100, 50), &items);
            let style = words[0];
            assert_eq!(style & DS_SETFONT, DS_SETFONT);
            assert_eq!(words[2] & 0xFFFF, 1, "one item");
        }

        /// Opens the real dialog (Windows rejects a malformed template) and closes it with Cancel.
        #[test]
        #[ignore]
        fn dialog_opens_and_cancels() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};
            let closer = std::thread::spawn(|| {
                let title: Vec<u16> = "idevicefs settings".encode_utf16().chain(Some(0)).collect();
                for _ in 0..100 {
                    let w = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
                    if !w.is_null() {
                        std::thread::sleep(std::time::Duration::from_millis(300));
                        unsafe { PostMessageW(w, WM_COMMAND, IDCANCEL as usize, 0) };
                        return true;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                false
            });
            let changed = dialog(0).expect("dialog");
            assert!(closer.join().unwrap(), "the dialog window appeared");
            assert!(!changed, "Cancel changes nothing");
        }
    }
}

/// The C ABI Total Commander calls (fsplugin.h). Every entry point catches panics: unwinding into Total
/// Commander would abort it. Errors while listing show as one entry whose name is the message.
mod wfx {
    use crate::device::{self, Entry, ReadEnd};
    use crate::location;
    use std::ffi::{CStr, c_char, c_int, c_void};
    use std::panic::catch_unwind;
    use std::sync::Mutex;

    type ProgressProcW = extern "system" fn(c_int, *const u16, *const u16, c_int) -> c_int;
    type RequestProcW = extern "system" fn(c_int, c_int, *const u16, *const u16, *mut u16, c_int) -> c_int;

    static PLUGIN: Mutex<(c_int, Option<ProgressProcW>)> = Mutex::new((0, None));
    static REQUEST: Mutex<Option<RequestProcW>> = Mutex::new(None);
    /// When the last "not allowed" message was shown: one per operation, not one per file.
    static LAST_REFUSAL: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    // fsplugin.h: RT_Other 0, UserName 1, Password 2, Account 3, UserNameFirewall 4, PasswordFirewall 5,
    // TargetDir 6, URL 7, MsgOK 8, MsgYesNo 9, MsgOKCancel 10.
    const RT_MSGOK: c_int = 8;

    fn wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// Shows how to allow a refused action, in Total Commander's own message box (at most every 5 seconds).
    fn refuse(action: &str, key: &str) {
        let mut last = LAST_REFUSAL.lock().unwrap();
        if last.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(5)) {
            return;
        }
        *last = Some(std::time::Instant::now());
        drop(last);
        show_message(&crate::config::how_to_allow(action, key));
    }

    /// A message in Total Commander's own message box.
    fn show_message(text: &str) {
        let (nr, _) = *PLUGIN.lock().unwrap();
        // Copy the callback out: no lock may be held while the dialog is open (TC may call the plugin meanwhile).
        let request = *REQUEST.lock().unwrap();
        if let Some(request) = request {
            let title = wide_z("idevicefs");
            let text = wide_z(text);
            // Total Commander reads (and may write) ReturnedText: a null pointer crashes it.
            let mut returned = [0u16; 1024];
            request(nr, RT_MSGOK, title.as_ptr(), text.as_ptr(), returned.as_mut_ptr(), returned.len() as c_int);
        }
    }

    use windows_sys::Win32::Foundation::{ERROR_NO_MORE_FILES, ERROR_PATH_NOT_FOUND, FILETIME, SetLastError};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, WIN32_FIND_DATAA, WIN32_FIND_DATAW,
    };

    /// Total Commander's HANDLE results, as an integer.
    const INVALID_HANDLE_VALUE: isize = -1;

    const FS_FILE_OK: c_int = 0;
    const FS_FILE_EXISTS: c_int = 1;
    const FS_FILE_NOTFOUND: c_int = 2;
    const FS_FILE_READERROR: c_int = 3;
    const FS_FILE_WRITEERROR: c_int = 4;
    const FS_FILE_USERABORT: c_int = 5;
    const FS_FILE_NOTSUPPORTED: c_int = 6;
    const FS_COPYFLAGS_OVERWRITE: c_int = 1;
    const FS_COPYFLAGS_RESUME: c_int = 2;
    const FS_COPYFLAGS_MOVE: c_int = 4;
    const FS_EXEC_OK: c_int = 0;
    const FS_EXEC_ERROR: c_int = 1;
    const FS_EXEC_YOURSELF: c_int = -1;
    const FS_EXEC_SYMLINK: c_int = -2;

    type FindDataW = WIN32_FIND_DATAW;
    type FindDataA = WIN32_FIND_DATAA;

    /// Nanoseconds since 1970 as a FILETIME (100 ns since 1601); 0 = unknown (0xFFFFFFFF/0xFFFFFFFE, per fsplugin.h).
    pub fn filetime(ns: u64) -> FILETIME {
        if ns == 0 {
            return FILETIME { dwLowDateTime: 0xFFFF_FFFE, dwHighDateTime: 0xFFFF_FFFF };
        }
        let t = ns / 100 + 116_444_736_000_000_000;
        FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 }
    }

    pub fn fill(data: &mut FindDataW, e: &Entry, deletable: bool) {
        data.dwFileAttributes = match (e.dir, deletable) {
            (true, _) => FILE_ATTRIBUTE_DIRECTORY,
            (false, false) => FILE_ATTRIBUTE_READONLY,
            (false, true) => FILE_ATTRIBUTE_NORMAL,
        };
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

    struct Find {
        entries: Vec<Entry>,
        next: usize,
        deletable: bool,
    }

    fn wide_str(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        // SAFETY: TC passes NUL-terminated UTF-16 strings.
        let len = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len) })
    }

    fn entries(path: &str) -> Vec<Entry> {
        if crate::settings::is_settings(path) {
            return crate::settings::entries();
        }
        let result = location::parse(path).ok_or_else(|| "unknown path".to_string()).and_then(|loc| device::list(&loc));
        let result = match (location::parse(path), result) {
            (Some(location::Location::Root), Ok(mut devices)) => {
                devices.insert(0, Entry::folder(crate::settings::FOLDER));
                Ok(devices)
            }
            (Some(location::Location::Root), Err(e)) => {
                // Keep the settings reachable even when no device works.
                return vec![Entry::folder(crate::settings::FOLDER), Entry { name: location::clean(&format!("! {e} (idevicefs {})", crate::full_version())), dir: false, size: 0, mtime_ns: 0 }];
            }
            (_, r) => r,
        };
        match result {
            Ok(list) => list,
            // Show the problem where the user looks: as the only entry.
            Err(e) => vec![Entry { name: location::clean(&format!("! {e} (idevicefs {})", crate::full_version())), dir: false, size: 0, mtime_ns: 0 }],
        }
    }

    fn find_first(path: &str, data: &mut FindDataW) -> isize {
        let entries = entries(path);
        let Some(first) = entries.first() else {
            unsafe { SetLastError(ERROR_NO_MORE_FILES) };
            return INVALID_HANDLE_VALUE;
        };
        let deletable = crate::config::allowed(crate::config::DELETE);
        fill(data, first, deletable);
        Box::into_raw(Box::new(Find { entries, next: 1, deletable })) as isize
    }

    fn find_next(handle: isize, data: &mut FindDataW) -> bool {
        if handle == INVALID_HANDLE_VALUE || handle == 0 {
            return false;
        }
        // SAFETY: handle came from find_first and is not closed yet.
        let find = unsafe { &mut *(handle as *mut Find) };
        let Some(e) = find.entries.get(find.next) else { return false };
        fill(data, e, find.deletable);
        find.next += 1;
        true
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsInitW(plugin_nr: c_int, progress: Option<ProgressProcW>, _log: *const c_void, request: Option<RequestProcW>) -> c_int {
        *PLUGIN.lock().unwrap() = (plugin_nr, progress);
        *REQUEST.lock().unwrap() = request;
        0
    }

    #[repr(C)]
    pub struct DefaultParams {
        size: c_int,
        version_low: u32,
        version_high: u32,
        ini: [c_char; 260],
    }

    /// Total Commander tells the plugin where its ini is (fsplugin.ini): `[idevicefs]` holds the permissions.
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

    /// Copy to the device: needs AllowCopyToDevice=1.
    pub fn put_file(local: &str, remote: &str, flags: c_int, progress: &mut dyn FnMut(u64, u64) -> bool) -> c_int {
        if !crate::config::allowed(crate::config::COPY) {
            refuse("Copying files", crate::config::COPY);
            return FS_FILE_USERABORT; // the message above already explains it; no second error box
        }
        if flags & FS_COPYFLAGS_RESUME != 0 {
            return FS_FILE_NOTSUPPORTED;
        }
        let Some(loc) = location::parse(remote) else { return FS_FILE_WRITEERROR };
        if flags & FS_COPYFLAGS_OVERWRITE == 0 && device::exists(&loc) {
            return FS_FILE_EXISTS;
        }
        let Ok(mut file) = std::fs::File::open(local) else { return FS_FILE_READERROR };
        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
        let code = match device::write(&loc, &mut file, size, progress) {
            Ok(ReadEnd::Done) => FS_FILE_OK,
            Ok(ReadEnd::Aborted) => FS_FILE_USERABORT,
            Ok(ReadEnd::WriteFailed) | Err(_) => FS_FILE_WRITEERROR,
        };
        if code == FS_FILE_OK && flags & FS_COPYFLAGS_MOVE != 0 {
            drop(file);
            let _ = std::fs::remove_file(local);
        }
        code
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsPutFileW(local: *const u16, remote: *const u16, copy_flags: c_int) -> c_int {
        catch_unwind(|| {
            let (nr, proc_) = *PLUGIN.lock().unwrap();
            let mut progress = |done: u64, total: u64| -> bool {
                let Some(p) = proc_ else { return true };
                let percent = if total == 0 { 100 } else { (done * 100 / total).min(100) as c_int };
                p(nr, local, remote, percent) == 0
            };
            put_file(&wide_str(local), &wide_str(remote), copy_flags, &mut progress)
        })
        .unwrap_or(FS_FILE_WRITEERROR)
    }

    /// New folder (F7, and folders of a copy): part of copying to the device.
    #[unsafe(no_mangle)]
    pub extern "system" fn FsMkDirW(path: *const u16) -> c_int {
        catch_unwind(|| {
            if !crate::config::allowed(crate::config::COPY) {
                refuse("Creating folders", crate::config::COPY);
                return false;
            }
            location::parse(&wide_str(path)).is_some_and(|loc| device::mkdir(&loc).is_ok())
        })
        .unwrap_or(false) as c_int
    }

    fn delete(path: *const u16) -> bool {
        if !crate::config::allowed(crate::config::DELETE) {
            refuse("Deleting", crate::config::DELETE);
            return false;
        }
        let path = wide_str(path);
        !is_message(&path) && location::parse(&path).is_some_and(|loc| device::remove(&loc).is_ok())
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsDeleteFileW(path: *const u16) -> c_int {
        catch_unwind(|| delete(path)).unwrap_or(false) as c_int
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsRemoveDirW(path: *const u16) -> c_int {
        catch_unwind(|| delete(path)).unwrap_or(false) as c_int
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsInit(plugin_nr: c_int, _progress: *const c_void, _log: *const c_void, _request: *const c_void) -> c_int {
        PLUGIN.lock().unwrap().0 = plugin_nr;
        0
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

    /// ANSI entry points, required by Total Commander; the Unicode ones are used when present.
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
            let path = unsafe { CStr::from_ptr(path) }.to_string_lossy().into_owned();
            let mut w = zeroed_w();
            let h = find_first(&path, &mut w);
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
        let text = b"iPad iPhone (USB)";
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

    /// Double-click on a file: Total Commander copies it to a temp folder and opens it.
    #[unsafe(no_mangle)]
    pub extern "system" fn FsExecuteFileW(main_win: isize, remote: *mut u16, verb: *const u16) -> c_int {
        catch_unwind(|| {
            let path = wide_str(remote);
            let verb = wide_str(verb);
            if is_message(&path) {
                return FS_EXEC_OK; // an error shown as an entry: nothing to open
            }
            if crate::settings::is_settings(&path) {
                let result = if crate::settings::is_folder(&path) {
                    if !verb.eq_ignore_ascii_case("properties") {
                        return FS_EXEC_ERROR;
                    }
                    crate::settings::dialog(main_win)
                } else if verb.eq_ignore_ascii_case("open") || verb.eq_ignore_ascii_case("properties") {
                    crate::settings::activate(&path, main_win)
                } else {
                    return FS_EXEC_ERROR;
                };
                return match result {
                    // Re-enter the folder so Total Commander shows the new state.
                    Ok(true) => {
                        let target = wide_z(&format!("\\{}", crate::settings::FOLDER));
                        // SAFETY: TC's RemoteName buffer holds MAX_PATH characters.
                        unsafe { std::ptr::copy_nonoverlapping(target.as_ptr(), remote, target.len().min(260)) };
                        FS_EXEC_SYMLINK
                    }
                    Ok(false) => FS_EXEC_OK,
                    Err(e) => {
                        show_message(&format!("Could not save the setting:\n\n{e}"));
                        FS_EXEC_ERROR
                    }
                };
            }
            if verb.eq_ignore_ascii_case("open") { FS_EXEC_YOURSELF } else { FS_EXEC_ERROR }
        })
        .unwrap_or(FS_EXEC_ERROR)
    }

    const FS_ICON_USEDEFAULT: c_int = 0;
    const FS_ICON_EXTRACTED_DESTROY: c_int = 2;
    const FS_ICONFLAG_SMALL: c_int = 1;

    /// Device folders show the plugin's own icon (the one rbang embeds from //ICON).
    #[unsafe(no_mangle)]
    pub extern "system" fn FsExtractCustomIconW(remote: *mut u16, flags: c_int, icon: *mut isize) -> c_int {
        catch_unwind(|| {
            let path = wide_str(remote);
            let is_device = matches!(location::parse(&path), Some(location::Location::Device { .. }));
            if !is_device || icon.is_null() {
                return FS_ICON_USEDEFAULT;
            }
            let size = if flags & FS_ICONFLAG_SMALL != 0 { 16 } else { 32 };
            let Some(module) = crate::lib::plugin_module() else { return FS_ICON_USEDEFAULT };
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

    /// The entry that shows an error message (its name starts with "! ").
    pub fn is_message(path: &str) -> bool {
        path.rsplit(['\\', '/']).next().is_some_and(|n| n.starts_with("! "))
    }

    /// Copy from the device. Read-only plugin: move and resume are not supported.
    pub fn get_file(remote: &str, local: &str, flags: c_int, progress: &mut dyn FnMut(u64, u64) -> bool) -> c_int {
        if flags & (FS_COPYFLAGS_MOVE | FS_COPYFLAGS_RESUME) != 0 {
            return FS_FILE_NOTSUPPORTED;
        }
        if is_message(remote) {
            return FS_FILE_NOTSUPPORTED;
        }
        if crate::settings::is_settings(remote) {
            let local = std::path::Path::new(local);
            if local.exists() && flags & FS_COPYFLAGS_OVERWRITE == 0 {
                return FS_FILE_EXISTS;
            }
            return match std::fs::write(local, crate::settings::describe()) {
                Ok(()) => FS_FILE_OK,
                Err(_) => FS_FILE_WRITEERROR,
            };
        }
        let Some(loc) = location::parse(remote) else { return FS_FILE_NOTFOUND };
        let local = std::path::Path::new(local);
        if local.exists() && flags & FS_COPYFLAGS_OVERWRITE == 0 {
            return FS_FILE_EXISTS;
        }
        let Ok(mut file) = std::fs::File::create(local) else { return FS_FILE_WRITEERROR };
        let end = device::read(&loc, &mut file, progress);
        let code = match end {
            Ok(ReadEnd::Done) => FS_FILE_OK,
            Ok(ReadEnd::Aborted) => FS_FILE_USERABORT,
            Ok(ReadEnd::WriteFailed) => FS_FILE_WRITEERROR,
            Err(_) => FS_FILE_READERROR,
        };
        if code == FS_FILE_OK {
            if let Some(ns) = device::mtime(&loc) {
                let _ = file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_nanos(ns));
            }
        } else {
            drop(file);
            let _ = std::fs::remove_file(local);
        }
        code
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn FsGetFileW(remote: *const u16, local: *const u16, copy_flags: c_int, _info: *const c_void) -> c_int {
        catch_unwind(|| {
            let (nr, proc_) = *PLUGIN.lock().unwrap();
            let mut progress = |done: u64, total: u64| -> bool {
                let Some(p) = proc_ else { return true };
                let percent = if total == 0 { 100 } else { (done * 100 / total).min(100) as c_int };
                p(nr, remote, local, percent) == 0
            };
            get_file(&wide_str(remote), &wide_str(local), copy_flags, &mut progress)
        })
        .unwrap_or(FS_FILE_READERROR)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn times_convert_to_filetime() {
            // 2017-07-14T02:40:00Z
            let ft = filetime(1_500_000_000_000_000_000);
            let t = (ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64;
            assert_eq!(t, 131_444_736_000_000_000);
            assert_eq!((filetime(0).dwLowDateTime, filetime(0).dwHighDateTime), (0xFFFF_FFFE, 0xFFFF_FFFF));
        }

        #[test]
        fn entries_fill_find_data() {
            let mut d = zeroed_w();
            fill(&mut d, &Entry { name: "Ünïcode.jpg".into(), dir: false, size: 5_000_000_000, mtime_ns: 1 }, false);
            assert_eq!((d.nFileSizeHigh, d.nFileSizeLow), (1, 705_032_704));
            assert_eq!(String::from_utf16_lossy(&d.cFileName[..11]), "Ünïcode.jpg");
            assert_eq!(d.dwFileAttributes, FILE_ATTRIBUTE_READONLY);
            let mut a: FindDataA = unsafe { std::mem::zeroed() };
            to_ansi(&d, &mut a);
            let name: Vec<u8> = a.cFileName[..11].iter().map(|&c| c as u8).collect();
            assert_eq!(&name, b"?n?code.jpg");
        }

        #[test]
        fn root_name_is_written_and_terminated() {
            let mut buf = [1 as c_char; 8];
            FsGetDefRootName(buf.as_mut_ptr(), 8);
            assert_eq!(unsafe { CStr::from_ptr(buf.as_ptr()) }.to_str().unwrap(), "iPad iP");
        }

        #[test]
        fn error_entries_are_not_opened_or_copied() {
            assert!(is_message("\\iPad (07528eca)\\Apps\\X (a.b)\\! the device is locked"));
            assert!(!is_message("\\iPad (07528eca)\\Media\\DCIM"));
            assert_eq!(get_file("\\iPad (1)\\Apps\\! locked", "C:\\nope", 0, &mut |_, _| true), FS_FILE_NOTSUPPORTED);
            assert_eq!(crate::device::lockdown_error(-17), "the device is locked: unlock it and try again");
        }

        #[test]
        fn writing_is_refused_until_allowed() {
            // No ini known (tests): everything that changes the device is off.
            assert_eq!(put_file("C:\\nope", "\\iPad (1)\\Media\\x", 0, &mut |_, _| true), FS_FILE_USERABORT);
            let w = wide_z("\\iPad (1)\\Media\\x");
            assert_eq!(FsDeleteFileW(w.as_ptr()), 0);
            assert_eq!(FsMkDirW(w.as_ptr()), 0);
            let mut d = zeroed_w();
            fill(&mut d, &Entry { name: "a".into(), dir: false, size: 1, mtime_ns: 0 }, true);
            assert_eq!(d.dwFileAttributes, FILE_ATTRIBUTE_NORMAL);
        }

        #[test]
        fn move_and_resume_are_refused_before_touching_anything() {
            assert_eq!(get_file("\\x (1)\\Media\\a", "C:\\nope", FS_COPYFLAGS_MOVE, &mut |_, _| true), FS_FILE_NOTSUPPORTED);
        }
    }
}

/// Against a real device: `idevicefs_test.exe --ignored --nocapture`.
#[cfg(test)]
mod live {
    use crate::device;
    use crate::location::{Location, parse};

    fn show(path: &str) -> Vec<device::Entry> {
        let list = device::list(&parse(path).unwrap()).unwrap_or_else(|e| panic!("{path}: {e}"));
        println!("{path}: {} entries", list.len());
        for e in list.iter().take(12) {
            println!("  {}{}  {} bytes  mtime {}", e.name, if e.dir { "\\" } else { "" }, e.size, e.mtime_ns);
        }
        list
    }

    #[test]
    #[ignore]
    fn creates_and_deletes_a_folder_when_allowed() {
        let ini = std::env::temp_dir().join(format!("idevicefs-live-{}.ini", std::process::id()));
        std::fs::write(&ini, "[idevicefs]\nAllowCopyToDevice=1\nAllowDelete=1\n").unwrap();
        *crate::config::INI.lock().unwrap() = Some(ini.clone());
        let devices = show("\\");
        let device = &devices.first().expect("no device connected").name;
        let apps = device::list(&parse(&format!("\\{device}\\Apps")).unwrap()).unwrap();
        let app = apps.iter().find(|a| a.name.starts_with("VLC")).or(apps.first()).expect("an app").name.clone();
        let folder = format!("\\{device}\\Apps\\{app}\\Documents\\idevicefs-test-{}", std::process::id());
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
        assert_eq!(crate::wfx::FsMkDirW(wide(&folder).as_ptr()), 1, "mkdir {folder}");
        assert!(device::exists(&parse(&folder).unwrap()), "{folder} exists");
        assert_eq!(crate::wfx::FsRemoveDirW(wide(&folder).as_ptr()), 1, "rmdir {folder}");
        assert!(!device::exists(&parse(&folder).unwrap()), "{folder} is gone");
        println!("created and deleted {folder}");
        let _ = std::fs::remove_file(ini);
    }

    #[test]
    #[ignore]
    fn opens_every_shared_app_in_a_row() {
        let devices = show("\\");
        let device = &devices.first().expect("no device connected").name;
        let apps = device::list(&parse(&format!("\\{device}\\Apps")).unwrap()).unwrap();
        let mut failed = Vec::new();
        for app in &apps {
            let path = format!("\\{device}\\Apps\\{}\\Documents", app.name);
            match device::list(&parse(&path).unwrap()) {
                Ok(list) => println!("ok   {} ({} entries)", app.name, list.len()),
                Err(e) => {
                    println!("FAIL {}: {e}", app.name);
                    failed.push(app.name.clone());
                }
            }
        }
        assert!(failed.is_empty(), "failed: {failed:?}");
    }

    #[test]
    #[ignore]
    fn browse_and_copy_from_the_connected_device() {
        let devices = show("\\");
        let device = &devices.first().expect("no device connected").name;
        show(&format!("\\{device}"));
        let media = show(&format!("\\{device}\\Media"));
        assert!(media.iter().any(|e| e.dir), "media area has folders");
        let apps = show(&format!("\\{device}\\Apps"));
        if let Some(app) = apps.first() {
            let inside = show(&format!("\\{device}\\Apps\\{}", app.name));
            for e in inside.iter().filter(|e| e.dir).take(1) {
                show(&format!("\\{device}\\Apps\\{}\\{}", app.name, e.name));
            }
        }
        // Copy the smallest file of the media root or its first folder.
        let mut files: Vec<(String, u64)> = Vec::new();
        for e in &media {
            let path = format!("\\{device}\\Media\\{}", e.name);
            if e.dir {
                if let Ok(list) = device::list(&parse(&path).unwrap()) {
                    files.extend(list.iter().filter(|f| !f.dir && f.size > 0).map(|f| (format!("{path}\\{}", f.name), f.size)));
                }
            } else if e.size > 0 {
                files.push((path, e.size));
            }
            if files.len() > 20 {
                break;
            }
        }
        let (remote, size) = files.into_iter().min_by_key(|f| f.1).expect("a file to copy");
        let local = std::env::temp_dir().join(format!("idevicefs-live-{}", std::process::id()));
        let code = crate::wfx::get_file(&remote, local.to_str().unwrap(), 1, &mut |_, _| true);
        assert_eq!(code, 0, "copy {remote}");
        assert_eq!(std::fs::metadata(&local).unwrap().len(), size);
        println!("copied {remote} ({size} bytes)");
        let _ = std::fs::remove_file(local);
        assert!(matches!(parse(&remote), Some(Location::Media { .. })));
    }
}
