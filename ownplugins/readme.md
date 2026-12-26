# ownplugins

A plugin manager inside Total Commander. Plugins come as **one rbang script each** from git repos ("buckets"); the
manager builds them on your PC with rbang and hands the zip to Total Commander's own install dialog. Shows up as
`ownplugins` in Network Neighborhood (`\\\ownplugins`).

- **Available**: every plugin of every bucket, with its type (`.wfx`, `.wdx`, `.wlx`, `.wcx`), version, the version
  you have installed, and what it does. Each plugin is a folder holding:
  - `[x] Installed - Enter to uninstall` when Total Commander has it: **Enter** opens Total Commander's
    Plugins settings; there **Configure** next to the plugin type, choose it, **Remove** (Total Commander keeps its
    plugin list in memory while it runs, so ownplugins does not edit `wincmd.ini` itself). Next to it
    `[Update with rbang]` when the bucket has a newer version (the Installed column of Available
    says `0.1.0, update: 0.2.0`), else `[Rebuild with rbang and reinstall]`; Total Commander asks to update it.
    Updating a plugin Total Commander has loaded works, ownplugins itself included: the loaded file is renamed to
    `<file>.old-<time>` and copied back, so the install can write over it; the old copy is deleted later.
  - `[ ] Build with rbang and install` when it does not: **Enter** builds the plugin on your PC (`rbang build`, in Total Commander's
    progress dialog with Cancel; the first build of a plugin takes a few minutes, later ones seconds). Total
    Commander then opens the built zip and asks whether to install or update it, as when you press Enter on a plugin
    zip. **F3** explains these steps and shows the readme.
  - `<name>.rs`: the source. The plugin is built from this script alone. Enter or F3 to read it.
  - `readme.md`: how to use the plugin.
  - Screenshots and recordings (`.png`, `.jpg`, `.gif`, `.webp`) the bucket keeps next to the script or in
    `<name>/screenshots/`. Enter or F3 shows them.
- **Installed**: the plugins Total Commander has (from `wincmd.ini`), with their version when their folder has a
  `pluginst.inf`. Enter opens the plugin's folder.
- **Buckets**: the git repos it reads. Default:
  [github.com/raisercostin/totalcmd-rust-plugins](https://github.com/raisercostin/totalcmd-rust-plugins).
  `[Add bucket]` asks for a git URL, **F8** removes a bucket, `[Update buckets]` pulls them all now (otherwise each
  is pulled at most once an hour, when you open Available).
- A bucket is any git repo with one plugin per top-level folder: `<name>/<name>.rs`, an rbang script whose header
  says `//FILE pluginst.inf type=...`, `//PACKAGE ${NAME}.zip` and `//DESCRIPTION ...` (as every plugin in this repo).
  Nothing else to maintain: no index file, no binaries to publish.
- It changes nothing by itself: installing is Total Commander's own dialog, and the only files it writes are the
  bucket clones in `buckets\` of its own plugin folder (next to `ownplugins.wfx64`, so with Total Commander's
  settings; `OWNPLUGINS_DATA` points elsewhere) and the `Buckets=` line in `fsplugin.ini`.

## Install

Open `ownplugins.zip` in Total Commander (Enter on it) and accept; 64-bit Total Commander. Needs
[Git for Windows](https://git-scm.com) to fetch buckets, and Rust ([rustup.rs](https://rustup.rs)) with
[rbang](https://github.com/raisercostin/rbang) to build plugins.

Like a menu: add a button to the button bar (or a `usercmd.ini` command) with the command `cd \\\ownplugins`.

## Settings

In `fsplugin.ini` (next to `wincmd.ini`), section `[ownplugins]`:

| Key | Default | Meaning |
|---|---|---|
| `Buckets` | `https://github.com/raisercostin/totalcmd-rust-plugins` | bucket URLs, separated by spaces |

Environment: `OWNPLUGINS_RBANG`, `OWNPLUGINS_GIT` point to `rbang.exe` / `git.exe` when they are not on PATH.

Log: `ownplugins.log` in the plugin folder (every git and rbang command, its exit code and duration).

## Build and test

```bash
rbang build ownplugins.rs                         # ownplugins.wfx64 and ownplugins.zip
rbang test ownplugins.rs                          # unit tests
rbang test ownplugins.rs --ignored --nocapture    # live: clones the default bucket, lists it, builds linktarget
```
