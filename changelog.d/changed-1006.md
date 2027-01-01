- For users of the libraries: `shed_proto::BUILD` and `LONG_VERSION` are now the functions `build()` and `long_version()`,
  as only the `shed` binary asks git for its commit. A program that builds on `shed-client` says `unknown` in its hello
  until it calls `shed_client::proto::set_build` (#1006).
- `shed-record-derive` is gone: the plain wire records' codecs are committed code. The CLI's commands are a new crate,
  `shed-commands`; the program is still `shed-cli` (#1006).
