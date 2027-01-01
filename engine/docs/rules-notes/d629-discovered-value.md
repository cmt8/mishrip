# D-629. A token reward after discovering

[CR 701.57a–c, 608.2h and 111.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Lost Caverns of Ixalan release notes](https://magic.wizards.com/en/news/feature/the-lost-caverns-of-ixalan-release-notes)
distinguish the card in exile from any resulting spell. Remember the
mana value of the final card exiled during the discovery. Use that
value even if the card later goes to hand or a different eligible face
is cast. A land does not stop the search. CR 701.57c separately tests
the final card's mana value when the library is exhausted.

Do not make the tokens until after the discovery completes. In
particular, they cannot pay a cost of the discovered spell. If no
card was exiled, or if the final mana value reaches or exceeds the
specified bound, create none. Otherwise create the positive difference
as one batch of tapped tokens through the normal replacement pipeline.
The event for completing discovery remains independent of that batch.
