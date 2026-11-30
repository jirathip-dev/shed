# Publishing a main sha by hand (#356)

```sh
gh workflow run release.yml -R jirathip-dev/shed -f sha=<main sha> -f publish=true
```

This builds that sha, publishes its `build-<sha7>` release and pushes its client tag, exactly as a green `ci` on main
would have done. The sha must be a commit on main, and `publish=true` needs a sha. Otherwise the run fails before
building anything. A release that already exists is not replaced: the publish step reports an error. Without
`publish=true` the run is a dry run ([client.md](client.md)).
