# Scripting: `shed script`

`shed script` sends a short program in shed's JavaScript subset to the server, which runs it beside the
terminals: many dependent calls and a filter become one round trip, and only what the program returns comes
back.

```console
$ shed script -f blocked.js            # the program's logs, then what it returned
$ shed script - < start.js             # the program on stdin
$ shed --on box script -f errors.js    # on another machine's server
$ shed script --check -f blocked.js    # parse and compile only: nothing runs, no call is made
$ shed script -f long.js --timeout 300 # the deadline: 60 s unless raised, at most 600
```

```js
const terms = await shed.ls({})
const blocked = terms.filter((t) => t.reported?.state === 'blocked')
return Promise.all(blocked.map(async (t) => {
  const { text } = await shed.read({ name: t.name, lines: 5 })
  return { name: t.name, last: text.split('\n') }
}))
```

- A program is the body of an async function; `shed.<method>(params)` calls any protocol method by its wire
  name ([protocol.md](protocol.md)); `console.log` lines come back as logs.
- Reads (`ls`, `get`, `read`, `wait`, …) always run. A call that acts (`run`, `send`, `kill`, `exec`, …) is first
  asked of the guard command named in the server's `[script]` config, and is refused when there is none.
  `--role R` tells the guard the caller's role.
- An error prints its name, line and column and exits 1.

The language, limits and worked examples are in [skill/script/SKILL.md](../skill/script/SKILL.md), the method
list in [skill/script/methods.md](../skill/script/methods.md), and the design in
[architecture/script/](architecture/script/README.md).
