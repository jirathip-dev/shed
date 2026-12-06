`shed agents [add|rm|sessions]`, `shed run --acp <agent>`, `shed approve`, `shed cancel`, `shed model`

ACP agents as structured terminals (docs/acp/README.md): `agents add <id>` installs one from the ACP registry, pinned; `run --acp` starts it; `send` prompts it; `approve <t> <option>` answers a permission request; `cancel` ends the turn; `model <t> <id>` switches its model; `agents sessions <id>` lists its saved sessions for `run --resume`.
