# D-1176 Sacrifice and exile restrictions on your triggers

[CR 101.2, 109.5, 113.7a, 603.7, 608.2d, 609.3, 614.17, 701.13a, 701.21a, 702.116 and 704.5j](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [release notes on myriad](https://magic.wizards.com/en/news/feature/magic-the-gathering-doctor-who-release-notes) and [the legend rule](d393-legend.md).

- A prohibition may apply only to triggered abilities controlled by the controller of its source. Check current battlefield characteristics and control as each instruction would move an object. A copied or delayed triggered ability is still a triggered ability even if its original source has left.
- Myriad's delayed ability still triggers. On resolution skip prohibited exiles, retain other legal moves in the same batch and never retry a skipped instruction. Keep the legal targets of an ability distinct from choices on resolution, which cannot include an impossible sacrifice or exile.
- Forge's ValidCause and ForCost constrain these modes to resolving triggers. Costs of spells, activated abilities and mana abilities remain payable. Ordinary sacrifice restrictions, destruction and the legend rule retain their own checks.
