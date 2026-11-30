# Releases (#160)

shed ships as CI's signed release builds, the way drover does (drover's `docs/releases.md`), so no host has to
build it from source with `cargo install`. One topic a file:

- [workflow.md](workflow.md): the release workflow, its tags, signing and failures
- [main-runs.md](main-runs.md): finding a main release run
- [by-hand.md](by-hand.md): publishing a main sha by hand
- [secrets.md](secrets.md): the signing secrets
- [client.md](client.md): client releases, the `client-v*` tags
- [install.md](install.md): a manual install
