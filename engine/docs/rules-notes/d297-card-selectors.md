# D-297 — Permanent cards and recipients of counters

[CR 110.1, 110.4a, 205.2b, 608.2c and 122.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(November 6, 2026). Outside the battlefield a permanent card has
a permanent card type. In this card pool that excludes instants
and sorceries. A kindred card also has another card type. On the
battlefield every permanent qualifies. Keep other tests such as
ownership and nonland.

Forge's CardProperty tests the Permanent property with the same
predicate as the Permanent head. In CountersPutAllEffect, ValidCardsDesc
supplies text for getStackDescription. resolve reads ValidCards to
find the recipients. Preserve the complete selector, apply a single
set of counters to a member of overlapping branches and reject a
description without a filter. See [D-186](d186-permanent-unions.md).
