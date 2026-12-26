## Request (2026-12-26, user's words)

> create one more totalcmd plugin that adds to totalcmd a menu that opens a view of installable "plugins" and a tab with buckets. one bucket is this https://github.com/raisercostin/totalcmd-rust-plugins . with this plugin the rust/rbang can be used if installed. so for distribution only a simple rust rbang script is enough. there is also a readme there. maybe in the spirit of literate programming rbang scripts should also contain a markdown section that encompass them? but how to present a file also renderable as markdown but also interpretable by rbang? maybe we need a tool that is extracting files from a markdown? demark file1.md|foo and foo will receive filenames that are extracted in a tempdir ?

Answers to the scoping questions:

- UI: "Folder view (Recommended)": a file-system plugin, like ownrsyncssh:

  ```
  \\\totalcmd plugins\
    Available\
      ownrsyncssh   wfx  ssh hosts, fast folder sizes
      plistview     wlx  Apple property lists
    Installed\
      linktarget    0.1.0  (bucket: totalcmd-rust-plugins)
    Buckets\
      totalcmd-rust-plugins  github.com/raisercostin/...
      + Add bucket...
    _Settings
  ```

- Literate scripts: "1 is best (so add an act to rbang explaining the feature, rationale and all important context
  from here, including my rambling) but 1 should be based on a demark tool (add an act to
  d:\home\raiser\work\2026-12-06--tools\ same advice as before, add also priorart maybe we don't need it)"
  (1 = rbang reads .md, like jbang). Recorded as rbang act38 and tools act01 (demark).
- Bucket: "Folder convention (Recommended)": every top-level `<name>/` with `<name>.rs` (or `<name>.md`) is a
  plugin; its type and description come from the script header (`//DESCRIPTION`, `//FILE pluginst.inf type=...`).

## Plan

- WFX plugin, one rbang script like the others (name to decide with the user; working name `ownplugins`, in line
  with ownrsyncssh). Folders: `Available`, `Installed`, `Buckets`, `_Settings` (Secure FTP style, as in idevicefs).
- Buckets: git repos (default: https://github.com/raisercostin/totalcmd-rust-plugins). Kept in `[<name>]` of
  fsplugin.ini; "+ Add bucket..." asks for a URL. Fetch with `git` (clone/pull into %LOCALAPPDATA%) or with rbang's
  URL scripts (rbang act36) once they exist.
- Available: each plugin of each bucket, with type, version and description read from the script header; F3 shows its
  readme. Installed: plugins found in Total Commander's plugin settings (wincmd.ini [FileSystemPlugins],
  [ContentPlugins], [ListerPlugins], [PackerPlugins]) with the version from their folder.
- Install = Enter on a plugin: `rbang build <script>` (needs Rust + rbang; when missing, say how to install them),
  then FS_EXEC_SYMLINK into the built zip, so Total Commander shows its own install prompt (proposed folder, version,
  update). No direct writes to wincmd.ini.
- "Menu": a button bar button or a usercmd.ini `em_` command that opens `\\\<name>\` (documented in the readme).
- Same safety as the other plugins: every command in the connection log, nothing changed without the user's action,
  clean unload (see ownrsyncssh's lifetime module).
