- An expired login is noticed for every provider, not only Claude: ACP's login-required error ends the turn, or a session
  that cannot start or load, with an `auth:` note and marks the account signed out, so `auto` stops picking it. That
  includes an account that is only a key, which a later balance reading brings back. The Codex, Gemini and OpenCode
  records also know the text those agents gave for a refused login or key, in the new `auth_errors`: it counts only in
  an error, never in a reply that quotes it. An MCP server's login error no longer marks a Claude account (#933).
