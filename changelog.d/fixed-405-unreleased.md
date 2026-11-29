- A large `exec` reply over a held link no longer drops the link on a loaded host: a server now builds and
  serializes replies off the threads that keep its timers, so its events heartbeat is not held behind them.
