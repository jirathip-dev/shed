wire: send
params: SendParams
on: name
input: yes
script: guarded

Paste text into the terminal, then press enter: bracketed when the program has turned bracketed paste on, unless `no_paste`; no enter with `no_enter`.
While a person has an unsent line (typed through `terminal.input`), the send waits until they press enter or clear it (`ctrl+u`, `ctrl+c`), or `DRAFT_HELD` once `draft_wait` seconds (default 60, 0 off) pass after their last key, writing nothing.
Sends go in one at a time, each whole.
ACP: the text goes to the bridge as it is.
`attachments` (`upload` handles) go with the text: a PTY terminal gets each file's path after the text, space-separated; an ACP bridge sends each with the next prompt as a block the agent declared (`promptCapabilities`): an image or audio file up to 5 MB as an `image` or `audio` block, a UTF-8 text file under 1 MB as an embedded `resource`, anything else as a `resource_link` to the saved file. An unknown handle is `INVALID_PARAMS`.
