# idevicefs

Total Commander file-system plugin to browse an iPad or iPhone over USB, without iTunes and without jailbreak.

## Features

- **Devices**: every connected device that trusts this PC, as `<device name> (<first 8 of UDID>)`. A device that
  is not trusted yet shows "not trusted - unlock it and tap Trust".
- **Media**: the device's media area (AFC): `DCIM` (photos and videos), `Books`, `Downloads`, `Recordings`,
  `PhotoData`, `iTunes_Control`, ... with sizes and dates.
- **Apps**: the apps that share their files (iTunes file sharing), as `<app name> (<bundle id>)`, each with its
  `Documents` folder: books in Bluefire Reader, videos in VLC, files in Documents, FileBrowser, ... The device opens
  only these apps' Documents; other apps' data is reachable only through a backup.
- **Copy to Windows** (F5, or Enter on a file to open it): keeps the file's date, shows progress, can be aborted.
- **Copy to the device, new folder, delete**: off until you allow them (see Settings and permissions). Files show as read-only
  while delete is off.
- Problems (libimobiledevice or Apple's driver missing, device unplugged) show as one entry whose name is the message.

## Settings and permissions

Everything that changes the device is off at first. Like Secure FTP's connections, the settings sit in the plugin
root as `_Settings`:

- Enter on `_Settings` lists the settings; **Enter on one toggles it**:
  `[ ] Allow copying to the device` (F5 / F6 to the iPad, F7 new folder) and `[ ] Allow deleting on the device` (F8).
- **Alt+Enter on `_Settings`** (or Enter on `Settings dialog...`) opens a dialog with the same checkboxes.
- F3 on an entry shows the current settings and where they are saved.

They are saved in Total Commander's plugin ini (`fsplugin.ini`, the file Total Commander names to the plugin), which
can also be edited by hand:

```ini
[idevicefs]
AllowCopyToDevice=1
AllowDelete=1
```

The plugin reads it on every operation, so a change applies at once. A refused action shows a message saying how to
allow it, once per operation.

Careful: deleting photos in `Media\DCIM` removes the files but not their entries in the Photos database, so the
Photos app then shows broken thumbnails. Deleting in an app's `Documents` is safe. Copying to the device needs free
space on it.

The plugin's icon (a tablet with a folder) is drawn inline in the script (`//ICON`); Total Commander shows it for the
plugin and for each device folder.

## Requirements

- [libimobiledevice](https://github.com/libimobiledevice-win32/imobiledevice-net) DLLs, found in this order: the
  folder in `IDEVICEFS_LIBIMOBILEDEVICE`, the plugin's folder, `PATH` (also through scoop shims such as
  `idevice_id.shim`), `%SCOOP%` or `%USERPROFILE%\scoop` `\apps\libimobiledevice\current`.
  Easiest: `scoop install retools/libimobiledevice`.
- Apple Mobile Device Support (USB driver and service): `winget install Apple.AppleMobileDeviceSupport` (or iTunes).

## Install

1. In Total Commander, navigate to `idevicefs.zip` and press Enter; Total Commander finds `pluginst.inf` and offers
   to install the plugin. (By hand: Configuration → Options → Plugins → File system plugins (.WFX) → Configure → Add,
   and pick `idevicefs.wfx64`.)
2. Open Network Neighborhood (`\\\` in the command line, or the drive menu) and enter **iPad iPhone (USB)**.

## Build and test

One file: an [rbang](../../2026-11-28--rbang) script with its crates in `//DEPS` (libloading, windows-sys),
`#![crate_type = "cdylib"]` so rbang builds a DLL, and Total Commander's `pluginst.inf` written inline.

```bash
rbang build idevicefs.rs                            # idevicefs.wfx64 + idevicefs.zip (DLL + pluginst.inf)
rbang test idevicefs.rs                             # unit tests
rbang test idevicefs.rs --ignored --nocapture       # live: browses and copies from the connected device
```

The header says what the build produces: `//OUTPUT ${NAME}.wfx64`, `//PACKAGE ${NAME}.zip`, and `pluginst.inf` as
`//FILE` lines with `${NAME}`, `${VERSION}` (from `const VERSION`) and `${DESCRIPTION}` (from `//DESCRIPTION`).

`pluginst.inf` says `file=idevicefs.wfx`: Total Commander's convention names the 32-bit file, and 64-bit
Total Commander appends `64`. Only the 64-bit plugin is built. Close Total Commander before rebuilding over a loaded
`idevicefs.wfx64`.

## How it works

The plugin loads `imobiledevice.dll` and `plist.dll` at run time and uses the device services iTunes uses:
`com.apple.afc` for the media area, `com.apple.mobile.house_arrest` (`VendContainer`, falling back to
`VendDocuments`) for app files and `com.apple.mobile.installation_proxy` for the app list. Connections stay open and
are reopened once after an error. AFC has no bulk stat, so listing a folder costs one round trip per entry.
