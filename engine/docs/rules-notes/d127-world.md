# D-127 — the world rule

[Magic Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
205.4f, 704.5k and 613.7m. Tests in `crates/harness/tests/forge_world.rs`.

> 704.5k … In the event of a tie for the shortest amount of time, all are put into their owners’ graveyards. …

Check all permanents with the world supertype, regardless of name, controller or
card type (205.4f). With at least two, only the permanent that most recently
acquired that supertype stays on the battlefield. Put each other one into its
owner's graveyard. If the newest are tied, even older worlds go too. No player
chooses. The tie concerns time with the supertype. The ordering of simultaneous
entries for layer timestamps (613.7m) cannot break that tie.

From [state-based actions](704-sba.md):

> 704.4. Unlike triggered abilities, state-based actions pay no attention to what happens during the resolution of a spell or ability.

> 704.7. If multiple state-based actions would have the same result at the same time, a single replacement effect will replace all of them.

> 701.8b … If a permanent is put into its owner’s graveyard for any other reason, it hasn’t been “destroyed.”

Check before priority (704.3). Include all the moves in the usual simultaneous
event, with last known information from before it (704.8), replacement effects
and leave triggers. The world rule by itself can put an indestructible permanent
into a graveyard. It doesn't instruct anyone to sacrifice it.

From [copying](707-copies.md) and [phasing](d108-phasing.md):

> 707.2. When copying an object, the copy acquires the copiable values of the original object’s characteristics … The copiable values are the values derived from the text printed on the object (that text being name, mana cost, color indicator, card type, subtype, supertype, rules text, power, toughness, loyalty, and/or defense), as modified by other copy effects, …

> 702.26b … Except for rules and effects that specifically mention phased-out permanents, a phased-out permanent is treated as though it does not exist. …

> 702.26d The phasing event doesn’t actually cause a permanent to change zones or control, even though it’s treated as though it’s not on the battlefield and not under its controller’s control while it’s phased out. …

A copy can acquire world on entry or later. Copying a world doesn't copy how
long it has been one. Retain the time if it already had world, including across
a face change or new layer timestamp. Losing world and later regaining it starts
a new interval. A zone change creates a new object. A phased-out world is ignored
by the check but its history is intact when it phases in.

When two rules send the same permanent to a graveyard, apply a replacement
that covers both just once (704.7). A [regeneration shield](701-regenerate.md)
can replace the lethal damage destruction (701.19a, 704.5g). It cannot replace
an independent move required by the world rule.
