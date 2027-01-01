# D-2218–2219 — Repeated cast triggers through a player's next turn

[CR 113.7a, 500.4, 508.3, 514.2, 603.7b–e, 608.2b,h, 611.2a and
800.4m](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[Bloomburrow release notes](https://magic.wizards.com/en/news/feature/bloomburrow-release-notes)
and [Fallout release notes](https://magic.wizards.com/en/news/feature/magic-the-gathering-fallout-release-notes).

- The delayed ability starts when the effect resolves. It applies to
  each actual cast by the specified player, including on intervening
  turns. A spell copy put on the stack without casting it does not
  qualify. An ability that triggered resolves independently of that
  spell and normally resolves first.
- Keep the controller and source of the creating spell or ability.
  Each trigger gets its own target choices. For damage from a departed
  source, use its last known characteristics. A now-illegal sole target
  prevents that instance from resolving.
- An attack can identify the defending player for both the cast condition
  and the duration. That player gets the counters on resolution even when
  the attack was against their planeswalker. Keep the trigger under its
  creator's control. Forge models this by giving the defender an effect
  object, which would misidentify the trigger controller if taken literally.
- Stop in cleanup on the first subsequent turn actually taken by the
  specified player, including an extra turn. In multiplayer, if the
  player leaves, stop when their next turn would have begun.
