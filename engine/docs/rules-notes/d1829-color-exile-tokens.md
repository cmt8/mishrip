# D-1829 Choose a color before exiling an opponent’s top cards

[CR 105.4, 107.3, 406.3, 602.2b, 608.2b–d and 609.3](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-719](d719-color-evasion.md).

- Announce X and the target opponent during activation. Choose among the
  five colors at resolution, before moving any library cards. A zero X
  does not skip that choice.
- Exile the top X cards, or as many as possible. Count each exiled card of
  the chosen color once, including multicolored cards but excluding
  colorless cards and cards already in exile. Create that many tokens.
- Both the color and the remembered group are local to one resolution.
  Other activations remain independent and removing the source after
  activation does not stop the ability. `forge_color_exile_tokens` checks
  these cases, a short library, save/resume and rejected variants.
