`shed send <t> <text> [--no-paste] [--no-enter] [--draft-wait S] [--steer]` / `shed keys <t> enter esc ctrl+c…`

Paste text then press enter (bracketed when the program asks for it), or press keys.
Sends go in whole, one at a time, and wait while a person attached has an unsent line (60 s by default, `--draft-wait` to set it, 0 to send at once; past it the send fails and writes nothing).
On an ACP agent that can, `--steer` puts the message into the running turn, waits for the agent's answer and prints whether it joined the turn or started a new one; one not delivered fails with the reason (`docs/acp/steer.md`).
