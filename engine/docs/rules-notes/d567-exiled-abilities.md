# D-567 — Gaining activated abilities of linked cards in exile

See [linked exile](d360-linked-exile.md), [graveyard links](d409-linked-graveyard-colors.md),
[activated ability grants](d422-gain-activated.md), and
[CR 607.1–3, 607.5, 613.1f, 613.8](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* A printed exile instruction can link one or more face-up cards
  with its exact source. Track the new object only after a move
  to exile, including moves by copies of the same ability.
  If the move is replaced or the target leaves early, no link
  is made. Another instruction moving a card out of exile or a
  source changing zones ends the grant.
* Apply the grant at layer six. Read the current activated abilities
  of linked cards meeting the card filter. Keep costs, timing, zone
  restrictions and activation limits. Other abilities are excluded.
  An ability already activated remains on the stack.
* Evaluate recipients again after a change to control, types or
  counters. A change of control does not sever the link.

Forge StaticAbilityContinuous copies activated abilities and preserves
their original identities for restrictions. GainsAbilitiesOfZones and
ExiledWithSource constrain the supplying cards.
