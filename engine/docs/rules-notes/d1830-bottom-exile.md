# D-1830 Exile library bottoms and authorize private permanent spells

[CR 105.1, 110.4b, 400.7, 401.4, 406.3, 601.3, 609.3, 609.4b, 712.8–9](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-1215](d1215-private-creature.md).

- Read only the bottom of each indicated library. An empty library
  contributes nothing. For a group, propose the moves together. The
  public, targeted version grants no permission.
- Only cards that reach exile face down get a private permission. The
  beneficiary may look at every result, including a card without a
  castable face. Ownership does not grant a look. Leaving exile ends the
  permission, while removing the source leaves it intact.
- Decide whether the proposed face is a permanent spell. Neither a land
  play nor an instant or sorcery spell qualifies. Normal timing and costs
  still apply. When the script flags any type but its text specifically
  allows mana of any color, honor the latter. Colored mana cannot pay an
  explicit colorless requirement through that permission.
- `forge_bottom_exile` compares redacted events and views across different
  hidden cards, covers both forms of exile, checks modal faces and costs,
  and repeats the cast after save/resume.
