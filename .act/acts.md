# Acts

- [ ] `act01` ownrsyncssh: browse ssh hosts and copy with rsync (also rsync:// daemon modules), fast folder sizes, from Total Commander #doing/actor01 #lease-start/1798224763 #lease-duration/PT1H #status/doing
  - [ ] `act13` ownrsyncssh: gdu sizes count hard-linked files once, as du does #status/open
  - [x] `act12` ownrsyncssh: no freezes, live command log, Total sorts by size, removing the plugin unloads cleanly #status/closed
  - [x] `act11` ownrsyncssh: rename the plugin and its Network Neighborhood name to ownrsyncssh #status/closed
  - [x] `act09` rsyncfs: check in Total Commander that Space, the Size column and the default view behave as designed #status/closed
  - [ ] `act08` ownrsyncssh: upload, mkdir, delete, rename behind _Settings permissions #status/open
    - [x] `act10` ownrsyncssh: delete to .recyclebin (source symlink), delete for good inside it, rename/move/mkdir #status/closed
  - [ ] `act07` ownrsyncssh: rsync:// daemon modules (no ssh shell): browse and sizes via rsync --list-only -r #status/open
- [ ] `act02` sqlite plugin for SQLite 3 databases (sms.db, Manifest.db, *.sqlitedb): lister with schema, tables and rows; maybe a file system view with tables as folders and rows as CSV #status/open
  - [ ] `act06` SQLiteFreeViewer right-click menu: column widths (to text, long to 50%/25%, fit window), copy, view record, table info, integrity check, reload table/database, filter, setup, about #status/open
  - [ ] `act05` SQLiteFreeViewer grid: table dropdown, query box, record view, info page, copy as TSV, search, status bar, rowid paging #status/open
  - [ ] `act04` SQLiteFreeViewer: read-only lister with a current bundled SQLite; detects by header #status/open
- [x] `act03` one project for all Total Commander Rust plugins: merge linktarget, idevicefs, plistview with history into totalcmd-plugins, one folder per plugin, shared readme and acts #status/closed
- [ ] `act14` plugin manager plugin: folders Available, Installed, Buckets in Network Neighborhood; builds bucket plugins with rbang and opens their zip to install #doing/actor01 #lease-start/1798287201 #lease-duration/PT1H #status/doing
- [ ] `act15` screenshots and gif/webp recordings for every plugin, shown in readmes and in ownplugins #status/open

## Authors
- actor01 Local/User #actor/actor01

## Events

### act01
- 2026-12-06T18:43:30+02 #actor/actor01 created title="rsync plugin: browse and copy with rsync (daemon rsync:// modules or over ssh), delta copies, from Total Commander"
- 2026-12-25T20:52:43+02 #actor/actor01 started duration="PT1H" expires-unix="1798228363"
- 2026-12-25T20:52:43+02 #actor/actor01 added content="act01-rsync-plugin-browse-and-copy-with-rsync-daemon-r.md"
- 2026-12-26T14:03:02+02 #actor/actor01 updated title="ownrsyncssh: browse ssh hosts and copy with rsync (also rsync:// daemon modules), fast folder sizes, from Total Commander"

### act02
- 2026-12-06T18:43:30+02 #actor/actor01 created title="sqlite plugin for SQLite 3 databases (sms.db, Manifest.db, *.sqlitedb): lister with schema, tables and rows; maybe a file system view with tables as folders and rows as CSV"

### act03
- 2026-12-06T18:43:30+02 #actor/actor01 created title="one project for all Total Commander Rust plugins: merge linktarget, idevicefs, plistview with history into totalcmd-plugins, one folder per plugin, shared readme and acts"
- 2026-12-06T18:53:20+02 #actor/actor01 closed reason="Merged with history: the 11 commits of linktarget, idevicefs and plistview replayed in date order into this repo, each into its folder; every plugin folder byte-identical to its original repo (same git tree hashes); per-plugin .act kept, root .act for project work; remote totalcmd-rust-plugins"

### act04
- 2026-12-20T17:08:41+02 #actor/actor01 created title="sqliteview: read-only text lister (tables, schema, first rows) with a current bundled SQLite; detects by header"
- 2026-12-20T17:08:41+02 #actor/actor01 moved parent="act02"
- 2026-12-20T17:30:22+02 #actor/actor01 updated title="SQLiteFreeViewer: read-only lister with a current bundled SQLite; detects by header"

### act05
- 2026-12-20T17:18:01+02 #actor/actor01 created title="sqliteview v2: grid, table dropdown, query box, record view, info page, copy as TSV, search, status bar"
- 2026-12-20T17:18:01+02 #actor/actor01 moved parent="act02"
- 2026-12-20T17:30:22+02 #actor/actor01 updated title="SQLiteFreeViewer grid: table dropdown, query box, record view, info page, copy as TSV, search, status bar, rowid paging"

### act06
- 2026-12-20T17:30:22+02 #actor/actor01 created title="SQLiteFreeViewer right-click menu: column widths (to text, long to 50%/25%, fit window), copy, view record, table info, integrity check, reload table/database, filter, setup, about"
- 2026-12-20T17:30:22+02 #actor/actor01 moved parent="act02"

### act07
- 2026-12-25T21:09:24+02 #actor/actor01 created title="rsyncfs: rsync:// daemon modules (no ssh shell): browse and sizes via rsync --list-only -r"
- 2026-12-25T21:09:24+02 #actor/actor01 moved parent="act01"
- 2026-12-26T13:43:41+02 #actor/actor01 updated title="ownrsyncssh: rsync:// daemon modules (no ssh shell): browse and sizes via rsync --list-only -r"

### act08
- 2026-12-25T21:09:25+02 #actor/actor01 created title="rsyncfs: upload, mkdir, delete, rename behind _Settings permissions"
- 2026-12-25T21:09:25+02 #actor/actor01 moved parent="act01"
- 2026-12-26T13:43:41+02 #actor/actor01 updated title="ownrsyncssh: upload, mkdir, delete, rename behind _Settings permissions"

### act09
- 2026-12-25T21:09:25+02 #actor/actor01 created title="rsyncfs: check in Total Commander that Space, the Size column and the default view behave as designed"
- 2026-12-25T21:09:25+02 #actor/actor01 moved parent="act01"
- 2026-12-25T21:17:13+02 #actor/actor01 closed reason="checked in Total Commander 2026-12-25: Space on device-oneplus6T-costin (3923 folders, 249329 entries) = one find in 2.2s, total 217729226084 bytes in 6s; background du for 50250 folders in 17s matches (du -b also counts folder entries); default view shows Size and Total"

### act10
- 2026-12-26T12:36:46+02 #actor/actor01 created title="rsyncfs: delete to .recyclebin (source symlink), delete for good inside it, rename/move/mkdir"
- 2026-12-26T12:36:46+02 #actor/actor01 moved parent="act08"
- 2026-12-26T13:43:41+02 #actor/actor01 updated title="ownrsyncssh: delete to .recyclebin (source symlink), delete for good inside it, rename/move/mkdir"
- 2026-12-26T13:43:42+02 #actor/actor01 closed reason="done in f2639f0: behind AllowDelete/AllowRename in _Settings; live test on the Synology recycles a file and a folder, checks the source symlink, deletes for good in the bin, renames, copies, mkdir"

### act11
- 2026-12-26T13:43:41+02 #actor/actor01 created title="ownrsyncssh: rename the plugin and its Network Neighborhood name to ownrsyncssh"
- 2026-12-26T13:43:41+02 #actor/actor01 moved parent="act01"
- 2026-12-26T13:43:42+02 #actor/actor01 closed reason="done: folder, files, ini section, log folder, env vars and FsGetDefRootName are ownrsyncssh (0357436, 405f739, 59d4be3)"

### act12
- 2026-12-26T13:43:41+02 #actor/actor01 created title="ownrsyncssh: no freezes, live command log, Total sorts by size, removing the plugin unloads cleanly"
- 2026-12-26T13:43:41+02 #actor/actor01 moved parent="act01"
- 2026-12-26T13:43:42+02 #actor/actor01 closed reason="done: main thread never waits for sizes, background log lines posted to a hidden window (b97cbd8, bb32df0), Total is ft_numeric_floating (0db09d6), clean shutdown on FsContentPluginUnloading with an extra self-reference as fallback (457aa5a); live tests pass"

### act13
- 2026-12-26T13:43:51+02 #actor/actor01 created title="ownrsyncssh: gdu sizes count hard-linked files once, as du does"
- 2026-12-26T13:43:51+02 #actor/actor01 moved parent="act01"

### act14
- 2026-12-26T14:03:01+02 #actor/actor01 created title="plugin manager plugin: \\\\<name> with Available, Installed, Buckets; builds bucket plugins with rbang and opens their zip to install"
- 2026-12-26T14:03:19+02 #actor/actor01 updated title="plugin manager plugin: \\\\<name> with Available, Installed, Buckets; builds bucket plugins with rbang and opens their zip to install"
- 2026-12-26T14:03:26+02 #actor/actor01 updated title="plugin manager plugin: folders Available, Installed, Buckets in Network Neighborhood; builds bucket plugins with rbang and opens their zip to install"
- 2026-12-26T14:13:21+02 #actor/actor01 started duration="PT1H" expires-unix="1798290801"

### act15
- 2026-12-26T18:15:12+02 #actor/actor01 created title="screenshots and gif/webp recordings for every plugin, shown in readmes and in ownplugins"

## Graph

| Relation | From | To |
| --- | --- | --- |
| `contains` | `act01` | `act07` |
| `contains` | `act01` | `act08` |
| `contains` | `act01` | `act09` |
| `contains` | `act01` | `act11` |
| `contains` | `act01` | `act12` |
| `contains` | `act01` | `act13` |
| `contains` | `act02` | `act04` |
| `contains` | `act02` | `act05` |
| `contains` | `act02` | `act06` |
| `contains` | `act08` | `act10` |

```mermaid
flowchart LR
  act01["act01 ownrsyncssh: browse ssh hosts and copy with rsync (also rsync:// daemon modules), fast folder sizes, from Total Commander"]
  act02["act02 sqlite plugin for SQLite 3 databases (sms.db, Manifest.db, *.sqlitedb): lister with schema, tables and rows; maybe a file system view with tables as folders and rows as CSV"]
  act04["act04 SQLiteFreeViewer: read-only lister with a current bundled SQLite; detects by header"]
  act05["act05 SQLiteFreeViewer grid: table dropdown, query box, record view, info page, copy as TSV, search, status bar, rowid paging"]
  act06["act06 SQLiteFreeViewer right-click menu: column widths (to text, long to 50%/25%, fit window), copy, view record, table info, integrity check, reload table/database, filter, setup, about"]
  act07["act07 ownrsyncssh: rsync:// daemon modules (no ssh shell): browse and sizes via rsync --list-only -r"]
  act08["act08 ownrsyncssh: upload, mkdir, delete, rename behind _Settings permissions"]
  act09["act09 rsyncfs: check in Total Commander that Space, the Size column and the default view behave as designed"]
  act10["act10 ownrsyncssh: delete to .recyclebin (source symlink), delete for good inside it, rename/move/mkdir"]
  act11["act11 ownrsyncssh: rename the plugin and its Network Neighborhood name to ownrsyncssh"]
  act12["act12 ownrsyncssh: no freezes, live command log, Total sorts by size, removing the plugin unloads cleanly"]
  act13["act13 ownrsyncssh: gdu sizes count hard-linked files once, as du does"]
  act01 -->|contains| act07
  act01 -->|contains| act08
  act01 -->|contains| act09
  act01 -->|contains| act11
  act01 -->|contains| act12
  act01 -->|contains| act13
  act02 -->|contains| act04
  act02 -->|contains| act05
  act02 -->|contains| act06
  act08 -->|contains| act10
```
