wire: models.ls
params: ModelsParams
result: Vec<SeenModels>
script: read

The models each ACP agent last reported on each account, kept in the state folder with no session running: per agent and account, in that order, the `[id, name]` pairs in the agent's order as `session.models` gave them, when (`seen`, unix ms) and `age_secs`; `agent` and `account` filter them.
Each `session` event of an ACP lane that carries models replaces its agent and account's row (a lane on no account counts as `default`); a stream lane's models are its record's and are not kept.
Once a day `shed serve` starts each installed ACP agent on each ready account whose row is missing or 24 h old or more in a scratch folder, keeps the models it reports, and closes it without a prompt; a failed start keeps the old row and is tried on the next day's pass. `probe = false` under `[models]` in the config file turns it off.
