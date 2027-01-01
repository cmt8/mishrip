# D-1531. Replace graveyard moves by a permanent, spell or card's colors

Use CR 400.7, 608.2m, 614.1a, 614.6, 616, 704.4 and the [Modern Horizons 2 release notes](https://magic.wizards.com/en/news/feature/modern-horizons-2-release-notes-2021-06-04) for Sanctifier en-Vec.

* This is a battlefield replacement. Check current characteristics in the old zone. Apply continuous effects to the permanent, the actual spell on the stack or the card elsewhere. It is enough to have either color, including among other colors. Ignore ownership and control.
* A permanent token and a spell copy qualify even though neither is a card. A token sent to exile did not die and ceases to exist. A copy sent elsewhere than the battlefield cannot become a card there.
* If source and another permanent leave together the replacement still applies. If a spell removes the source, recheck before moving the spell. Lethal damage or zero toughness waits for state-based actions after the spell leaves the stack.
* Keep the separate entry trigger's graveyard filter. Restrict the new replacement to the two-color ValidLKI form for all origins, an active battlefield source, and plain exile. Preserve other card-only replacements.
