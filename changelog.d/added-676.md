- The agent records carry each harness's session know-how as data (protocol 7): `[session]` says where the
  brief goes, how each built-in (web, browser, memory, sub-agents, skills) is switched off, how the personal
  setup is hidden and how the harness is made to ask; `[calls]` says how its tool calls read. An app calls
  `Provider::session` for the options to start a session with and the gaps the harness cannot be told, and
  `Provider::class` to class a tool call. Claude, Codex and Antigravity have both tables; a host file replaces
  either. A client before protocol 7 gets the records without them (docs/acp/session-setup.md).
