- `shed self-update` reads a GitHub repo's releases (`https://github.com/<owner>/<repo>/releases`), and shed's own
  GitHub releases are the default source: the old default, the GitLab feed, stops at v0.2.5. A rate-limited or missing
  feed is `unreachable` with its reason. A `source` set in the config file is kept.
