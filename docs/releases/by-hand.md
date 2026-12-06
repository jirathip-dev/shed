# Publishing a sha by hand (#356)

```sh
orch pipeline start shed release --sha <sha>
```

This queues a release run at that sha: it builds, signs, waits for the owner's run card and publishes, as a merge
would have done. `orch pipeline rerun shed <run>` retries a failed run.
