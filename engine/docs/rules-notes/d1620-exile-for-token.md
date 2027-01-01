# D-1620 Reflexive triggers after an exile replacement

See [Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [delayed and reflexive triggers](d106-reflexive-and-lasting-triggers.md).

- CR 614.1a, 614.6 and 616.1. The affected permanent's controller
  applies eligible replacements in order. A different replacement
  that has already sent that permanent to exile prevents this one
  from applying. An exiled creature did not die.
- CR 603.7f and 603.12–12a. The replacement's source and
  controller supply those of the reflexive trigger. Take them
  before any simultaneous move. Queue a trigger once for each
  departure this replacement sends to exile, including a token
  (CR 111.7) or a merged permanent (CR 731.3).
- CR 603.3, 113.7a and 701.7. The trigger waits for normal priority
  handling, works independently of its source once triggered and
  creates its token only on resolution. Token creation goes through
  replacement effects as usual.

Tests in `crates/harness/tests/forge_exile_for_token.rs`.
