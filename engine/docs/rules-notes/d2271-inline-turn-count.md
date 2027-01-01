# D-2271 — Casting restrictions using an inline count of turns

The [Outlaws of Thunder Junction release notes](https://magic.wizards.com/en/news/feature/outlaws-of-thunder-junction-release-notes)
for Jace Reawakened confirm the relevant turns belong to the would-be
caster. See also [D-1448](d1448-first-turn-cast-ban.md) and the
[2026-11-06 rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* CR 101.2, 109.5, 113.6, 500.7, 601.3 and 614.10. Count started turns
  including extra turns. Skipped turns do not count. A cast on another
  player's turn still needs independent timing permission. Reading this
  count directly on a restriction or through a variable gives the same
  test in all zones.
* CR 400.7j, 606.3, 702.170c–d. A loyalty ability can make its chosen
  exiled card plotted. The owner may cast it that way on a later turn
  in their own main phase with an empty stack. A cast restriction
  continues to apply even if the mana cost would be waived.
* CR 603.7, 707.10, 707.10c. A turn-long delayed trigger can copy every
  spell its controller casts. The copies keep their modes and can be
  retargeted where allowed. Copying does not itself trigger another cast.
