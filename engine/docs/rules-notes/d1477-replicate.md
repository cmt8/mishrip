# D-1477. Replicate with one fixed mana cost

[CR 118.8, 601.2b, 601.2f–i, 702.56a–b, 707.10,
707.10c, 707.10f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
Announce the number of payments before targets. Add that many
copies of the cost to the total before increases and reductions.
Zero gives no trigger. A positive number gives one triggered
ability that remembers how many payments were made for this
particular spell. A copied trigger remembers the same number.

On resolution copy the spell once per payment. A countered
original still has last known information. Copies inherit casting
decisions, are never cast and cannot trigger replicate again.
Targets can change separately for each copy. Copies of permanent
spells enter as tokens if they resolve as permanents.

Reject multiple instances, granted replicate, nonmana prices,
variable or zero prices and ambiguous payment choices. Multiple
instances would each need their own linked cost and payment count.
