# D-842 Token recipients and events on the opponent's turn

See [CR 111.2, 111.12, 608.2b,h, 707.2–3](d229-copy-departed.md),
[card names (CR 201.1–3)](d462-named-filters.md),
[life gain (CR 119.9)](d151-exalted-first-life.md) and
[drawing cards (CR 121.1–2, 603.2–4)](d455-opponent-draws.md).

* An entry trigger may target the opponent who will create a token
  copy of its source. Use the source's current copiable values or
  those from when it left. The recipient creates and owns the token.
  Apply token replacements for that player. A created copy was not
  cast. It has the original's abilities but no cast history.
* Each completed draw or positive life gain is a separate occurrence.
  Check the event player, their turn, and their current control of a
  permanent with the specified type and name at that moment. Having
  more than one qualifying permanent still satisfies just one test.
  Use the amount actually gained, including replacements.
* This player filter is part of the triggering event. Once triggered,
  it does not recheck control on resolution. A later event caused by
  the triggered ability is checked independently against the active
  player. In Forge this is ValidPlayer, not an intervening condition.
