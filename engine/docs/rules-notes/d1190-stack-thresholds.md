# D-1190 Spell prohibitions based on X

See CR 101.2, 107.3, 601.2b, 608.2b, 611.3, 614.17, 615.12, 701.6 and 707.10.

- A prohibition printed on a spell applies on the stack. Use the spell's current value of X. Copies carry that value and the printed ability even though no mana was paid for the copy. Compare X itself, independently of cost reductions, additional costs, and mana value.
- A spell that cannot be countered can still be targeted by a counterspell. It can also fail to resolve when every target becomes illegal. Check the prohibition only for an actual attempt to counter the spell.
- Apply [D-918](d918-unpreventable-damage.md) to damage dealt by the protected spell. The prohibition cannot protect damage from a different source. A shield that prevents nothing retains its capacity.
- Support Forge's stack-only spell source and self counter prohibition with a lower bound on announced X. Leave other conditions and source scopes blocked.
