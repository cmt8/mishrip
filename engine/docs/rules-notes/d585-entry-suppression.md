# D-585 — Entries that do not cause abilities to trigger

Comprehensive Rules effective November 6, 2026.
[CR 603.2–2d, 603.6a, 603.10](603-triggered-abilities.md),
[CR 614.12](614-616-replacement-prevention.md),
[CR 101.2 and 603.2d](614-doublers-603.2d-additional-triggers.md).
See also the [2023 release notes](https://magic.wizards.com/en/news/feature/phyrexia-all-will-be-one-release-notes),
[2024 release notes](https://magic.wizards.com/en/news/feature/outlaws-of-thunder-junction-release-notes)
and [judge guidance on counters as a permanent enters](https://blogs.magicjudges.org/blog/magic-judge-monthly-september-2019.htm).

- Determine which permanents and abilities exist after the batch
  has entered. An ability preventing entry triggers can apply in
  that very batch, including to abilities of the entering objects.
  Use current characteristics to identify the entrant.
- When a rule restricts abilities of opposing permanents, look
  at which player controls the permanent with the triggering
  ability. Neither an emblem nor an ability of a card in a
  graveyard is an ability of a permanent. The player receiving
  the entrant need not control the ability.
- A prohibited event cannot consume a once-per-turn limit or
  produce any additional triggers. For a batch of several entrants,
  test each cause. An unrestricted entrant can still make a
  one-or-more ability trigger.
- Do not prevent the entry itself, replacement effects changing it,
  or a separate trigger watching counters placed during the entry.

Invented games in `tests/forge_entry_suppression.rs`.
