# D-2498. Graveyard targets bounded by a dying creature’s power

See [CR 107.1b, 400.7e, 601.2c, 603.3d, 603.6c, 603.10a, 608.2b,h, 707.10, 713.8c and 731.3c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), [D-2275](d2275-lesser-graveyard-toughness.md) and the [Streets of New Capenna release notes for Body Launderer](https://magic.wizards.com/en/news/feature/streets-new-capenna-release-notes-2022-04-20).

- Take the dying creature’s signed power immediately before it left play, including counters and continuous effects. The value remains available even if the card leaves its graveyard.
- Compare that limit to each target candidate's current power. Require a creature card in the ability controller's graveyard without the excluded creature type. Equality succeeds. Apply the same test as targets are chosen or changed and as the ability resolves.
- An instruction asking for another card excludes all the cards formed by this particular death. A merged or melded permanent can create several. A different simultaneous death remains eligible.
- Tests in `forge_death_power` cover the signed comparison, excluded subtype, merged components, loss of targets, copies and saved state.
