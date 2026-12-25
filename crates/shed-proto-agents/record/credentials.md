type: Option<shed_proto_accounts::CredentialsRecord>

the drift check: the credentials `file` in the config folder, the `default_dir` under the home folder, the keychain `service` for `default` and the `folder_hash` digits of the folder path's sha256 a named folder's service ends in, the `keychain` command that prints an item (`{service}`) and the exit status it gives when the item is `missing`. Without it, no drift check; see [Drift](../accounts/drift.md)
