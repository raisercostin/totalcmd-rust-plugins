# Acts

- [x] `act01` linktarget: Total Commander content plugin showing symlink/junction target #status/closed
- [x] `act02` Build linktarget as an rbang script with inline pluginst.inf #status/closed

## Authors
- actor01 Local/User #actor/actor01

## Events

### act01
- 2026-12-02T11:01:07+02 #actor/actor01 created title="linktarget: Total Commander content plugin showing symlink/junction target"
- 2026-12-02T11:02:20+02 #actor/actor01 closed reason="built linktarget.wdx64 (exports ContentGetSupportedField/ContentGetValue/ContentGetValueW, no libgcc deps); 7 unit tests pass incl. real symlink, junction, broken link, trailing backslash"

### act02
- 2026-12-06T12:29:47+02 #actor/actor01 created title="Build linktarget as an rbang script with inline pluginst.inf"
- 2026-12-06T12:29:47+02 #actor/actor01 closed reason="linktarget.rs: //DESCRIPTION, //DEPS windows-sys:0.59 (Win32_Foundation, Win32_Storage_FileSystem, Win32_System_SystemServices) replacing the hand-written WIN32_FIND_DATAW/FindFirstFileW/FindClose and reparse constants, #![crate_type = \"cdylib\"], //OUTPUT ${NAME}.wdx64, //PACKAGE ${NAME}.zip, pluginst.inf as //FILE lines; full_version() for the Plugin version field. rbang build linktarget.rs -> linktarget.wdx64 + linktarget.zip (7z t OK; inf same as before except description from //DESCRIPTION); exports ContentGetSupportedField/ContentGetValue/ContentGetValueW, system DLLs only; rbang test: 7 passed (real symlink/junction). Removed pluginst.inf and linktarget_test.exe; readme build section updated."
