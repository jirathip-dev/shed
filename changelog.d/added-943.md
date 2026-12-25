- An agent can ask a person a question, with choices and free text. `shed run --acp <agent> --questions` (`questions`
  of the `run` method, off by default) declares ACP's `elicitation.form`; each form is a `question` event and stays in
  `session.questions` while it is open, the lane is `blocked` with kind `question`, and `shed answer` (`acp.answer`)
  accepts it with values, declines or cancels it, by id when several are open. A `question_closed` event says how it
  ended, also when the agent, its turn or the lane withdrew it. The answered values go to the agent only: events,
  transcripts and logs name the fields. A lane without the flag declares nothing and behaves as before (#943).
