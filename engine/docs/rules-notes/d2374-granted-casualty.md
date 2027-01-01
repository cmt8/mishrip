# D-2374 — Independent granted casualty payments

[Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Secrets of Strixhaven release notes, Silverquill](https://magic.wizards.com/en/news/feature/secrets-of-strixhaven-release-notes).
See also [printed casualty](d1316-casualty.md) and
[granted replicate](d2403-granted-replicate.md).

- CR 113.2c, 601.2a–b, 611.3 and 702.153a. A continuous effect
  can grant casualty to an instant or sorcery as it is being cast.
  Check the chosen spell on the stack, including alternative faces.
- CR 118.8–10 and 702.153b. A single instance permits a single
  additional sacrifice and gives one trigger if paid, as the release
  notes explain. The Comprehensive Rules explicitly separate multiple
  instances. Offer each independently, including a printed instance.
  Keep the identity of each grant. One sacrifice pays only one cost.
- CR 601.2f–h. Keep costs fixed through mana production. A creature
  tapped for mana may still be sacrificed but one spent for mana
  cannot also pay casualty. Check current power and sacrifice
  restrictions. Respect the other costs of a spell cast for life or
  an alternative cost, including one cast without paying its mana cost.
- CR 601.2i, 603.2, 611.3b and 702.153b. Check which triggers still
  exist as the spell becomes cast. Sacrificing the granting permanent
  to pay for that spell ends its grant. Payment already made stays
  paid and cannot be used by a different instance. Once triggered,
  the ability survives its grantor leaving (CR 113.7a).
- CR 603.3b, 608.2h and 707.10. Each paid, surviving instance
  produces a separate trigger, ordered with other cast or death
  triggers. Copy the spell using current or last known information,
  preserving its casting choices and X. Allow new legal targets.
  A copied spell is never cast again by this instruction.

## Scope

The grant accepts a fixed value of one on instants and sorceries.
The caster picks creatures for like grants in payment order. If a
distinct printed sacrifice or casting permission also applies, order
those groups explicitly. Each group finishes replacement processing
before the next. Preserve the identities of the spell's own sacrifice
for its linked instructions. The planner uses the existing bounded
combination search. As with other joint payments, it checks eligibility
after mana production, without simulating changes to power caused by
paying an earlier sacrifice or offering all interleavings of different
kinds of costs.
