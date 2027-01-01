# D-1525. Energy from a targeted spell's mana value

See [D-204](d204-spell-mana-value.md) and CR 202.3, 608.2b, 608.2h, 701.6 and 122.1.

- Target legality is checked as resolution begins. With no legal target the instruction never grants energy. A legal target protected from countering still supplies its mana value.
- Use the spell on the stack, with each instance of X counted. A card's mana value after it moved to the graveyard may differ.
- The immediate energy instruction is the sole reader of this number. Compile it as a reference to the target. No remembered cards or numbers persist on the source.
