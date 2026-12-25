wire: send
params: SendParams
on: name
input: yes
script: guarded

Paste text into the terminal, then press enter: bracketed when the program has turned bracketed paste on, unless `no_paste`; no enter with `no_enter`.
While a person has an unsent line (typed through `terminal.input`), the send waits until they press enter or clear it (`ctrl+u`, `ctrl+c`), or `DRAFT_HELD` once `draft_wait` seconds (default 60, 0 off) pass after their last key, writing nothing.
Sends go in one at a time, each whole.
ACP: plain text goes to the bridge as one prompt, newlines and all (`no_enter` and `no_paste` do nothing); text starting with `RS` (`\x1e`) must be whole frames, each `RS`, one JSON input and a newline, else `INVALID_PARAMS` and nothing is written. A person's unsent line holds it as above. A prompt makes the lane `working` as it is written, so a held one leaves the state as it was.
ACP, `steer`: the message joins the running turn instead of starting one after it. When no turn is running, or none can take it, it is sent as a prompt, once. The call returns as the message is written; its `steer` event, with the `id` given here, says what became of it: `joined`, `new_turn` or `failed`. A failed message is not sent again by itself. The agent must have the capability `steer`, else `INVALID_PARAMS` and nothing is written.
`attachments` (`upload` handles) go with the text: a PTY terminal gets each file's path after the text, space-separated; an ACP bridge sends each with the next prompt as a block the agent declared (`promptCapabilities`): an image or audio file up to 5 MB as an `image` or `audio` block, a UTF-8 text file under 1 MB as an embedded `resource`, anything else as a `resource_link` to the saved file. An unknown handle is `INVALID_PARAMS`.
