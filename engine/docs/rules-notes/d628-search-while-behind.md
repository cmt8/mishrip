# D-628. Repeat a land search if still behind

[CR 603.4, 608.2a–d and 701.23](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Outlaws of Thunder Junction release notes](https://magic.wizards.com/en/news/feature/outlaws-of-thunder-junction-release-notes)
require the comparison with all opponents on entry and on resolution.
Recount lands after the first search and entry. If at least one opponent
still controls more lands, repeat the optional process exactly once.
An opponent with the most lands need not be unique.

Use the existing library search and entry pipeline for each search.
The requested land subtype is a quality, so finding no card is legal.
Count actual searches, even on a miss. Finish with one shuffle if a
search occurred, and none if none occurred. Require that Oracle
instruction explicitly alongside the complete two searches and
the conditional shuffle and cleanup. The two searches are separate
and neither selection is read by the next search.
