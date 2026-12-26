# totalcmd-rust-plugins

Total Commander plugins written in Rust, one folder each, each a single rbang script that builds the plugin and its
install zip.

## Plugins

| Plugin | Type | What it does |
|---|---|---|
| [idevicefs](idevicefs/readme.md) | file system (WFX) | browse an iPad or iPhone over USB: media and shared app files, copy, settings |
| [linktarget](linktarget/readme.md) | content (WDX) | columns with the target of symbolic links and junctions |
| [ownplugins](ownplugins/readme.md) | file system (WFX) | plugin manager: installs the plugins of buckets (git repos of rbang scripts, this one by default), built on your PC with rbang |
| [ownrsyncssh](ownrsyncssh/readme.md) | file system (WFX) | ssh hosts from ~/.ssh/config: fast browsing, instant folder sizes (gdu/du in the background), rsync copies, delete to a .recyclebin, rename |
| [plistview](plistview/readme.md) | lister (WLX) | Apple property lists (binary and XML `.plist`) as readable text |
| [SQLiteFreeViewer](SQLiteFreeViewer/readme.md) | lister (WLX) | SQLite databases: grid, tables, queries, records, read-only, with a current SQLite; huge tables scroll |

## Install

Open `<plugin>/<plugin>.zip` in Total Commander (Enter on it) and accept; 64-bit Total Commander.

## Build and test

```bash
rbang build plistview/plistview.rs                       # plistview.wlx64 and plistview.zip next to the script
rbang test plistview/plistview.rs                        # unit tests
rbang test plistview/plistview.rs --ignored --nocapture  # live tests (real windows, devices, symlinks)
```

Each `<plugin>.rs` declares everything in its header: crates (`//DEPS`), output name (`//OUTPUT`), the install zip
(`//PACKAGE`), `pluginst.inf` (`//FILE`) and the icon (`//ICON`). No Cargo.toml, no side files.

## Tracking

- `.act/`: project-wide work (new plugins, shared changes): `act list` here.
- `<plugin>/.act/`: each plugin's own history: `cd <plugin> && act list`.

History: the plugins started as separate repos (totalcmd-linktarget, totalcmd-idevicefs) and were replayed into
this one in date order, each into its folder.
