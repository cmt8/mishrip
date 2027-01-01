# D-710 — Parley

Read [CR 605.1a, 605.5a](605-mana-abilities-costs-and-yields.md),
[the Selvala ruling of 2026-08-05](https://www.mtg.wtf/card/ncc/350/Selvala-Explorer-Returned),
[CR 701.20](400-hidden-information.md) and [CR 608.2](608-resolution.md).

* A draw moves a card from a library. Under CR 605.1a an activated
  ability with this instruction uses the stack even if it also
  adds mana. A player may respond to it. Do not activate it during
  mana payment or count the unrevealed cards in a payment plan.
* Reveal one top card from each nonempty library. Count nonland
  cards as revealed. Revealing a card leaves it in its library.
  Apply the stated result before any draw. An empty library
  contributes no card but its owner still has to draw.
* Players draw in APNAP order under CR 121.2c. The draw is a
  separate, replaceable event. No instruction requires that the
  eventual draw be the card just revealed.

Forge chains PeekAndReveal, the reward and Draw. The SVar counts
the remembered nonland cards independently of any replacements
affecting the results.
