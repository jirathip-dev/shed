- Attachments in a prompt: `upload` saves a file for a terminal in chunks (in its own folder, deleted by `rm`;
  `$SHED_UPLOAD_MAX`, default `1G`), and `send`'s `attachments` names uploads by handle. An ACP agent gets each
  as an `image`, `audio` or embedded `resource` block when it declares support (image and audio up to 5 MB, text
  under 1 MB), else a `resource_link` to the saved file; a PTY terminal gets the paths after the text.
