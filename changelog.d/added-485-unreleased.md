- `account.*`, `agents` and `agents.match` take `machine`: the call runs on that linked machine against its
  own accounts and records (`shed account … --on <machine>`, `shed agents --on <machine>`). A token or browser
  login there keeps the credential on that machine; nothing about the account is copied to the caller.
