# D-2404 — Removing X counters from among several permanents

[CR 107.1, 107.3a, 118.3, 122.1, 601.2b–c,g–h, 602.2b, 608.2b, 704.3–5](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[Khans of Tarkir release notes, p. 23](https://media.wizards.com/2026/downloads/KTK_Release_Notes/EN_MTGKTK_RELEASENOTES.pdf#page=23),
[fixed payments](d233-counter-costs.md) and [one holder](d1676-counters-from-one.md).

- Announce a nonnegative X before selecting the activation's target.
  Zero requires no counters. The target can be a permanent that will
  also pay some of the cost, or an unrelated opposing creature.
- For a price naming a counter kind, pool only counters of that kind
  on matching permanents the payer controls. Count each permanent
  once. Retain enough eligible counters through mana production.
  Removing counters can pay across several permanents.
- Allocate exactly X at payment. No opponent gets priority between
  announcement and payment. State-based actions after activation
  can remove a permanent that lost counters. If the target becomes
  illegal, the counters remain paid.
