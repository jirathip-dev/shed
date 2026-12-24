type: Option<shed_proto_accounts::RemoteLogin>

the login finished on another device: its `command` (the record's `login` when unset), the text the sign-in `link` starts with, the `code` text on the line above a one-time code the link's page asks for, and the `answer`: `paste` (typed into the login), `callback` (a localhost address, fetched on the host) or `none` (the login finishes by itself). See [Remote login](../accounts/remote-login.md)
