# D-124 — Two-color hybrid mana

Rules effective 2026-11-06, checked against the [official text](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
The existing extracts include [107.4e](605-mana-abilities-costs-and-yields.md),
[601.2b–h and 602.2b](601-casting-602-activating-605-mana.md),
[118.9](118.9-alternative-costs.md), [700.5](d110-mana-riders.md)
and [903.4](903-commander.md). No spec change.

> 202.3f When calculating the mana value of an object with a hybrid mana symbol in its mana cost, use the largest component of each hybrid symbol.

* 107.4e, 202.3f, 700.5, 903.4. Each **two-color** symbol has mana value
  one, has both colors, and contributes one to devotion to either or both.
  A payment choice changes none of those facts.
* 601.2b–c, 602.2b. Announce a nonhybrid equivalent of the cost being paid
  (including an alternative cost), after X and before targets. For two copies
  of the same pair there are three color splits, not four payment sequences.
  Only offer splits for which the **whole** cost can be paid. Some mana
  sources produce several units of a single chosen color. The valid splits
  need not form an interval.
* 118.7a, 601.2f–h. A generic reduction cannot remove a colored requirement.
  Choosing the colors is separate from choosing the mana sources and spending
  the mana. Keep the decision on the cast frame across all suspensions.
* 118.12. An optional payment during resolution uses its own cost after the
  player accepts. There is no spell or ability to announce for this payment.
* Forge's spell and ability costs use the same two-letter token for a pair
  (docs/forge/script-format.md, ManaCost and costs). Other types of hybrid,
  Phyrexian and snow symbols require different rules and stay blocked.

Tests in `forge_hybrid.rs` exercise announcement order, split feasibility, X,
mana expenditure, non-mana abilities, alternative costs, triggered payments,
devotion, identity, unavailable mana and replay during a choice.
