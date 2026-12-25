wire: acp.answer
params: AnswerParams
on: name
input: yes
script: guarded

Answer a form an ACP agent put to a person (the `question` event, open in `session.questions`; the lane was started with `run`'s `questions`): `accept` with `content`, each answered field's value by its id, `decline`, or `cancel`. `request` names the form by its id and may be left out while only one is open. An unknown id, a missing required field, a value that does not fit its field, or `content` without `accept` is refused with `INVALID_PARAMS`, and the form stays open. The bridge emits `question_closed` with the `outcome` and the ids of the answered fields; the values go to the agent only, never to an event, the session's transcript or a log.
