type: Option<crate::ModelUsed>

where the agent names the model that wrote a reply: the `update` kind (`sessionUpdate`) and the `path` of keys from its `_meta` down to the id, the `subagent` path only a subagent's update has, and the ids to `ignore`, which sign what the agent program writes itself. Without it, a session has no `model_used`; see [The model that answered](model-used.md)
