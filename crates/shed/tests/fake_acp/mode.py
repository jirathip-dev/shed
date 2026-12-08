"""`mode <id>`: the agent switches itself to mode <id> (a current_mode_update), then replies "mode <id>"."""


def run(agent, text):
    mode = text.split(" ", 1)[1]
    agent.MODE = mode
    agent.update({"sessionUpdate": "current_mode_update", "currentModeId": mode})
    agent.update({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": f"mode {mode}"}})
    return "end_turn"
