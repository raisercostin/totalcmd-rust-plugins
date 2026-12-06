# plistview

Total Commander lister plugin (WLX) that shows Apple property lists as readable text: F3 / Ctrl+Q on a `.plist`.

## Features

- Binary (`bplist00`) and XML plists, shown as an indented `key: value` tree with the number of keys and items.
- Embedded binary plists (NSKeyedArchiver blobs, data inside preferences) are opened inline.
- Data shows as text when it is text, else its size and first bytes in hex; dates in ISO form; `UID(n)` for
  NSKeyedArchiver references (the index in `$objects`).
- Detects `.plist` files and any file that starts with `bplist00`, whatever its extension. Other files are left to
  the next viewer.
- Lister's search (F7, F3 / Shift+F3; match case, whole words, backwards), select all, copy; word wrap follows
  Lister's setting. Esc, N/P and the view-mode keys go to Lister.

```
group.co.uk.multipie.calibreCompanion.plist  -  binary plist (bplist00), 521 bytes  -  plistview 0.1.0

syncNewerBooksThisTime: true
calibreContentServerAlias:  (1 keys)
  Books in calibre (on PC port 8080): "Books in calibre (on PC port 8080)"
cloudProvider: "dropbox"
discoveredCalibreTextColumns:  (1 keys)
  #myshelves: "My Shelves"
```

## Install

Open `plistview.zip` in Total Commander (Enter on it) and accept the installation. It needs the 64-bit Total
Commander; to update, close Total Commander's lister windows first or reinstall from the new zip.

## Build and test

```bash
rbang build plistview.rs                       # plistview.wlx64 and the install package plistview.zip
rbang test plistview.rs                        # unit tests
rbang test plistview.rs --ignored --nocapture  # opens the viewer window on a sample plist and searches in it
```

One rbang script (`#![crate_type = "cdylib"]`, crates `plist` and `windows-sys` in `//DEPS`); pluginst.inf and the
icon are inline in its header.
