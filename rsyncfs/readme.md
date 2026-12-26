# rsyncfs

Total Commander file-system plugin for your ssh hosts, with **fast folder sizes**. Shows up as `rsync ssh` in
Network Neighborhood (`\\\`). Read-only: it never changes anything on the server.

- **Hosts**: every `Host` in `~/.ssh/config` (no wildcards) is a folder. Your keys, agent, ports, users and
  known_hosts work as they do for `ssh`; nothing to set up in the plugin.
- **Browsing**: one ssh connection per host stays open, so each folder is one round trip (about 0.1 s).
- **Size column**: folders show their size straight away, using the last value measured. When that value is older
  than 15 minutes, a background run measures it again on the server with **gdu** if the server has it, else
  `du -b`, else `du -k`. One run covers every subfolder of the folder you are in. Values are kept between sessions.
- **Space / F5 / search on folders**: Total Commander normally lists a folder tree one folder at a time (one round
  trip each: that is why Secure FTP is slow). rsyncfs fetches the whole tree with one `find` and answers from
  memory. On a Synology home with 245,000 folders and 1.6 million entries this takes 2m20s instead of 245,000 round
  trips.
- **Copy to the PC (F5)**: small new files stream over the open connection. Large files (over 64 MB) and files that
  already exist locally go through **rsync** (only the changed parts move, and an interrupted copy continues). If the
  server refuses rsync (Synology outside the shared folders), the copy falls back to ssh.
- **Never freezes Total Commander for long**: a wait over half a second shows Total Commander's progress dialog
  with Cancel (as Secure FTP does while connecting). Connecting gives up after 5 s, a silent server after 20 s, and a
  host that just failed answers at once with its error for the next 30 s.
- **Connection log**: like Secure FTP, the FTP bar above the panels shows each command the plugin runs (`find`,
  `du`/`gdu`, `rsync`, `head`) the moment it starts, background size runs included, then its result and duration;
  Disconnect closes the host's ssh connection.
- Errors show as an entry named `! <message>` in the folder.
- Works with any server that has a POSIX shell: GNU find (Linux, Synology) or busybox/toybox (Android, routers).

## Install

Open `rsyncfs.zip` in Total Commander (Enter on it) and accept; 64-bit Total Commander. Needs the MSYS2 rsync +
ssh bundle (`scoopix install main/rsync`, or scoop `rsync-msys2`).

To see folder sizes: the plugin brings a default column view (Size, Date). If your panel uses another view, right
click the column header and choose the plugin's view, or add the column `rsyncfs.Size`.

## Settings

In `fsplugin.ini` (next to `wincmd.ini`), section `[rsyncfs]`:

| Key | Default | Meaning |
|---|---|---|
| `SizeMaxAgeMinutes` | 15 | after this, a folder size is shown and measured again in the background |
| `TimeoutSeconds` | 20 | a command that sends nothing for this long gives up the connection |

Environment: `RSYNCFS_RSYNC`, `RSYNCFS_SSH` point to other rsync/ssh binaries (keep them a matching MSYS2 pair).

Log: `%LOCALAPPDATA%\rsyncfs\rsyncfs.log` (connections, listings, size runs, copies, with durations). Measured
sizes: `%LOCALAPPDATA%\rsyncfs\sizes\<host>.tsv`.

## Build and test

```bash
rbang build rsyncfs.rs                         # rsyncfs.wfx64 and rsyncfs.zip
rbang test rsyncfs.rs                          # unit tests
rbang test rsyncfs.rs --ignored --nocapture    # live: RSYNCFS_TEST_HOST (default raisercostin3.synology.me), RSYNCFS_TEST_DIR
```
