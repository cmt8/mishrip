# D-999 — Counters on a selected card entering the battlefield

Read [entry prohibitions](d653-prohibit-entries.md),
[searching by mana value](d190-mana-value-filters.md), [counter
prohibitions](d819-permanent-counter-prohibitions.md) and
[CR 122.1h, 122.6, 608.2d, 614.12, 614.17, 701.23](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- A direct graveyard choice is made during resolution. A mandatory
  choice requires one legal card if possible, excluding any that
  cannot enter. A library search can still find a card that can't
  enter. The player who owns the library performs that search.
- Counters given by the entry instruction belong to the incoming
  object, with all specified kinds together. Apply replacement
  effects to the event, then detect triggers. A counter prohibition
  does not stop an otherwise legal entry.
- A finality counter replaces a later move from the battlefield to
  a graveyard while the counter remains. It is not a new ability
  on the permanent.
- A list in WithCountersType on a direct move names every counter
  kind to put on the card. Preserve the single-kind restriction
  for cards selected from a zone during resolution.
