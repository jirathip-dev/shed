# Secrets

The `sign-macos` steps and the tag pipeline's `sign-sums` step get these as step secrets; the owner enters each with
the orchestrator's secret request. `release.yml` on the GitHub mirror ([github.md](github.md)) reads the same six
names as the mirror's Actions secrets. The five Apple ones are the same certificate and key as the orchestrator's:

| Name | What |
|---|---|
| `MACOS_CERT_P12` | the Developer ID Application certificate and key, a base64 `.p12` |
| `MACOS_CERT_PASSWORD` | that file's password |
| `ASC_API_KEY_P8` | the App Store Connect API key, a base64 `.p8` |
| `ASC_API_KEY_ID` | its key id |
| `ASC_API_ISSUER_ID` | its issuer id |
| `SHED_RELEASE_KEY` | the `sign-sums` step's release signing key (#637): base64 of the OpenSSH ed25519 private key whose public half is in `release/allowed_signers` ([pipeline](pipeline.md#the-signing-key)) |
