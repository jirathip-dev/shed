# A manual install

Download the asset for the machine from the release you want, check it, and put it in place:

```sh
t=v<x.y.z>; a=shed-aarch64-apple-darwin   # a release's other assets are named the same way
for f in "$a" SHA256SUMS SHA256SUMS.sig; do
  curl -fLO "https://github.com/jirathip-dev/shed/releases/download/$t/$f"
done
curl -fLo allowed_signers https://github.com/jirathip-dev/shed/raw/main/release/allowed_signers
ssh-keygen -Y verify -f allowed_signers -I shed-release -n shed-release -s SHA256SUMS.sig < SHA256SUMS
grep " $a\$" SHA256SUMS | shasum -a 256 -c -
chmod 755 "$a" && "./$a" --version && mv "$a" ~/.local/bin/shed
```

This signed install is the recommended one (`cargo install --locked shed-cli` also works, built from crates.io's source with
no signature check: [crates.md](crates.md)). Once the binary is in place, `shed install` adds the job that keeps it on
the newest signed `v<semver>` release of the `[update] source` channel (by default the GitHub feed `https://github.com/jirathip-dev/shed/releases`), and handing serve over keeps the terminals running ([self-update.md](../self-update.md)).

A machine link runs `ssh <target> …` through the remote's non-login shell, which may not have `~/.local/bin` on
its `PATH`. The link runs `shed` from that `PATH` when it is there, else `~/.local/bin/shed`; with neither, the dial
fails with `shed: not on the non-login ssh PATH nor at ~/.local/bin/shed`.
