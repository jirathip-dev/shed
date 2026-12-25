# Questions from an agent

An agent can stop and ask a person something: a form with one choice, several choices or free text (ACP's
`elicitation/create`, `mode: form`). A lane started with `--questions` (the `run` method's `questions`) tells its
agent that it may, and hands each form to the clients.

```sh
shed run --acp claude-acp --name fix --questions
shed wait fix --until blocked --kind question
shed answer fix                                   # the open forms: each field's id, kind and options
shed answer fix color=blue tags=a tags=b note="as before"   # a field's value; repeat it for several choices
shed answer fix --request q2 color=blue           # one of several open forms, by its id
shed answer fix --content answers.json            # the values as a JSON object, `-` for stdin
shed answer fix --decline                         # no answer; --cancel: the person closed the form
```

Without `--questions` nothing is declared and a form is refused with "method not found", as before: the agent
asks in its reply, or not at all. Ask for it only when somebody can answer, since an open form holds the turn
until it is answered, `shed cancel` or `shed kill`. Neither the idle timeout nor hibernation ends it. `--resume`
needs the flag again. A lane with it always speaks ACP, never the [stream driver](stream-driver.md).

While a form is open the lane is `blocked`, kind `question`, with the message's first line as its note. A client
gets:

- the `question` event: `id` (`q1`, `q2`, … in this lane), `message`, `tool_call` when the agent named one, and
  the `fields` in the agent's order. The form, each field and each option may also have a `description`, the
  agent's longer text for it, to show beside its `title`;
- `session.questions`, every form still open, for a client that connects later, and `session.takes_questions`,
  which is absent on a lane that takes none or whose server is older;
- the `question_closed` event: the `outcome` is `accept`, `decline`, `cancel`, or `withdrawn` when the agent took
  the form back, or its turn, its process or the lane ended first. `fields` names the answered fields.

A sent prompt, a new approval or an account limit does not end `blocked`: the open form does, once it closes.
A restart (`acp.set`) or a move to another account ends the agent that asked, so it withdraws the form and any
approval still waiting: the lane is then `done`, or `working` when the move stopped a turn that goes on.

The lane runs on while `shed serve` is down, so a form may open or close then. As the server takes the lane back,
the lane hands it every open form and the `question` and `question_closed` events it may have missed: the list, the
state and the answer checks are right from the first call, and the server emits what it had not seen. A form that
closed just before a restart may give its two events once more, with the same id.

A client answers with the wire method `acp.answer` ([protocol](../protocol.md)), which `shed answer` calls: the
lane's `name`, the form's id as `request`, the `action` (`accept`, `decline` or `cancel`) and, with `accept`, the
`content`.

A field's `kind` is `text`, `number`, `integer`, `boolean`, `choice` (one of its `options`) or `choices` (several).
Any other type keeps the agent's own word as its `kind` and its JSON schema as `schema`: a client can show it as
such, and shed passes its value on unchecked. Every other value is checked before it leaves (required, type,
options, `min` and `max`), and a refused one leaves the form open. `pattern` and `format` are shown, not checked.
A form that cannot be read, and any other mode (`url`), is refused with a reason, which the lane's screen shows
too; the turn goes on.

**An answer can be private.** Its values go to the agent and nowhere else: events, the transcript, the saved
state and error messages hold the ids of the answered fields only. The question itself is kept. What the agent
then writes about the answer is its reply, and is kept like any other. A value given as an argument is in the
shell's history, so give a private one with `--content -`.
