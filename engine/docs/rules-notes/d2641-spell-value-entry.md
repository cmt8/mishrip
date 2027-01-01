# D-2641. Add entry counters from the mana value of a spell

See [CR 202.3e, 603.2, 608.2h, 611.2d, 614.12, 616.1, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Qualify the creature spell at the cast event. Include the
  announced X for each X in its mana cost. A copy put directly on
  the stack was never cast.
- When the cast trigger resolves, compute the variable in the
  entry replacement once, using the spell's current mana value
  minus the stated offset. Ignore a spell no longer on the stack.
  Later loss of the trigger's source cannot change this count.
- Apply the ordinary entry replacement to this particular spell
  as it enters. Counter doublers interact normally. A copy of the
  spell has a different identity. A separate continuous grant of
  haste checks the actual counters on the resulting creature.
