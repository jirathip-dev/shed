wire: upload
params: UploadParams
result: Upload
on: name
input: yes
script: guarded

Save a file for a terminal's prompts, one chunk a call: a `file` starts a new upload in the terminal's own folder, named `<n>-<file>`; a `handle` continues it at `offset`, which must be the bytes saved so far. A file past the server's `$SHED_UPLOAD_MAX` (`200M`, `4G`; default `1G`) is `LIMIT` and deleted. `send`'s `attachments` names it by `handle`; `rm` deletes the folder.
