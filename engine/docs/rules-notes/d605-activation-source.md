# D-605 — Trigger for abilities of a permanent or equipped creature

Comprehensive Rules effective November 6, 2026.
[CR 109.2, 113.7a, 602.2](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[CR 605.1a, 707.10](d599-copy-activation.md),
[Core Set 2019 release notes](https://magic.wizards.com/en/news/feature/core-set-2019-release-notes-2018-06-22)
and [Equipment rulings](https://www.mtg.wtf/card/rvr/392z/Illusionists-Bracers).

- Check who activated the ability and its permanent source.
  A source meeting several type alternatives qualifies once.
  A creature card's ability activated in hand or in a graveyard
  does not qualify. Mana abilities never use this path.
- Check the permanent's characteristics after costs are paid,
  using last known information if it was sacrificed. If a
  trigger requires the equipped creature, check the attachment
  itself at that moment. A sacrificed creature is no longer
  equipped. The Equipment can belong to a different player.
- A trigger on an ability of the equipped creature may make
  the copy mandatory or condition it on an optional payment.
  Permission to change targets is distinct from deciding to
  copy. Verify which the card instructs.

Invented games in `tests/forge_activation_source.rs`.
