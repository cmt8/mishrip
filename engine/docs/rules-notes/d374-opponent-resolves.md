# D-374 — Choose an opponent during resolution

See [CR 608.2b–d](608-resolution.md), [CR 613.1b](613-layers.md),
and [CR 109.5, 115.10, 400.7, 611.2a–c, 800.4a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- An instruction referring to an opponent without the word “target”
  makes its choice on resolution. Offer the ability's controller only
  opponents still in the game. Hexproof does not restrict those choices.
  Earlier instructions finish first. If all targets became illegal, none
  of the instructions resolve. An impossible choice does nothing.
- A chosen opponent gaining control of the source creates a continuous
  control effect in layer 2 without a duration. It applies to the same
  battlefield object, even if its controller has changed, and does not
  untap it, transfer ownership, remove counters, or affect a later return.
  Use the existing control-change model and timestamp order.
- If that opponent is instructed to return a card from their graveyard
  to their hand, they make the mandatory selection among their cards
  only. An opponent with no cards there is still a legal choice.
- Keep the choice local to these closed chains. There is no general
  value of ChosenPlayer for later unrelated instructions.
