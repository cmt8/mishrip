# D-784 — Even mana values on spells and blockers

[CR 601.2, 601.3a and its example](d109-cast-and-activation-rules.md),
[CR 107.3, 202.3, 509.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [announcing X](d546-exact-x-target.md).

* A prohibition on casting spells with even mana values includes
  zero. Consider the proposed face. Discounts, taxes and alternate
  prices do not change its mana value.
* A choice of X can change whether a spell is prohibited. Count
  every X in its mana cost at the announced value. If a choice
  can change the parity, first establish that at least one legal
  value is payable and the mode has enough targets, then offer
  only legal announcements. Casting without paying the mana cost
  fixes an otherwise variable X at zero.
* A restriction on declaring blockers uses the current permanent
  and controller. Off the stack X is zero. Re-evaluate the
  restriction when declaring blockers, including in multiplayer
  where the attacker may belong to a third player.
* Forge CardProperty checks cmcEven against the object's mana
  value. CantBeCast tests the spell, CantBlockBy the blocker.
