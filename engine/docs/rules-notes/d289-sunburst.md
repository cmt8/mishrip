# D-289 — Sunburst on entry

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
702.44a–d, 614.12, 616.1 and 707.5. See
[cast payments](d288-cast-mana.md),
[entry replacements](614-616-replacement-prevention.md)
and [entry characteristics](d158-entry-characteristics.md).

> 702.44d If an object has multiple instances of sunburst, each one works separately.

- Check for this replacement using the prospective object's actual
  abilities (CR 614.12). Copy choices matter. A static effect removing
  all its abilities can prevent sunburst from applying.
- Use the copiable values of the entering object to determine which
  counter to add. Ignore type-changing effects for this question alone.
  A creature gets +1/+1 counters. A noncreature gets charge counters.
- Only a resolving permanent spell with colored mana spent gets any
  counters. The amount per instance is the number of distinct colors
  in that payment. A copy of a spell and a creature returned from
  the graveyard do not qualify.
- Handle the counters in the regular entry pipeline so that other
  replacement effects, including counter doublers, see them.

Invented games in [forge_sunburst.rs](../../crates/harness/tests/forge_sunburst.rs).
