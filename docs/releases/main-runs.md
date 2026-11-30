# Finding a main release run (#356)

GitHub lists every `workflow_run` run under the default branch's head branch and sha (staging), whichever branch it
builds, so `gh run list -w release -b main` is always empty. The run title names the built branch and sha
(`release main <sha>`), and so do the release's notes (`shed main @ <sha>`). #356 was filed because main's release
runs looked missing. They were not: main 7540e74's first green `ci` started a release run that failed on #338's missing
`scripts/fake-link.py`, and the `ci` re-run started a release run with the fixed workflow, which published
`build-7540e74`.
