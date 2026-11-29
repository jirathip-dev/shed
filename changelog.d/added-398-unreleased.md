- Agents carry a display name and icon: `shed agents add` keeps the ACP registry entry's `name` and `icon`, a
  provider record's `name` and `icon` keys set or override them (for a local agent the registry does not list),
  and `shed agents` and the `agents` method's `AgentInfo` show the resolved `name` and `icon`. Agents installed
  earlier take the registry's on the next `add`; an old `agents.json` loads as before.
