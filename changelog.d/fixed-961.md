- A finished reply that quotes a usage limit message, such as a review of code about limits, stays a normal reply.
  Before, the lane became `rate-limited`, its account was marked at its limit and the turn ran again on another. A
  limit message counts in a reply only at the start of its last line; one at any depth of an error's data, or a code
  of the record's new `limit_errors` (Codex's `usageLimitExceeded`), counts too, with the first reset time still ahead
  that shed can read; text that is no time is not told, and a past reset no longer frees the account at once. An error
  that says the login is required, or whose message holds a login line of the record, stays a login error, whatever
  its data holds; a login line deep in the data marks no account. Protocol 14: `agents` records carry `limit_errors`,
  left out for an older client (#961).
