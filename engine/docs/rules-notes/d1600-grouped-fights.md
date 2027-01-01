# D-1600 Observe one or more fights or newly blocked attackers

See [fight](d133-fight.md), [simultaneous fights](d776-token-fights.md),
[Forge triggers](../forge/triggers-statics-replacements-keywords.md)
and [CR 509.1, 509.3, 603.2c, 611.2a, 701.14 and 802.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
effective 2026-11-06.

- A creature must actually fight. Both participants must still be
  creatures on the battlefield and legal if targeted. Zero power or
  prevention of all damage does not undo a fight. Observe the valid
  pairs together before processing the damage.
- A declaration blocking several attackers gives one event for
  “one or more creatures you control become blocked”. Each defender
  declares separately. A creature entering as a blocker counts only
  for an attacker that was previously unblocked.
- A cost paid as a trigger resolves does not postpone choosing targets.
  Observe explicit wording that a block requirement applies this combat
  even when a power bonus from the same effect lasts the entire turn.

Tests in `crates/harness/tests/forge_grouped_fights.rs`.
