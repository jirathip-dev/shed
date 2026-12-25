- `shed account ls` says how old each row is, for every provider: a `CHECKED` column with the age of the last completed
  check, no usage window whose reset has passed, and a session's login error with its time and age. A balance probe that
  does not answer no longer counts as a check (#930).
- An account whose keychain item and credentials file differ reads `signed_in`, with a note about the file, while a usage
  reading shows its login works; it was `drifted`, out of use, and told to log in again. It still reads `drifted` when
  the login is not shown to work, and a `shed account login` that wrote only the file still fails (#930).
