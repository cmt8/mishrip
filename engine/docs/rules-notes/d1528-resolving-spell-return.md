# D-1528. Exile a resolving spell and return that card at the next end step

See CR 400.7, 603.7, 608.2b, 608.2m, 614.1a, 616.1 and the [War of the Spark release notes](https://magic.wizards.com/en/news/feature/war-spark-release-notes-2019-04-19) for Feather, the Redeemed.

- A cast with a target creature you control qualifies even if it also has other targets. Do not recheck the cast event when the trigger resolves. The source may have left. The replacement needs the actual spell still on the stack.
- Replace only the move of that spell to its caster's graveyard on resolution. A countered spell, a spell with no legal targets on resolution, another player's card and a spell that directs itself elsewhere do not qualify.
- The affected player chooses the order with buyback, rebound, flashback and other replacements. Create a delayed ability only if this replacement exiled the card. Remember the resulting exile identity. Return that object to its owner's hand on the next end step, even if the original source left.
