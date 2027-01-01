# D-1166 Expend thresholds across spell payments

[CR 700.14 and 601.2f–i](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and the [Bloomburrow release notes](https://magic.wizards.com/en/news/feature/bloomburrow-release-notes) govern expend. A payment qualifies when the prior total was below the threshold and the new total reaches or exceeds it. One spell can cross several thresholds. Further payments this turn cannot cross the same threshold again.

Count actual mana, including X, additional costs, taxes and reductions. Life, convoke and other nonmana payments do not increase this total. Mana paid to activate abilities or to resolve effects likewise does not count. A copied spell put directly onto the stack has no payment. A spell cast earlier in the turn counts even when countered and even when no observer was present at payment.

Use the payment event before later costs and before the spell becomes cast. The spell being paid for cannot see its own payment from the battlefield. The usual waiting-trigger machinery handles later targeting, ordering and priority. Completed payments survive in cast snapshots until the next turn. Show a pending spell's public mana payment separately in the view calculation until it is in that history.
