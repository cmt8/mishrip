# D-2637. Grant rebound to the next qualifying spell this turn

See [CR 109.5, 400.7, 603.7a,b, 608.2, 701.20, 702.88](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[the Narset Transcendent rulings](https://mtg.wtf/card/dtk/225/Narset-Transcendent),
[Dragons of Tarkir mechanics](https://magic.wizards.com/en/news/feature/mechanics-of-dragons-of-tarkir)
and [the earlier rebound grant](d1373-granted-rebound.md).

- The first loyalty ability is a private look. Reveal and move
  the top card only if it meets both type restrictions and its
  controller chooses to take it. Otherwise keep it on top.
- The second creates a one-use delayed trigger on resolution.
  Its controller's next instant or sorcery cast from that player's
  hand this turn gets a pending grant. Other casts leave it armed.
  Losing the planeswalker has no effect on either trigger.
- Resolve the grant against that particular spell. Only a spell
  resolving into its owner's graveyard gets the rebound exile
  replacement. Being countered or exiling itself cannot set up the
  next upkeep cast. Additional instances are redundant.
- The last ability creates an emblem. Apply its restriction to
  the emblem controller's opponents when they propose casting a
  noncreature spell.
- Forge revision `3d5c95bcaa592f6df72538b63d5d2d890e46dbfd`
  registers a generic listener in `DelayedTriggerEffect.java` lines
  87–94 when the turn flag is absent. Both text sources limit this
  one to the turn. Add the missing flag only for the matching full
  script and Oracle fingerprints.
