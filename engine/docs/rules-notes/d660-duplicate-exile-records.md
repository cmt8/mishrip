# D-660. Duplicate bookkeeping on the exiling spell

[CR 400.7, 406.3, 608.2, 611.2a and 611.2c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-103](d103-play-permission.md).

Forge's DigEffect.java can add each selected card to both the host's
imprinted and remembered collections. In an ordinary instant or sorcery
with a sole subsequent play permission reading the remembered cards,
nothing reads the duplicate record. The spell leaves the stack as a
new object and the permission has its own fixed set of exiled objects.

Keep only the one record for this chain. Play still requires legal
timing, costs and land plays. A card that leaves exile cannot retain
permission through another zone change. Do not extend this treatment
to permanents, consumers of imprinted cards, or extra instructions.
