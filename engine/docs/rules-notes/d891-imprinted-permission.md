# D-891. Play the exiled card after a targeted graveyard move

[CR 109.5, 113.7a, 305.1–3, 400.7, 406.3, 601.2,
608.2b–c, 611.2a, 712.8–9](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[play permissions](d103-play-permission.md) and [casting zones](d386-caster-zone.md).

- Select a legal permanent card in the indicated graveyard on
  announcement. Check it again before resolving. The permission
  belongs to the resolving ability's controller, and follows the
  card that actually reached exile. It is public by default.
- The script's short-lived imprint is cleared at the end of this
  chain. The permission it created lasts independently, even if
  the original source leaves. Moving the card ends that permission.
  Exiling the same physical card again creates a new object.
- Playing a card still requires normal timing, a remaining land
  play for land faces, and the usual costs for spells. Check any
  applicable cost reduction at cast time.
