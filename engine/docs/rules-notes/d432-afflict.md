# D-432 — Afflict

[Comprehensive Rules effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [declarations](508.1-509.1-declarations.md),
[the defending player](d202-combat-relations.md) and
[life lost this turn](d104-life-this-turn.md).

* CR 702.130a–b, 509.1h, 509.3. Each instance of afflict
  triggers once when its creature becomes blocked. The number
  of creatures blocking it does not multiply that trigger.
  An unblocked attacker has no such trigger.
* CR 506.2, 508.5. The player who loses life is the defending
  player associated with the attacker. When a planeswalker is
  attacked this is its controller. No target is chosen.
* CR 113.7a, 119.2–3. Once triggered, the ability works even
  if its source leaves. This is loss of life and causes no
  damage event. It contributes to opponents' life lost during
  the turn.

Forge CardFactoryUtil.addTriggerAbility expands each keyword
using AttackerBlocked on the bearer and LoseLife with
TriggeredDefendingPlayer. Apply the same expansion to grants.
