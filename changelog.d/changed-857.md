- `code grep`, `wait --output` and a script's `text.matches` take the `regex` crate's syntax: `(?i)`, named groups,
  `[[:alpha:]]` and `\p{L}` work, `\0` is now `\x00`, and a plain `{` is now `\{`. shed's limits on a pattern, and ASCII
  `\d \w \s \b`, stay. With `-i`, `code grep` also finds the non-ASCII case of a letter (#857, #867).
