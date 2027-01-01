# D-197 — Discover

Rules effective November 6, 2026. See [CR 701.57a–c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[The Lost Caverns of Ixalan release notes, Discover](https://magic.wizards.com/en/news/feature/the-lost-caverns-of-ixalan-release-notes),
[cascade and casting checks](d171-cascade.md), [resolution](608-resolution.md),
[trigger timing](603-triggered-abilities.md), [Forge Discover](../forge/effects.md)
and [Forge's Discover trigger](../forge/triggers-statics-replacements-keywords.md).
Invented games in `crates/harness/tests/forge_discover.rs`.

> 701.57b A player has “discovered” after the process […]

> 709.4. In every zone except the stack, the characteristics of a split card are those of its two halves combined.

> 716.3a When casting an adventurer card as an Adventure, only the alternative characteristics are evaluated to see if it can be cast.

- CR 701.57a, 202.3e. Evaluate N on reaching the instruction. Exile
  the top cards one by one, stopping at the first nonland card with
  mana value at most N. N can be zero. Test the card in exile.
- CR 601.3e, 608.2g, 701.57a. Offer a free cast only for a spell
  whose own mana value is also at most N, accounting for the chosen
  face, X and additional costs. The player can decline. A matching
  card that wasn't cast goes to hand even if casting it was impossible.
  This is a move, not a draw. Return the remaining exiled cards to the
  library bottom in random order. With no match all exiled cards return.
- CR 701.57b–c, 603.2, 603.3. A discovery happens once at completion
  even for an empty library. Its amount is the N used by the
  instruction. Triggers from it and from casting the spell wait until
  resolution finishes. A reference to the discovered card is distinct
  from the discovery event or its amount.
