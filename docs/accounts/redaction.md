# Redaction

`redact` (in shed-core) replaces with `[redacted]`:

- every run of 20 or more token characters (letters, digits and `-_.+=~`) that holds both a letter and a digit;
- the value of a link's `token`, `secret`, `password` or `key` parameter.

A terminal whose `TerminalInfo` has `redacted` set (a login's) shows its text only through `redact`: `read`,
`screen.watch`, `wait`'s `output` and its events all pass through it, and `attach` is refused with `READONLY`,
since an attached client would see the raw screen.
