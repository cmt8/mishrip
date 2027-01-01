# D-2479. Collect public permanent choices before destroying a group

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt), [Fall of the First Civilization release notes](https://magic.wizards.com/en/news/feature/assassins-creed-release-notes) and [Ultimate Magic: Meteor release notes](https://magic.wizards.com/en/news/feature/final-fantasy-release-notes).

- CR 101.4, 101.4b, 608.2d–e, 609.3, 701.8. Each player chooses their own survivors in turn order starting with the active player, knowing earlier public choices. Choose as many as possible, including the source if eligible. All remaining matching permanents are destroyed together. The existing KeepSome instruction supports this.
- CR 715.2, 715.4, 608.2b. Resolve each chapter independently. An illegal sole target stops the entire first chapter including its controller’s draws. The Saga can be destroyed by its own final chapter, and if kept is sacrificed after that chapter finishes.
- CR 608.2c, 704.4. When a spell instead tells its controller to choose one permanent per opponent after dealing damage, the spell’s controller makes every choice before destruction. A creature with lethal damage is still a permanent until state-based actions are checked. No selection is a target.
- CR 702.143a, 707.10. Casting from exile satisfies the condition regardless of how the player got permission. A cast from hand or a copy put directly on the stack does not. Use the existing cast-origin amount and require the same condition on selection and destruction.
- Only a matching immediate destruction instruction consumes the new public in-place choice. It carries no surviving references to those permanents.
