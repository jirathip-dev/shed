""""hog [MB]": starts a child holding MB (default 200) of memory for 60 s, then the reply "started it".

The child writes to every page all the time: a busy host compresses idle ones, which takes them out of its RSS."""
import subprocess
import sys


def run(agent, text):
    mb = int(text.split()[1]) if " " in text else 200
    hold = f"""import time
b = bytearray(b'x' * ({mb} << 20))
page = b'y' * len(b[::4096])
end = time.monotonic() + 60
while time.monotonic() < end:
    b[::4096] = page
    time.sleep(0.2)"""
    subprocess.Popen([sys.executable, "-c", hold, "https://user:secret@example.invalid/"],
                     stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
    agent.update({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "started it"}})
    return "end_turn"
