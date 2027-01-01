# Mana that can't cast a nonartifact spell (D-154)

- [CR 111.10h, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
  and the [Brothers' War release notes](https://magic.wizards.com/en/news/feature/the-brothers-war-release-notes).
  A Powerstone's tap ability makes one colorless mana. Its token type
  doesn't require it to enter tapped. Read that from the creating effect.
- [106.4, 106.6, 118.3, 601.2g–h, 602.2b, 605.3a–b](605-mana-abilities-costs-and-yields.md).
  The restriction concerns what the player spends this particular mana
  on. An artifact creature spell qualifies. So does any activation
  or payment while resolving an ability. This includes activating
  a mana ability in the course of casting a nonartifact spell. The
  mana that ability produces has its own restrictions.
- [712.8b–c](712-double-faced-cards.md). Use the face actually being
  cast. Apply the same test while planning a cast and when spending
  mana already in the pool.
- [106.12a](d102-what-mana-abilities-make.md) and
  [106.6](d110-mana-riders.md). Mana added by a separate triggered
  ability keeps its own properties. Preserve choices about spending
  mana of the same type that confers other benefits.

See [Forge Mana](../forge/effects.md) and the invented tests in
`crates/harness/tests/forge_powerstone.rs`.
