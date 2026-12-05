- shed-proto and shed-client are published to crates.io (`shed-client = "0.1"`) with their own SemVer versions,
  apart from the wire `PROTOCOL`. `shed_client::check_protocol` is the one protocol check a client reads, and the
  compatibility window is in shed-client's README.
