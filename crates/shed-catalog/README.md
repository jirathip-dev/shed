# shed-catalog

The agent records shed knows: each agent's login, models, efforts and how it starts, built in, with a layer from the
host's files and an app's own rows over them.

```toml
shed-catalog = "0.2"
```

`Catalog::built_in()` gives the records shed ships; `over(agent, toml)` lays a row over one, and `by_agent(id)`
reads the result.

Licensed under MIT or Apache-2.0, at your option.
