`shed code grep|find|outline [--on M]`

Search code on the server's machine without starting a process: `grep <pattern> [path]` (`-F`, `-i`, `-w`, `--count`, `--hidden`, `-g GLOB`) prints the matching lines grouped by the symbols around them; `find <words> [path] [--top N]` ranks the files that best answer the words; `outline <file>` lists a file's functions, types and sections.

A pattern (here, in `wait --output` and in a script's `text.matches`) is in the [`regex` crate's syntax](https://docs.rs/regex/latest/regex/#syntax): groups, `|`, `{n,m}`, `(?i)`, `(?<name>…)`, `[[:alpha:]]`, `\p{L}`; no lookaround or backreferences. Two things differ: `\d`, `\w`, `\s` and `\b` are ASCII, and `.` matches a line end too (`(?-s)` turns that off). A count over 1,000, groups nested over 100 deep, a pattern over 4,000 steps or 64 KiB, and one with too many wide classes (over 64 `\p{…}`, say) are refused.
Since #857, `\0` is written `\x00`, a plain `{` is written `\{`, a plain `[` inside `[…]` is written `\[`, and `\<` and `\>` are word edges, not plain characters.

The walk keeps to `.gitignore` and skips binary files; over its limits is `LIMIT`. `-g` takes `.gitignore` syntax, where braces are plain: for two endings give `-g` twice (`-g '*.rs' -g '*.txt'`), not `*.{rs,txt}`.
