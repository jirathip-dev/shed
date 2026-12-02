- Two machines that link each other no longer loop: a link is served one hop only, so its events and `ls` hold
  only the other server's own terminals, and names never grow (`a/b/a/...`) nor links flap.
