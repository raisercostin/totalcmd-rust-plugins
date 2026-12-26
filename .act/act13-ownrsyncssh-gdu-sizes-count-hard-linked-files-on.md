User question (verbatim):

> du considers innodes when adds? meaning if you have a dir/file foo to baz and one is 100G and the other 100G you would see both with 100G but parent with 100G only?

Found: du counts a hard-linked inode once per run; the gdu reader (parse_gdu) adds every entry's asize and ignores gdu's hard-link markers, so a server with gdu would count hard links twice. Waiting for the user's go-ahead to fix.
