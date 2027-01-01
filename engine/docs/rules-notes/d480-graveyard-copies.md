# D-480. Overloading an exile and free-cast instruction

See [CR 702.96a–c, 608.2b, 608.2g, 608.2n and 707.12](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [exiled card copy rules](d479-copy-in-exile.md). Read the entire
instruction chain, including where the spell itself goes. Overload changes
only the initial "target" to "each". In both modes exile only a player's
own instant or sorcery cards from their graveyard. Track the new identities
only where the cards actually arrived in exile. Never use a similar card
already there.

Create copies of the exiled cards before the first cast. Each cast is an
independent choice. Spells already cast are on the stack above the original
spell and can be targeted by the later ones. The copies do not resolve
until the original finishes, including its own exile instruction.
When its sole target is illegal the original does not resolve and that
instruction does not happen. Overloading needs no legal targets.
