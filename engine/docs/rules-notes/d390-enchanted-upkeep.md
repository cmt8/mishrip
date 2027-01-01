# D-390 — Upkeep of an enchanted permanent's controller

[Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
Related notes cover [continuous untap restrictions](d179-untap-static.md),
[payment](d113-cumulative-upkeep.md), [trigger handling](603-triggered-abilities.md)
and [reanimation](d358-reanimation-auras.md). Paraphrases follow.

* CR 303.4e,m, 502.3, 503.1. Complete the untap step with its own
  restrictions. The beginning of upkeep checks the current controller
  of the permanent the Aura enchants. A graveyard card isn't a permanent.
* CR 603.2, 603.3a, 603.5, 608.2h. The Aura's controller controls
  the trigger. For references to that player and that creature,
  remember the upkeep player and the host at the time of the event.
  Changing control before resolution cannot transfer the choice.
  Losing the Aura doesn't counter a pending trigger.
* CR 118.12, 605.3a, 608.2g. A may-pay cost is optional at resolution.
  The named player can activate mana abilities and pay, or decline.
  Only a paid cost performs the stated instruction. An actual untap
  uses the usual replacement checks. A restriction on the prior
  untap step doesn't stop the effect.

Forge's TriggerPhase.java passes the step player to PlayerProperty.java,
whose EnchantedController test compares the current host's controller.
OptionalDecider on that same event can refer to this player. Compile
the AB Untap cost as a payment during resolution of the trigger.
* CR 701.21a. If the instruction requires that player to sacrifice
  that permanent, only that player may do so, and only while they
  still control the permanent at resolution.
