# D-338 — Return cards drawn this turn or pay life

[Dominaria Remastered release notes, pp. 34–35](https://media.wizards.com/2023/downloads/DMR_Release_Notes/EN_MTGDMR_ReleaseNotes_20221129.pdf#page=35)
and [CR 118.12, 119.4, 121.1–2, 121.5–6, 400.7, 401.4, 402.3, 504.1, 608.2c, 609.3](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(November 6, 2026).

- The normal draw happens before the draw-step trigger is put on the
  stack. Draw the optional cards one at a time with normal replacements.
  Accepting the offer commits the player to the remainder even if a
  replacement changes every draw.
- Consider the cards now in the player's hand that were drawn this turn.
  This includes earlier draws, even in another step. Moving a card into
  the hand without drawing it does not qualify. A drawn card which
  leaves and returns as a different object loses that status.
- Choose the required number of eligible cards or all available if
  fewer exist. With none, finish. The cards and the order are private.
  Apply the instruction to each chosen card, allowing the player to
  order them. For each card, either pay the full life price if legal,
  or put the card on top of the library. Each payment loses life and
  the next one sees the new total.
- Resolve separate triggers independently. The returned cards can
  become eligible again if drawn anew on a later resolution.
