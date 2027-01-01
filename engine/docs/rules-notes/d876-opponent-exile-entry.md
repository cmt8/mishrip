# D-876 Exile from each opponent and the owner of an entering permanent

See [CR 108.3, 110.2, 202.3, 400.7, 406.3, 603.2c, 603.6a,
608.2h, 609.3, 609.4b and 611.2c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[entry mana value](d584-entry-cause.md) and
[exile spending](d837-exile-color.md).

- Exiling the top card of each opponent's library is one instruction.
  There is no selection or ordering when a library can supply at most
  one card and the effect must take it. Empty libraries contribute
  no cards. The cards appear in exile face up without a prior look.
- Apply play or cast permissions and any spending rule to exactly
  those cards that reached exile. Respect the stated duration.
  A cast-only permission cannot play lands.
- When a nonland permanent enters under your control, compare its
  actual owner to the controller of the triggered ability. Record
  the owner at entry separately from subsequent changes of control.
  When the trigger resolves, use the entrant's current mana value or
  its last known information if gone. Its owner loses that much life
  if still in the game.
