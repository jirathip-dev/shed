- Start-phase events: a `phase` event (`spawned`, `ready`, `prompted`, `first_token`, each with `at_ms`) as a
  session starts and as each turn starts, from what the driver observes, on ACP and stream terminals (a PTY's
  spawn stays its `started` event). None is guessed from elapsed time.
