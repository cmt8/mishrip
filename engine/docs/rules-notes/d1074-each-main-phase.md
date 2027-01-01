# D-1074 Trigger at the beginning of each main phase

See [CR 505.1 and 603.2](d608-main-phase-mana.md),
[CR 607.2f and 614.12](d485-entry-words.md)
and [Forge trigger syntax](../forge/triggers-statics-replacements-keywords.md).

An ability watching each main phase can trigger more than once
in a turn. Apply the player restriction to each phase. A permanent
entering during a main phase has missed that phase's beginning.
A word chosen as it entered determines which printed ability it
has when a later phase begins.

A phase trigger that produces mana uses the stack. It does not
meet the event requirement for triggered mana abilities in CR
605.1b. The unused mana empties normally as the phase ends.
