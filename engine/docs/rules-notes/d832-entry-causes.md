# D-832 Entry causes with more than one alternative

See [CR 603.2c–d](603-triggered-abilities.md), [CR 401.5](402-305-401.5-rules-about-players.md),
and [the Forge trigger reference](../forge/triggers-statics-replacements-keywords.md).

- Check the entering permanent against all alternatives as it
  exists after entry. Keep separate tests on the source of the
  triggered ability and on the permanent that caused it to trigger.
- One static ability adds one occurrence when the cause matches.
  A permanent satisfying both alternatives still causes only one
  extra occurrence. No branch may be discarded when unsupported.
- A top-card play permission checks the card being played.
  Looking at that card privately is independent from the
  permission to play a land or cast a qualifying spell.
