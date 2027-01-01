# D-612 — A state trigger while a permanent has no counters of a kind

Comprehensive Rules effective November 6, 2026.
[CR 603.8](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[CR 603.2–4](603-triggered-abilities.md),
[CR 118.12, 608.2c](608-resolution.md),
[CR 400.7, 701.21](d343-departure-cards.md),
[Forge Always](../forge/triggers-statics-replacements-keywords.md).

- A state trigger can fire even if the permanent never had
  the specified counter. Check the condition when the permanent
  enters, after an instruction resolves and after a cost is paid.
  A later instruction can change the state before priority.
- Suppress repeat detections for the same source and ability
  from the time it triggers until it leaves the stack. If it is
  countered and the condition still holds, trigger again. Another
  permanent, including a new instance of the same card, has a
  separate ability.
- No intervening condition checks the counter count on resolution.
  Putting a counter on the permanent after the trigger fired does
  not cancel it. The player sacrifices the permanent if possible.
  If it left or another player controls it, no token is created.
  A replacement that sends the sacrificed permanent elsewhere
  still permits the follow-up creation.

Invented games in `tests/forge_no_counters.rs`.
