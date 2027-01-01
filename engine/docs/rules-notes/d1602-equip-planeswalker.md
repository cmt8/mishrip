# D-1602 Equip a planeswalker and count every counter on the host

See [attachment](d114-attach.md), [power](d305-greatest-power.md),
[layers](613-layers.md) and [CR 122.1, 208.5, 301.5c, 606.3, 608.2b,
613.1d, 613.4c, 701.3, 702.6e and 704.5](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
effective 2026-11-06.

- Choose a target planeswalker you control, at sorcery speed unless
  permitted otherwise. Recheck that target on resolution. Treat the
  planeswalker as a creature only for this attachment. Other restrictions,
  including protection, still apply.
- If the equipped permanent is still a noncreature, state-based actions
  unattach the Equipment. A continuous type change in layer 4 can make
  the permanent a creature before that check.
- A creature with no power or toughness value starts that statistic at
  zero. Count all counters on the recipient, including loyalty, when
  applying a power/toughness bonus in layer 7c. A +1/+1 counter also
  modifies those characteristics in its own right.
- Removing the planeswalker type leaves abilities and loyalty counters
  intact. Loyalty abilities retain their normal timing and limit, and
  creature damage by itself no longer removes loyalty.

Tests in `crates/harness/tests/forge_equip_planeswalker.rs`.
