- An account marked signed out is checked again by itself, for every provider and with no session on it, so a working
  login comes back into use: a minute after a session's login error, backing off to half an hour, and every half hour
  when the status command says signed out. Where the record has a usage probe, only a usage reading ends a session's
  login error. A check that a later one overtook no longer writes its old answer back.
