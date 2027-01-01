# D-239 — Mana abilities paid by tapping a set of permanents

[CR 106.12, 605](605-mana-abilities-costs-and-yields.md) and
[CR 118.3, 302.6, 601.2g–h, 602.2b](d087-tap-costs.md). See also
[CR 603.2c, 603.10](d215-untap-triggers.md).

- Only the source of a mana ability with a tap symbol is tapped for
  mana. This is the only tap here that requires haste or continuous
  control since the turn began and can trigger a mana ability.
- With a written cost to tap N untapped permanents, choose N distinct
  eligible permanents the player controls. The source is eligible when
  it matches, unless excluded by the wording or already paying a tap
  symbol. Tapping the selected group is one simultaneous cost. Ordinary
  tap triggers still see these changes.
- The same ability without a tap symbol can be used again while its
  source is tapped, given enough other eligible permanents. Each use
  needs a fresh payment. This is also true when producing mana to pay
  for an announced spell or ability.
- Reserve every required tap, including a tap in the outer cost. Leave
  each permanent available to only one tap payment, including convoke
  and improvise. A tapped permanent can still be sacrificed.
- Forge represents the group by tapXType inside a Mana activation.
  A separate T in the cost is the tap symbol on that source.
