# D-1652. Copy an exiled card on combat damage this turn

See [CR 400.7, 603.2c, 603.7b–d, 608.2b,g,h, 611.2c and 707.12](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06) and [the Commander 2021 release notes](https://media.wizards.com/2021/downloads/STX_Release_Notes/EN_MTGSTX_FAQ_04122021.pdf).

- Check the target on resolution. Identify the resulting object
  in exile. Determine the power bonus and its recipients once.
- A separate delayed ability watches the rest of the turn. Each
  creature its controller controls that deals combat damage to a
  player qualifies, including creatures acquired after resolution.
- Copy the recorded card in exile as each trigger resolves. If the
  object has left exile, even if the same card has since returned,
  there is no copy. Casting a copy is optional. Creating the copy
  alone does not count as casting a spell.
- The pinned source omits the cast option. In
  [Forge's play handler](https://github.com/Card-Forge/forge/blob/master/forge-game/src/main/java/forge/game/ability/effects/PlayEffect.java),
  the usual choice is controlled by the optional field. The narrow
  exceptions involving extra costs do not provide the general
  choice in Oracle. Apply D-250 to the reviewed input only.
