- A Claude stream session's subagent work now reaches clients: its text, tool calls and plan come through as
  ordinary events with `parent_call` set to the id of the tool call that started the subagent; it never ends
  the turn, counts toward the session's usage or changes its model.
