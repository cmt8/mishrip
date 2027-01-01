# D-184 — Discarding cards at random as a cost

[Comprehensive Rules, effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [discarding](702-evasion-protection-keywords-701-actions.md),
[optional additional payments](d172-optional-costs.md) and the
[replacement pipeline](614-616-replacement-prevention.md).

- CR 118.3, 601.2a, 601.2h, 602.2b. To pay a cost a player must
  have all required resources. The spell being cast has already left
  the hand. Pay costs without random elements or public library moves
  before making a random payment. Activations use the same sequence.
- CR 701.9a–c. A discard normally moves the card from its owner's
  hand to that player's graveyard. A random discard specifies how to
  select the cards. Choose distinct cards without replacement using
  the game's recorded random number stream. Zone changes can be
  replaced and can trigger abilities.
- CR 601.2i, 603.3. Finish payments before the spell becomes cast.
  A trigger detected during payment waits until priority is due.

Forge's CostDiscard gives Random a special meaning in place of the
card filter. The player never chooses which eligible cards to discard.
Tests use invented scripts in `crates/harness/tests/forge_random_discard_cost.rs`.
