- A lane whose move to another account fails while it stopped a turn is `error` with the reason as its note; it stayed
  `working` with no turn open. A restart or a move also drops an approval still waiting, so the lane no longer waits for
  one whose agent is gone (#943).
