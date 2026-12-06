# linktarget

Total Commander content plugin that shows where a symbolic link or junction points.

## Features

- **Target**: the path stored in the link (symlink or junction), Unicode-safe, without `\\?\` / `\??\` prefixes. Relative symlink targets are shown as stored.
- **Type**: `symlink`, `junction`, or `reparse` (other reparse points, e.g. cloud placeholders). Empty for normal files and folders.
- **Target exists**: whether the link resolves (spot broken links, e.g. on an unplugged drive).
- **Plugin version**.

## Install

1. In Total Commander, navigate to `linktarget.zip` and press Enter. Total Commander finds `pluginst.inf` inside and offers to install the plugin. (To install by hand instead: Configuration → Options → Plugins → Content plugins (.WDX) → Configure → Add, and pick `linktarget.wdx64`.)
2. Configuration → Options → Custom columns → New, then add `[=linktarget.Target]` and `[=linktarget.Type]`. You can also add them with the `+` button, under Plugins → linktarget.
3. Switch the panel to that view (Ctrl+Shift+F1..F9, or right-click the column header).

The fields also work in tooltips (Configuration → Display → Tooltips → custom fields), in search (Alt+F7 → Plugins), and in multi-rename.

## Build and test

One file: an [rbang](../../2026-11-28--rbang) script with its crate in `//DEPS` (windows-sys),
`#![crate_type = "cdylib"]` so rbang builds a DLL, and Total Commander's `pluginst.inf` written inline as `//FILE`
lines (`${NAME}`, `${VERSION}` from `const VERSION`, `${DESCRIPTION}` from `//DESCRIPTION`).

```bash
rbang build linktarget.rs     # linktarget.wdx64 + linktarget.zip (DLL + pluginst.inf), the install package
rbang test linktarget.rs      # tests
```

Total Commander locks the loaded plugin, so close Total Commander before rebuilding over `linktarget.wdx64`.
Tests create real symlinks, so they need Developer Mode or admin rights.
