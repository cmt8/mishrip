# D-2443. Temporary graveyard spell permission

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [Core Set 2019 release notes](https://magic.wizards.com/en/news/feature/core-set-2019-release-notes-2018-06-22)
for Liliana, Untouched by Death.

- CR 606.3, 113.7a, 611.2a and 611.2c. Paying loyalty can remove
  the source. The ability still resolves. A rule allowing a player
  to cast spells until end of turn applies to later arrivals too.
- CR 205.3m, 601.2 and 601.3. Match the relevant subtype, including
  kindred spells and changeling. A spell permission does not play
  lands. It neither waives costs nor alters timing.
- CR 701.17 and 608.2c,h. The mill checks the cards milled and
  applies the life changes once, regardless of how many qualified.
  A separate stat modifier counts matching permanents at resolution,
  then holds the result for the stated duration.
- Per the [Forge format notes](../forge/script-format.md), the
  Stackable flag is a hint to the AI. Verified against pinned
  EffectAi.java and EffectEffect.java. Redundant permissions do not
  limit how many matching spells can be cast.
