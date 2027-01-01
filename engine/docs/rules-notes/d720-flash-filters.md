# D-720 — Cards and spells with flash

Read [CR 702.8a and 601.3](d109-cast-and-activation-rules.md),
[CR 701.23](701-search-scry-surveil-library.md) and
[the keyword selector](d353-landwalk.md).

* When a library search offers an instant card or a card with flash,
  include either category. Being an instant alone does not give the
  flash ability. A separate permission to cast a card as though it
  had flash does not put the keyword on that card.
* A restricted search can fail to find. Reveal only the chosen
  card, then move it and shuffle as instructed.
* On a spell-cast trigger inspect the spell when it has been cast.
  A timing permission alone still does not grant the ability.

Forge CardProperty delegates hasKeywordFlash directly to hasKeyword
on the relevant card.

CR 400.7 and 601.2a make a battlefield observer distinct from
the spell that triggers it. A permission to cast spells identified
by their abilities still excludes playing a land (CR 305.9).
