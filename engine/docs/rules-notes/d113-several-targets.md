# One instruction, several targets: "return two target creature cards", "up to two target creatures can't block" (D-113 part 3)

Comprehensive Rules effective 2026-11-06 (`docs/rules/MagicCompRules.txt`), quoted. Tests:
`crates/harness/tests/forge_several_targets.rs`.

> **115.3.** The same target can’t be chosen multiple times for any one instance of the word
> “target” on a spell or ability. …

> **608.2b** If the spell or ability specifies targets, it checks whether the targets are still
> legal. A target that’s no longer in the zone it was in when it was targeted is illegal. …
> If all its targets, for every instance of the word “target,” are now illegal, the spell or
> ability doesn’t resolve. … Otherwise, the spell or ability will resolve normally. Illegal
> targets, if any, won’t be affected by parts of a resolving spell’s effect for which they’re
> illegal. … If the spell or ability creates any continuous effects that affect game rules
> (see rule 613.11), those effects don’t apply to illegal targets. …

> **401.4.** If an effect puts two or more cards in a specific position in a library at the
> same time, the owner of those cards may arrange them in any order. That library’s owner
> doesn’t reveal the order in which the cards go into the library.

> **608.2c** The controller of the spell or ability follows its instructions in the order
> written. …

Reading:
- "Return two target creature cards from your graveyard to the battlefield tapped": one
  instruction done to each target, at once — the cards enter the battlefield together (one
  event; abilities that trigger on their entering see both). Each target is judged on its own
  as the spell resolves (608.2b): one that left the graveyard is not returned, the other is.
- "Sacrifice a creature. If you do, return the chosen cards": the condition is whether the
  sacrifice happened, counted once, before the cards move; with no creature sacrificed, none
  returns.
- "Up to two target creatures can't block this turn": a rule about each target creature that
  holds for the turn (611.2, 613.11) — it doesn't apply to a target that is illegal as the
  spell resolves.
- Putting several targets into a particular place in a library ("on top of their owners'
  libraries") lets each owner arrange them (401.4): not asked here, so not built.
