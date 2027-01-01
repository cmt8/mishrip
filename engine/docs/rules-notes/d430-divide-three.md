# D-430 — Assigning cards from a single private look

See [libraries](701-search-scry-surveil-library.md), [resolution](608-resolution.md),
[referring to moved cards](608.2c-400.7j-those-cards.md) and the
[March 20 ruling on a short library](https://www.mtg.wtf/card/spg/43/Expressive-Iteration).
Rules effective November 6, 2026.

* CR 701.20e, 401.4. Only the player instructed to look sees the
  cards. Others see the number looked at, then any cards that move
  to public zones. Picking destinations for cards is a private
  decision, even for a card remaining on top or going to the bottom.
* CR 608.2c–d and 609.3. Look once, then assign one distinct card
  to each destination in sequence. With fewer than three, use only
  the first destinations. In particular, if only two cards were
  seen and the second goes to the bottom, that card can't also be
  used to satisfy the instruction to exile a third.
* CR 400.7, 406.3, 611.2a. The play permission applies only to the
  object moved to exile, through this turn. Usual timing and costs
  still apply.
* CR 701.24. When told to put any number of lands onto the
  battlefield tapped and shuffle, keep unselected cards in the
  library without a separate reordering decision. Shuffle even
  when no card was chosen.

Forge DigEffect.java suppresses the ordering prompt with SkipReorder
and suppresses another private look with NoLooking. For the sequence
of three falling look counts, retain the original set rather than
reading the top of the changed library again. Other unrecognized
uses of these flags stay blocked.
