# D-2300. Life per permanent

[CR 101.4, 101.4b, 118.11–12, 119.4, 119.8, 608.2e–f, 609.3, 701.21](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Avacyn Restored FAQ, Killing Wave](https://www.mtgsalvation.com/forums/magic-fundamentals/magic-rulings/magic-rulings-archives/faq-guidelines/314394-avacyn-restored-faq-rules-update-bulletin).

* Each player, active player first, chooses which of their matching permanents
  to pay for. A later chooser sees earlier choices. Count the current controller
  and current types. Even a permanent that cannot be sacrificed allows payment.
* A player can pay for as few or as many as their life total permits. Include
  an exact payment. A prohibition on losing life prevents positive payments.
  Even at X equal to zero a player may decline for any subset.
* After the last answer, pay the chosen total for each player and sacrifice
  the unpaid permanents in one simultaneous batch. The price is paid even
  if its loss is modified. Apply sacrifice prohibitions and replacements
  to the same battlefield. Check state-based actions after resolution.

Forge's paired player loops use a remembered selection, then a single cost
per player equal to X times the number retained. Verify all three filters,
the matching count and both cleanup operations before joining the two loops.
