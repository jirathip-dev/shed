`shed code grep|find|outline [--on M]`

Search code on the server's machine without starting a process: `grep <pattern> [path]` (`-F`, `-i`, `-w`, `--count`, `--hidden`, `-g GLOB`) prints the matching lines grouped by the symbols around them; `find <words> [path] [--top N]` ranks the files that best answer the words; `outline <file>` lists a file's functions, types and sections.
The walk keeps to `.gitignore` and skips binary files; over its limits is `LIMIT`.
