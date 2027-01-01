# D-1247. Counters after a graveyard entry event

[CR 121.2, 400.7d, 603.2c, 603.4, 603.6a, 608.2h, 701.9](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective November 6, 2026). See also [D-1109](d1109-copy-one-entrant.md).

- A simultaneous arrival qualifies once if at least one other creature
  under the source's controller entered directly from a graveyard or
  entered as a spell cast from one. An arrival from hand in the same
  event does not interfere. A separate qualifying event can trigger
  the ability again that turn.
- The intervening condition concerns the event. Its truth cannot change
  during responses, including when the entrant or source leaves. The
  group receiving counters is determined separately on resolution.
- A separate instruction to discard any number permits zero. The draw
  count includes one more than the cards actually discarded. Draw those
  cards individually.

Invented cases in `tests/forge_graveyard_entry_counters.rs`.
