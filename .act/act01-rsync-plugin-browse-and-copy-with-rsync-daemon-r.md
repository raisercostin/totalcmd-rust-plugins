## Request (2026-12-25, user's words)

> i want to create a new totalcmd plugin but for rsync and ssh. the problem with current one that i use is that it doesn't get fast the dir size

Answers to the scoping questions:

- Servers: "Synology NAS, Linux servers (Hetzner etc.), Android phone, rsync:// daemon modules, any device with ssh or/and rsync should work. having a gdu will be nice. maybe use the value and trigger a new gdu in background is a good way"
- Hosts: ~/.ssh/config
- First version: browse + fast size + copy down (uploads/deletes later, behind settings)

## Context

- Current plugin: Secure FTP (sftpplug.wfx). Folder size is slow: Total Commander lists one folder per round trip.
- Plan: on FS_STATUS_OP_CALCSIZE run one remote tree listing (gdu export when present, else find -printf / du, else
  rsync --list-only -r for daemon modules) and answer the per-folder listings from memory; show the cached size at
  once and refresh it with a background gdu.
