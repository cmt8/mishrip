# D-922 Triggers from a source dealing damage to a player

Use [CR 109.4, 114.2–4, 120.4, 120.8–9, 603.2c and 608.2h](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-603](d603-damage-controller.md).

- A source can be a permanent, a spell or an emblem. Check who
  controls the damage source at the event. A source that has gone
  uses its last known controller. A spell dealing damage itself
  and a creature instructed by a spell to deal damage have different
  sources. Merely losing life is not damage.
- Group simultaneous damage from each source to each player.
  Compare a fixed restriction to that source’s damage to that
  recipient after all replacements and prevention. Record that
  same amount for effects that refer to it. Fully prevented damage
  cannot cause a trigger.
- Restrict the Forge translation to individual `DamageDone` events,
  paired card-and-emblem filters with matching controllers and
  explicitly specified player recipients. Leave unmatched source
  and target expressions to their existing paths or blockers.
- For an unrestricted source filter, the wording “an opponent is
  dealt noncombat damage” checks the recipient once per event even
  if several sources deal that damage. Require both the trigger and
  card to identify this grouping. See the [Core Set 2020 release notes](https://magic.wizards.com/en/news/feature/core-set-2020-release-notes-2019-06-25).
