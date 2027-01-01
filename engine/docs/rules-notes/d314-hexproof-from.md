# Hexproof from a quality and uncounterable spells (D-314)

[Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[protection source information](d108-protection.md) and
[keyword loss](d310-animate-loss.md). Paraphrases follow.

- CR 702.11a–h. Apply a variant only to opposing spells of the
  given quality and abilities opponents control from such sources.
  Each quality creates an independent hexproof ability. A test
  for hexproof finds all variants. Losing hexproof removes all of
  them. Hexproof only affects targeting.
- CR 113.7a, 608.2b. Recheck target legality on resolution. Use
  the spell itself or the source of the ability, including last
  known information after it leaves.
- CR 611.2c. A spell giving permanents abilities sets its list
  of recipients once. A rule that stops spells controlled by the
  player from being countered continues to apply to later spells
  until expiry.
- CR 101.2, 701.6a and 614.17. A counterspell can still target
  such a spell. It cannot counter it. Losing all legal targets
  still stops a targeted spell from resolving.

See `forge_hexproof_from.rs` for game, replay and rejection tests.
