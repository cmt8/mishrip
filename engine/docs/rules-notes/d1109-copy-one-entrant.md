# D-1109 — Choose one entrant from a graveyard event

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
400.7d, 603.2c, 603.2g, 603.4, 603.6a, 608.2d, 608.2h, 707.2.
[Official Lorwyn Eclipsed release notes](https://magic.wizards.com/en/news/feature/lorwyn-eclipsed-release-notes)
on copying an entrant. See also [D-596](d596-copy-token-group.md).

* Use the actual entry after replacements. A qualifying creature either
  arrived directly from a graveyard or became a permanent from a spell
  cast from a graveyard. Either player's graveyard counts. The source
  is excluded. Its limit counts the first qualifying event each turn.
* In a mixed event we read “if they entered or were cast from a
  graveyard” as identifying the eligible subset. The source script
  filters individual entrants this way. The release notes give no
  separate mixed-event example. Preserve that interpretation here.
  The event's origin and cast facts cannot subsequently change.
* Choose one of the identified objects on resolution. This does not
  target. Use its current copiable values or its last known values if
  it has left. Names displayed for departed entrants come from the
  captured values, without consulting hidden cards. A counter or
  temporary modification does not carry over to the copy.

Invented cases in `tests/forge_copy_one_entrant.rs`.
