# ownrsyncssh

Total Commander file-system plugin for your ssh hosts, with **fast folder sizes**. Shows up as `ownrsyncssh` in
Network Neighborhood (`\\\`). It changes nothing on your servers until you allow deleting or renaming in
`_Settings`.

- **Hosts**: every `Host` in `~/.ssh/config` (no wildcards) is a folder. Your keys, agent, ports, users and
  known_hosts work as they do for `ssh`; nothing to set up in the plugin.
- **Browsing**: one ssh connection per host stays open, so each folder is one round trip (about 0.1 s).
- **Size column**: folders show their size straight away, using the last value measured. When that value is older
  than 15 minutes, a background run measures it again on the server with **gdu** if the server has it, else
  `du -b`, else `du -k`. One run covers every subfolder of the folder you are in. Values are kept between sessions.
  The column reads like `1.50 GB` and sorts by size. With `du`, hard links count once: two names for one 100 GB
  file show 100 GB each, their folder 100 GB (with gdu they still count twice).
- **Space / F5 / search on folders**: Total Commander normally lists a folder tree one folder at a time (one round
  trip each: that is why Secure FTP is slow). ownrsyncssh fetches the whole tree with one `find` and answers from
  memory. On a Synology home with 245,000 folders and 1.6 million entries this takes 2m20s instead of 245,000 round
  trips.
- **Copy to the PC (F5)**: small new files stream over the open connection. Large files (over 64 MB) and files that
  already exist locally go through **rsync** (only the changed parts move, and an interrupted copy continues). If the
  server refuses rsync (Synology outside the shared folders), the copy falls back to ssh.
- **Never freezes Total Commander for long**: a wait over half a second shows Total Commander's progress dialog
  with Cancel (as Secure FTP does while connecting). Connecting gives up after 5 s, a silent server after 20 s, and a
  host that just failed answers at once with its error for the next 30 s. Total Commander's window never waits for
  a folder size: one still being measured shows empty until it is known.
- **Safe to remove**: removing the plugin in Total Commander stops its ssh/rsync processes and threads first, then
  it unloads (if something does not stop within 5 s it stays loaded until Total Commander exits).
- **Connection log**: like Secure FTP, the FTP bar above the panels shows each command the plugin runs (`find`,
  `du`/`gdu`, `rsync`, `head`) the moment it starts, background size runs included, then its result and duration;
  Disconnect closes the host's ssh connection.
- **Delete to a recycle bin (F8)**, when allowed: the file or folder moves to
  `.recyclebin/<date-time> <name>/<name>`, next to a symlink `source` pointing to where it was (to put it back:
  move it there). The bin is in the highest folder above it that you can write to on the same disk, so the move is
  instant: a Synology shared folder (`/volume1/data/.recyclebin`), your home, `/` for root. A whole folder goes in
  one `mv`, not file by file. **F8 inside a `.recyclebin` deletes for good** (`rm -rf`). Top-level folders (`/etc`)
  are never deleted.
- **Rename, move, copy, new folder (F2, F6, F5, F7)**, when allowed: inside one host, done on the server (`mv`,
  `cp -a`, `mkdir`); nothing travels through the PC.
- Errors show as an entry named `! <message>` in the folder.
- Works with any server that has a POSIX shell: GNU find (Linux, Synology) or busybox/toybox (Android, routers).

## Install

Open `ownrsyncssh.zip` in Total Commander (Enter on it) and accept; 64-bit Total Commander. Needs the MSYS2 rsync +
ssh bundle (`scoopix install main/rsync`, or scoop `rsync-msys2`).

To see folder sizes: the plugin brings a default column view (Size, Total, Date): Size is Total Commander's own
(Space fills it for folders), Total is the plugin's measured size. If your panel uses another view, right click the
column header and choose the plugin's view, or add the column `ownrsyncssh.Size`.

Formerly `rsyncfs` (shown as `rsync ssh`): remove that one in the plugin settings, then install this zip. Saved
paths under `\\\rsync ssh\` become `\\\ownrsyncssh\`.

## Settings

`_Settings` in the plugin root: Enter on a setting toggles it, Alt+Enter on `_Settings` opens the settings dialog,
F3 shows them. They are saved in `fsplugin.ini` (next to `wincmd.ini`), section `[ownrsyncssh]`, and apply at once:

| Key | Default | Meaning |
|---|---|---|
| `AllowDelete` | 0 | F8: to the recycle bin; inside `.recyclebin`, for good |
| `AllowRename` | 0 | F2 rename, F6 move, F5 copy between two panels on the same host, F7 new folder |
| `SizeMaxAgeMinutes` | 15 | after this, a folder size is shown and measured again in the background |
| `TimeoutSeconds` | 20 | a command that sends nothing for this long gives up the connection |

Environment: `OWNRSYNCSSH_RSYNC`, `OWNRSYNCSSH_SSH` point to other rsync/ssh binaries (keep them a matching MSYS2 pair).

Log: `%LOCALAPPDATA%\ownrsyncssh\ownrsyncssh.log` (connections, listings, size runs, copies, with durations). Measured
sizes: `%LOCALAPPDATA%\ownrsyncssh\sizes\<host>.tsv`.

## Build and test

```bash
rbang build ownrsyncssh.rs                         # ownrsyncssh.wfx64 and ownrsyncssh.zip
rbang test ownrsyncssh.rs                          # unit tests
rbang test ownrsyncssh.rs --ignored --nocapture    # live: OWNRSYNCSSH_TEST_HOST (default raisercostin3.synology.me), OWNRSYNCSSH_TEST_DIR
```
