- When a program exits, shed ends the processes it left behind (SIGTERM, SIGKILL 2 s later) and its child
  terminals that do not outlive it. A finished terminal keeps its name until it is removed, expires 24 h after
  it is `gone`, or a `run --replace` takes it over. `machine.stats` counts terminals by flow state (#718).
