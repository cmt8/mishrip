# D-822 A fresh set of moved cards

See [ChangeZone](../forge/effects.md#1-changezone--5398-cards-6777-lines--changezoneeffect),
[end-step actions](d118-riders.md) and
[CR 400.7j, 603.7c, 608.2d, 712.11a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- A spell or ability can keep track of the object a card
  becomes in a public zone after an earlier part of the same
  instruction moved it. A permanent returned transformed
  enters with its back face up. If the exiled object is no
  longer there, nothing returns.
- The controller may choose no card when putting a creature
  from their hand onto the battlefield is optional. An
  instruction referring to that creature affects only the one
  actually put there. A delayed sacrifice follows that specific
  object even after other activations of the same ability.
  It loses track of it on a later zone change.
- Forge clears older remembered cards for some zone changes.
  A first instruction with empty memory has none to clear.
  A last return followed solely by unconditional cleanup has
  no later reader. Keep the selected cards for the move itself.
