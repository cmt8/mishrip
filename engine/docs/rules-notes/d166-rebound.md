# D-166 — Rebound

Comprehensive Rules effective November 6, 2026. See
[CR 702.88a–c and 603.7f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[delayed triggers](603-delayed.md), [replacement choices](614-616-replacement-prevention.md),
[resolution](608-resolution.md), [casting spells during resolution](d103-play-permission.md)
and [alternative faces](712-double-faced-cards.md).
Tests in `crates/harness/tests/forge_rebound.rs`.

> 702.88a […] “If this spell was cast from your hand, instead of putting it into your graveyard as it resolves, exile it […]”

> 608.2n As the final part of an instant or sorcery spell’s resolution, the spell is put into its owner’s graveyard. […]

> 603.7a Delayed triggered abilities are created during the resolution of spells or abilities, as the result of a replacement effect being applied, or as a result of a static ability that allows a player to take an action. […]

> 603.7b A delayed triggered ability will trigger only once—the next time its trigger event occurs—unless it has a stated duration, such as “this turn.” […]

> 603.7c […] if that object is no longer in the zone it’s expected to be in at the time the delayed triggered ability resolves, the ability won’t affect it. […]

- CR 702.88a,c and 616.1. Rebound is a static ability on a spell.
  Look for it as that spell resolves and would go to its controller's
  graveyard. A spell cast from elsewhere, a copy that wasn't cast, a
  countered spell or one with no legal targets doesn't qualify.
  Multiple instances are redundant. Other applicable replacements
  compete for that move. Another effect exiling the spell does not
  create rebound's delayed trigger.
- CR 603.7f. The spell with rebound is the trigger's source. Its
  controller when the replacement applied controls the delayed
  trigger. Remember the new exile object only. The next actual
  upkeep of that player consumes the trigger even if the card is gone.
- CR 702.88a–b, 107.3b, 118.9a,d, 601.3e, 608.2g. The cast is optional,
  during the ability's resolution, without paying the mana cost.
  No alternative cost can be combined with it. X in the mana cost
  is zero and additional costs and prohibitions still apply. The
  player chooses modes and targets again. Declining leaves the
  card in exile. The new spell was cast from exile.
- [CR 707.10, 707.10b](707-spell-copies.md), 603.7c. A copy of a
  delayed trigger refers to the same objects. It makes its own
  decisions on resolution. If it casts the card, the original
  trigger can no longer find that exile object.
