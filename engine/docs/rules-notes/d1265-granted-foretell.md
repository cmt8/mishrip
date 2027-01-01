# D-1265. Foretell granted in hand and special-action triggers

See [D-236](d236-foretell.md), [Kaldheim release notes](https://magic.wizards.com/en/news/feature/kaldheim-release-notes-2021-01-22)
and [CR 107.3g, 116.2h, 118.6, 118.9, 406.3, 601.2, 702.143a–f and 712.8](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06). The
[Forge keyword handler](https://github.com/Card-Forge/forge/blob/master/forge-game/src/main/java/forge/game/card/CardFactoryUtil.java)
and [alternative cost handler](https://github.com/Card-Forge/forge/blob/master/forge-game/src/main/java/forge/game/GameActionUtil.java)
distinguish the bare granted keyword from printed costs.

- During your turn a grant lets you pay {2} and exile a nonland card
  in your hand without foretell face down as a special action. Multiple
  grants do not stack. A card with its own foretell retains that cost.
- The trigger refers to using the special action and applies equally
  to printed and granted foretell. Casting the spell later does not
  cause this trigger. Exile by another effect does not foretell a card.
- Keep the order, turn and grant status public. Conceal the identity
  and available faces from opponents. The owner may still cast it on
  a later turn after the grant has ended, using ordinary spell timing.
- Use the mana cost of the face cast, reduced by up to two generic
  mana. The price retains {X} and colored requirements. The amount
  reduced comes from literal generic symbols in that cost before
  choosing X or applying other costs and increases. A missing mana
  cost remains unpayable. A land face cannot be cast.
