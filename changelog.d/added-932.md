- A session now shows `model_used`, the exact model id of the agent's latest reply, beside `model`, the one that was
  picked. It is in the `session` event, `shed get` and `shed ls --json`, changes when another model answers, and is
  absent while it is not known: it is never filled in from the picked model. Claude says it, on ACP and on the stream
  driver; Codex, Gemini, Antigravity, Copilot 365, OpenCode and Pi do not, so they leave it out. A provider record adds
  an agent with a `[model_used]` table (#932).
