# A message into the running turn

A plain `shed send` starts a turn, and an agent that is working takes it up only after the turn it is in. With `--steer`
the message joins the running turn instead, so the agent reads it while it works:

```sh
shed send t1 "Rename the config module"
shed send --steer t1 "Keep the old name as an alias"   # t1 joined the running turn
```

- The agent must announce it: ACP's `initialize` answer has `_meta.steering.supported`, and the session's
  `capabilities.steer` is then `true` (`shed get`). The Claude and Codex adapters do. A provider record's
  `[capabilities]` can state it for an adapter that does not say. For any other agent, and on the
  [stream driver](stream-driver.md), the send is refused and nothing is written.
- A client sends `steer: true`, and an `id` of its own when it wants to know its message again. `send` returns once the
  message is written; a `steer` event with that `id` says what became of it.
- A server older than `steer` ignores the field and sends a plain prompt, with no `steer` event. Check
  `capabilities.steer` first, as `shed send --steer` does.

| `outcome` | What happened |
|---|---|
| `joined` | The message is part of the running turn. No `turn` event follows, and the turn still has one `reply`. |
| `new_turn` | No turn was running, or none could take it, so shed sent it as a prompt, once, after any move it waited for. Its `turn` event follows. |
| `failed` | It was not delivered, as far as shed knows; `reason` says why. shed does not send it again. |

Every steered message a bridge has read gets one `steer` event. A plain prompt gets its `turn` event, or a `failed` one
without an `id` when shed took it and could not deliver it, as when the [move to another account](../accounts/choice.md)
that carried it failed or the lane ended first. When a turn ends while the agent has not yet said
whether it took a message, shed holds that end back until the answer comes, for up to 30 s, so the transcript has the
message on the right side of the reply. An agent that stops before it answers makes the message `failed`. So does a
turn that fails first, such as one shed ends because the agent went silent, and so does an agent that starts a turn of
its own with the message, which shed asks it not to do and does not follow. Messages that become new
turns keep the order they were sent in, also when a cancel had to restart the agent.

`shed read` shows a joined message as `>> text` inside its turn, and a failed one with its reason. `--draft-wait` and
attachments work as for any send. A review or a compact in Codex takes no message, so one sent then is `new_turn`: a
prompt Codex starts after it.
