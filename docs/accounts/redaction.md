# Redaction

`redact` (in shed-core) replaces with `[redacted]`:

- every run of 20 or more token characters (letters, digits and `-_.+=~`) that holds both a letter and a digit;
- the value of a link's `token`, `secret`, `password` or `key` parameter.

A terminal whose `TerminalInfo` has `redacted` set (a login's) shows its text only through redaction: `read`,
`screen.watch`, `wait`'s `output` and its events all pass through it, and `attach` is refused with `READONLY`,
since an attached client would see the raw screen.

## Links that wrap

A link keeps its long parameters, so a sign-in link stays usable. When the terminal wraps a link at the last column,
its rows are redacted as one link, with the rows in scrollback that wrap into the first row shown.

- Only the terminal's own wrap joins rows. A row the program ends itself (`\r\n`, or a cursor move to the next row)
  ends the link, however full the row is. The next row is then redacted as plain text: a long run in it becomes
  `[redacted]`, and the end of a secret shows if it is under 20 characters. A program that wraps its own links gets
  them back in pieces.
- Erasing the start of a row, or moving another row under a wrapped one, ends the join. So does printing over the
  start of the top row, for the join with scrollback.
- Printing over either side of any other join, or widening the terminal, leaves the rows joined but unsure: they are
  redacted both as one link and as plain text.
- A link whose start is above the rows shown is redacted both ways too, since its tail is no use as a link.

A server that hands its terminals over passes the joins on at the end of the repaint text, which the next server reads
when it adopts the terminal. Printing the same escape from a program changes nothing.
