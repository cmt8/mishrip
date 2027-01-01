# D-718 — Replacing the number of cards milled

Read [CR 701.17](d375-milled-return.md),
[CR 614.5, 616.1](614-616-replacement-prevention.md),
[optional mills](d286-optional-mill.md), [activation costs](d366-mill-costs.md),
[graveyard order](d741-graveyard-choices.md) and
[damage prevention](d269-prevention-actions.md).

* A mill instruction concerns the player milling. For a positive
  number, that player orders replacements applying to the number
  first. Adding cards and multiplying can have different results in
  different orders. Apply each effect once.
* On a choice or a cost, check that the original number can be
  milled. Finish the modified instruction as far as possible.
  A zero count remains zero. Dredge checks the printed threshold.
  Changing the number milled does not change that threshold.
* Apply ordinary zone-change replacements to the resulting cards.
  Cards going elsewhere are still cards milled this way. Only
  actual arrivals in one graveyard are ordered together.
* The instruction must actually mill. Surveilling, looking at cards
  before moving some into a graveyard and exiling the top cards of
  a library cannot use these replacements.

Forge GameAction.mill calls Player.mill for each affected player.
Player.mill applies Mill replacements to Number before taking cards
from the library. The ordinary move checks still follow.
