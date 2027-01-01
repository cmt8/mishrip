# D-845 Returning one target from each opponent's graveyard

See [CR 115.3, 603.3d, 608.2b](d552-opponent-targets.md),
[CR 603.5, 608.2d](d455-opponent-draws.md) and
[controlled returns](d844-total-value.md).

* Choose up to one creature card from each opponent's graveyard
  when putting the trigger on the stack. The target is a card.
  A player with hexproof can still supply a legal target.
* At resolution, ignore cards that are no longer legal targets.
  The controller may decline any of the remaining returns. Pick
  any subset in a single choice, then move the selected cards
  as a group under the controller's control.
* For Forge's TargetsForEachPlayer combined with OptionalDecider,
  require Oracle's “for each opponent, you may” scope. An optional
  action applying to the group as a whole would be different.
