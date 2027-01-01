# D-2818. Compare one creature’s final power and toughness

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[Symmetry Matrix ruling, 2022-10-14](https://mtg.wtf/card/bro/252/Symmetry-Matrix)
and [Master Symmetrist ruling, 2021-04-16](https://www.mtg.wtf/card/stx/138/Master-Symmetrist).

- CR 603.2, 603.6a, 603.10 and 613.4. Compare the entrant's own
  power and toughness immediately after entry. Count entry
  replacements, applicable static abilities and counters. Both
  characteristics must be present. An opponent's creature fails a
  controller restriction even if the two values match.
- CR 508.3a, 603.4 and 702.19a. A qualifying declared attacker
  triggers separately. A predicate on the event has no intervening
  condition to check on resolution. Changing the attacker's stats
  in response does not prevent the trample grant.
- CR 118.12 and 608.2d. For a payment followed by a conditional draw,
  offer the choice on resolution and draw only after paying.
- Limit the comparison to battlefield creature selectors. Reuse
  the existing exclusion for selectors that depend on final stats
  inside continuous effects.
