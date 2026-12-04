# Releases (#160)

shed ships as the release pipeline's signed builds, the way drover does (drover's releases doc), so no host has to
build it from source with `cargo install`. One topic a file:

- [pipeline.md](pipeline.md): the release pipeline, its tags, signing and failures
- [by-hand.md](by-hand.md): publishing a main sha by hand
- [secrets.md](secrets.md): the signing secrets
- [client.md](client.md): client releases, the `client-v*` tags
- [install.md](install.md): a manual install
