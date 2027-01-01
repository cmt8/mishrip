# D-810 — A permanent and a card in its controller's graveyard

See [target legality](d563-paired-targets.md), [graveyard ownership](d552-opponent-targets.md),
[simultaneous sacrifices](d176-sacrifice.md), [sacrifice prohibitions](d773-cant-sacrifice.md)
and [CR 115.7, 400.3, 400.7, 601.2c, 602.2b, 608.2, 609.3, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective November 6, 2026).

- Require a legal permanent and a legal graveyard card together.
  The permanent's current controller must own the card. No player
  is targeted. A copied ability choosing new targets must allow
  legal pairs even when both choices need to change.
- At resolution the card must still be in the graveyard of that
  controller. Use the permanent's last controller if it left.
  The permanent's own legality does not depend on the card. If one
  target is illegal the ability resolves without its conditional
  action. If both are illegal the ability fails to resolve.
- If both are legal the player simultaneously sacrifices the
  permanent and returns the card under their control. Check all
  replacements and prohibitions in the ordinary move batch. An
  impossible sacrifice does not bar the return. This instruction
  requires legal targets, not a successful sacrifice.

Forge records two target slots via RememberObjects and ImprintCards.
The branch sums two matching type and controller tests. Validate both
tests and both continuations, including the shared cleanup.
