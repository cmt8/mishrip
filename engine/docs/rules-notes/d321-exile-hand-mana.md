# D-321 — Exiling the source card from hand for mana

[CR 601.2, 602.2a–b, 605.1a, 605.3](601-casting-602-activating-605-mana.md),
[CR 400.7 and 701.20a](400-hidden-information.md),
[abilities in other zones](402-305-401.5-rules-about-players.md).

- An ability requiring exile of this card from hand works in hand.
  Its owner can activate it with priority or during a mana payment.
  It has no target and can add mana, so it resolves immediately without
  using the stack. The choice of whether to activate it is private up
  to activation. Reveal the card as it is announced (602.2a), pay by
  exiling it face up, and add its mana. No tap occurs.
- A spell leaves hand before its controller activates mana abilities.
  A proposal cannot fund itself with the card being cast. Discarding
  the source for another ability also reserves that card. For a chosen
  discard or exile cost, the activations used must leave enough
  eligible cards in hand for step 601.2h. Evaluate reservations for
  individual objects, even for several cards with the same name.
- A mana ability is still subject to applicable activation prohibitions.
  A restriction to permanent abilities does not extend to a card in
  hand. No public object or action appears before activation.

See [invented games](../../crates/harness/tests/forge_hand_mana.rs).
