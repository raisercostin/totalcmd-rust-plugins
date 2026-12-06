# Acts

- [ ] `act01` idevicefs: Total Commander plugin to browse an iPad/iPhone over USB #status/open
  - [x] `act12` Settings in the plugin root (toggle entries + dialog) and a plugin icon #status/closed
  - [x] `act11` Fix access violation when a refused upload or mkdir shows its message #status/closed
  - [x] `act10` Allow copy to the device and delete behind fsplugin.ini permissions #status/closed
  - [x] `act09` Keep at most 2 app containers open; say why the device refuses a service #status/closed
  - [x] `act08` rbang build idevicefs.rs alone produces the plugin and the install zip #status/closed
  - [x] `act07` Single source file: pluginst.inf inline, zip from rbang export zip #status/closed
  - [x] `act06` Build as an rbang script with //DEPS instead of plain rustc #status/closed
  - [x] `act05` Readme, installable zip, tests incl. live device test #status/closed
  - [x] `act04` Copy files from the device to Windows with progress and abort #status/closed
  - [x] `act03` Browse devices, Media (AFC) and app containers (house_arrest) with sizes and dates #status/closed
  - [x] `act02` Load libimobiledevice DLLs at run time (plugin dir, PATH, scoop shim, SCOOP) #status/closed

## Authors
- actor01 Local/User #actor/actor01

## Events

### act01
- 2026-12-06T12:01:21+02 #actor/actor01 created title="idevicefs: Total Commander plugin to browse an iPad/iPhone over USB"

### act02
- 2026-12-06T12:01:21+02 #actor/actor01 created title="Load libimobiledevice DLLs at run time (plugin dir, PATH, scoop shim, SCOOP)"
- 2026-12-06T12:01:21+02 #actor/actor01 moved parent="act01"
- 2026-12-06T12:05:11+02 #actor/actor01 closed reason="lib::candidates: IDEVICEFS_LIBIMOBILEDEVICE, plugin dir, PATH (+ scoop .shim path= target), SCOOP/USERPROFILE scoop apps/libimobiledevice/current; LoadLibraryExW(LOAD_WITH_ALTERED_SEARCH_PATH) of imobiledevice.dll + plist.dll, 34 functions bound by GetProcAddress; no foreign free needed (plist_get_string_ptr, afc_dictionary_free). Found D:/home/raiser-apps/apps/libimobiledevice/current via the shim. Unit test for shim parsing."

### act03
- 2026-12-06T12:01:21+02 #actor/actor01 created title="Browse devices, Media (AFC) and app containers (house_arrest) with sizes and dates"
- 2026-12-06T12:01:21+02 #actor/actor01 moved parent="act01"
- 2026-12-06T12:05:11+02 #actor/actor01 closed reason="Live on iPad5,1 iOS 10.3.1: root lists 'iPad (07528eca)'; device -> Media, Apps; Media root 12 entries with sizes/dates (Books, DCIM, Downloads, PhotoData, iTunes_Control...); Apps lists the 16 UIFileSharingEnabled apps from installation_proxy (ReturnAttributes limited); VendContainer is refused for App Store apps, VendDocuments works -> app folder shows Documents (AFC denies '/', error 10); Bluefire Reader Documents: 65 books with sizes/dates. Errors show as a '! message' entry."

### act04
- 2026-12-06T12:01:21+02 #actor/actor01 created title="Copy files from the device to Windows with progress and abort"
- 2026-12-06T12:01:21+02 #actor/actor01 moved parent="act01"
- 2026-12-06T12:05:11+02 #actor/actor01 closed reason="FsGetFileW: AFC read in 1 MiB chunks, ProgressProcW percent, abort deletes the partial file, overwrite/exists handled, MOVE/RESUME -> not supported (read-only), sets the local mtime from st_mtime. Live: copied Media/PhotoData/PhotoBulletins.plist, size matches. FsExecuteFileW open -> FS_EXEC_YOURSELF."

### act05
- 2026-12-06T12:01:21+02 #actor/actor01 created title="Readme, installable zip, tests incl. live device test"
- 2026-12-06T12:01:21+02 #actor/actor01 moved parent="act01"
- 2026-12-06T12:05:11+02 #actor/actor01 closed reason="readme.md (features, requirements, install, build/test, how it works), pluginst.inf (type=wfx), .gitignore like linktarget, idevicefs.zip (pluginst.inf + idevicefs.wfx64, 1.2 MB, imports only Windows system DLLs, exports FsInit/FsInitW/FsFindFirst(W)/FsFindNext(W)/FsFindClose/FsGetDefRootName/FsExecuteFileW/FsGetFileW). 8 unit tests + 1 live test pass. Not yet tried inside Total Commander itself."

### act06
- 2026-12-06T12:11:08+02 #actor/actor01 created title="Build as an rbang script with //DEPS instead of plain rustc"
- 2026-12-06T12:11:08+02 #actor/actor01 moved parent="act01"
- 2026-12-06T12:11:08+02 #actor/actor01 closed reason="User: 'you should have build with rbang. in the rbang way of adding deps'. idevicefs.rs is now an rbang script: //DESCRIPTION, //DEPS libloading:0.8 windows-sys:0.59 (Win32_Foundation, Win32_Storage_FileSystem, Win32_System_LibraryLoader), #![crate_type = \"cdylib\"] (rbang act30). libloading replaces hand-written LoadLibraryExW/GetProcAddress; windows-sys WIN32_FIND_DATAW/A, FILETIME, SetLastError, GetModuleHandleExW replace copied structs/externs; full_version() from SCRIPT_VERSION. rbang build -O idevicefs.wfx64 idevicefs.rs -> exports unchanged, imports only Windows system DLLs; rbang test: 8 passed; rbang test --ignored: live browse + copy ok. Zip rebuilt. Rejected: plain rustc like linktarget (no crates, hand-written FFI)."

### act07
- 2026-12-06T12:24:47+02 #actor/actor01 created title="Single source file: pluginst.inf inline, zip from rbang export zip"
- 2026-12-06T12:24:47+02 #actor/actor01 moved parent="act01"
- 2026-12-06T12:24:47+02 #actor/actor01 closed reason="pluginst.inf moved into idevicefs.rs as //FILE pluginst.inf lines (rbang act31); separate pluginst.inf and hand-made 7z zip removed. rbang export zip -O idevicefs.zip --name idevicefs.wfx64 idevicefs.rs -> 7z t OK, 2 files: idevicefs.wfx64 (1297965 B) + pluginst.inf (172 B, CRLF, same 6 lines as before). Only the 64-bit plugin is built (user's TC is 64-bit 11.56). Readme updated."

### act08
- 2026-12-06T12:27:52+02 #actor/actor01 created title="rbang build idevicefs.rs alone produces the plugin and the install zip"
- 2026-12-06T12:27:52+02 #actor/actor01 moved parent="act01"
- 2026-12-06T12:27:52+02 #actor/actor01 closed reason="Header: //OUTPUT ${NAME}.wfx64, //PACKAGE ${NAME}.zip, pluginst.inf //FILE lines with ${NAME}/${VERSION}/${DESCRIPTION} (rbang act32, act33). 'rbang build idevicefs.rs' -> idevicefs.wfx64 + idevicefs.zip (2 files, 7z t OK, DLL identical). Readme build section reduced to build/test."

### act09
- 2026-12-06T12:38:03+02 #actor/actor01 created title="Keep at most 2 app containers open; say why the device refuses a service"
- 2026-12-06T12:38:03+02 #actor/actor01 moved parent="act01"
- 2026-12-06T12:38:03+02 #actor/actor01 closed reason="Bug from Total Commander: after opening ~5 apps every new app failed ('house_arrest failed (-256)'), already opened folders kept working from the connection cache. Cause: one house_arrest+AFC connection kept open per app, never closed; the device limits open services (real lockdown error -12 once started via lockdownd_start_service). Fix: services start through lockdown (start_service) so errors are named (locked, too many connections, not trusted, disconnected); at most MAX_OPEN_APPS=2 app containers open (LRU, recent_apps), and on refusal all app containers are closed and the open retried once. Error entries ('! ...') are no longer opened or copied (FsExecuteFileW -> FS_EXEC_OK, FsGetFileW -> not supported). Live test opens_every_shared_app_in_a_row: 16/16 ok (with TC also connected); browse_and_copy ok; 9 unit tests pass. Rebuilt idevicefs.wfx64 + zip."

### act10
- 2026-12-06T12:50:10+02 #actor/actor01 created title="Allow copy to the device and delete behind fsplugin.ini permissions"
- 2026-12-06T12:50:10+02 #actor/actor01 moved parent="act01"
- 2026-12-06T12:50:11+02 #actor/actor01 closed reason="FsSetDefaultParams stores TC's plugin ini path; [idevicefs] AllowCopyToDevice / AllowDelete (default off), read on every operation. FsPutFileW (AFC write in 1 MiB chunks, progress, abort removes the partial file, exists/overwrite, move deletes the local file), FsMkDirW (needs AllowCopyToDevice), FsDeleteFileW/FsRemoveDirW (need AllowDelete). Refused: RequestProcW RT_MsgOK with the [idevicefs] line to add and the ini path, at most every 5 s, then FS_FILE_USERABORT/false so TC adds no second error. Files are read-only in listings while delete is off. Tests: flags_are_read_from_their_section_only, writing_is_refused_until_allowed (11 unit pass); live creates_and_deletes_a_folder_when_allowed: mkdir + rmdir in VLC Documents ok. Readme Permissions section incl. DCIM/Photos database warning."

### act11
- 2026-12-06T13:06:06+02 #actor/actor01 created title="Fix access violation when a refused upload or mkdir shows its message"
- 2026-12-06T13:06:06+02 #actor/actor01 moved parent="act01"
- 2026-12-06T13:06:06+02 #actor/actor01 closed reason="User screenshots: TC 11.56 access violation (stack in TC, base 0400000) on F7 and on F5 upload to the iPad. Cause: refuse() called RequestProcW with type 7 = RT_URL (input box) instead of RT_MsgOK = 8, and ReturnedText = null, maxlen 0; TC wrote into it. Fix: RT_MSGOK = 8 (constants listed from fsplugin.h), 1024-char reply buffer, locks released before the modal dialog. 11 unit tests pass; rebuilt wfx64 + zip. To verify in TC after reinstall: F5/F7 on the iPad show the idevicefs message."

### act12
- 2026-12-06T13:13:50+02 #actor/actor01 created title="Settings in the plugin root (toggle entries + dialog) and a plugin icon"
- 2026-12-06T13:13:50+02 #actor/actor01 moved parent="act01"
- 2026-12-06T13:13:50+02 #actor/actor01 closed reason="User liked Secure FTP's config ('try actually both', 'also create an icon'). Root lists _Settings first (also when no device works); inside: '[ ] Allow copying to the device', '[ ] Allow deleting on the device' (Enter toggles, FS_EXEC_SYMLINK back to \\_Settings refreshes the list) and 'Settings dialog...'; Alt+Enter on _Settings opens the dialog: in-memory DLGTEMPLATE (no .rc), 2 checkboxes, DCIM warning, ini path, OK/Cancel, DialogBoxIndirectParamW with TC's main window as parent. F3 on an entry shows the values. config::set_flag edits [idevicefs] in place (line endings kept), save() reads/writes fsplugin.ini as Latin-1 bytes. //ICON inline SVG (tablet + folder) embedded by rbang (now also for cdylib, rbang change uncommitted), FsExtractCustomIconW returns it for device folders. Tests: settings_paths_and_names, dialog_template_is_dword_aligned_and_counts_items, flags_are_written_in_place_keeping_the_rest (14 unit pass); live dialog_opens_and_cancels: window found by title and cancelled. Not yet tried inside TC."

## Graph

| Relation | From | To |
| --- | --- | --- |
| `contains` | `act01` | `act02` |
| `contains` | `act01` | `act03` |
| `contains` | `act01` | `act04` |
| `contains` | `act01` | `act05` |
| `contains` | `act01` | `act06` |
| `contains` | `act01` | `act07` |
| `contains` | `act01` | `act08` |
| `contains` | `act01` | `act09` |
| `contains` | `act01` | `act10` |
| `contains` | `act01` | `act11` |
| `contains` | `act01` | `act12` |

```mermaid
flowchart LR
  act01["act01 idevicefs: Total Commander plugin to browse an iPad/iPhone over USB"]
  act02["act02 Load libimobiledevice DLLs at run time (plugin dir, PATH, scoop shim, SCOOP)"]
  act03["act03 Browse devices, Media (AFC) and app containers (house_arrest) with sizes and dates"]
  act04["act04 Copy files from the device to Windows with progress and abort"]
  act05["act05 Readme, installable zip, tests incl. live device test"]
  act06["act06 Build as an rbang script with //DEPS instead of plain rustc"]
  act07["act07 Single source file: pluginst.inf inline, zip from rbang export zip"]
  act08["act08 rbang build idevicefs.rs alone produces the plugin and the install zip"]
  act09["act09 Keep at most 2 app containers open; say why the device refuses a service"]
  act10["act10 Allow copy to the device and delete behind fsplugin.ini permissions"]
  act11["act11 Fix access violation when a refused upload or mkdir shows its message"]
  act12["act12 Settings in the plugin root (toggle entries + dialog) and a plugin icon"]
  act01 -->|contains| act02
  act01 -->|contains| act03
  act01 -->|contains| act04
  act01 -->|contains| act05
  act01 -->|contains| act06
  act01 -->|contains| act07
  act01 -->|contains| act08
  act01 -->|contains| act09
  act01 -->|contains| act10
  act01 -->|contains| act11
  act01 -->|contains| act12
```
