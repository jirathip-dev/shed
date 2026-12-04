# The release pipeline (#600)

`.drover/pipelines/release.toml` is a drover pipeline: each merge into staging or main queues one run at the new
head, its steps run on our hosts, and `drover pipeline show shed <run>` has each step's log. It replaced the GitHub
`release.yml` workflow when the repo moved to drover's local forge.

| step | host | what |
|---|---|---|
| `build-macos` | the fleet's (the Mac), heavy slot | `cargo build --release --locked -p shed`, copied to `dist/shed-aarch64-apple-darwin`; its `--version` must name the run's sha7. Keeps `dist/shed-fake-link.py` (#308). |
| `sign-macos` | the same checkout | `scripts/release-sign.sh` with the five [secrets](secrets.md); keeps the binary only when every check passed. |
| `build-linux` | tagged `linux` | optional: no host has that tag, so it is skipped and the release ships without `shed-x86_64-unknown-linux-gnu`. |
| `publish` | approve | waits for the owner's run card, then on a main sha makes the [client tag](client.md). |

When the run ends green, drover publishes every file a step kept under `dist/` with its `SHA256SUMS` into the forge's
releases folder and tags the sha in the bare repo; the mirror push carries the tags.

| | main | staging |
|---|---|---|
| tag | `build-<sha7>` | `build-staging-<sha7>` |
| kind | kept for good | removed after 14 days, tag included |

`shed` is the only binary: the server is `shed serve`. `shed --version` prints `<version> (<sha7>)`, the commit it was
built from, so an installer can check it too.

The macOS binary is signed with the owner's Developer ID Application certificate (hardened runtime, secure timestamp,
identifier `shed`) and notarized with an App Store Connect API key by `scripts/release-sign.sh` (drover's script with
the identifier changed). It then checks the binary with `codesign -dv`, `codesign -v -R=notarized --check-notarization`
and `spctl -a -vv -t install`. A bare binary cannot carry a stapled ticket, so the notarization is recorded with Apple
and checked online. Only the signed binary is published.

A failed required step publishes nothing and never turns the branch red: drover logs `release-failed` with the step
and its log's tail. `drover pipeline rerun shed <run>` tries again.
