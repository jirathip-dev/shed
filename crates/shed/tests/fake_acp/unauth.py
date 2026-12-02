"""The `Authentication required` error an ACP adapter answers a prompt with once its login is gone."""


def run(agent, text):
    return {"error": {"code": -32000, "message": "Authentication required"}}
