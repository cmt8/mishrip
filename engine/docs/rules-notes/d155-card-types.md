# D-155 — Setting card types and removing correlated subtypes

Use the [November 6, 2026 Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the extracts linked below.

- [CR 205.1a–b, 205.3m, 702.73a](d119-type-setting.md). Setting
  card types normally replaces the current set. Instant and sorcery
  are retained. Explicit retention or the artifact creature exception
  in 205.1b can instead make a type additive. The effect's actual
  wording decides. Changing card types does not remove supertypes,
  marks, counters or damage. A subtype stays only while some remaining
  type supports it. A God that ceases to be a creature thus normally
  ceases to be a God, contrary to the old test identified by D-119.
  Keeping Kindred preserves its creature types. Replacing the creature
  types removes all the old ones, including those from changeling.
- [CR 205.3d, 205.3g–m, 205.3q](205.3-subtypes.md). Artifact,
  enchantment, land, planeswalker and battle each have their own sets
  of subtypes. Instant and sorcery share spell types. Creature and
  kindred share creature types. An unsupported subtype cannot be
  granted. CR 205.4 preserves supertypes, including World, unless
  changed expressly. [CR 704.5k](704-sba.md) still applies to a world
  permanent whose card types have changed.
- [CR 613.1d, 613.3, 613.6–8](613-layers.md). Apply this in layer 4,
  after characteristic-defining abilities. Re-evaluate dependencies in
  this layer, then apply the same effect to the same set later in
  layers 5, 6 and 7 as appropriate. [CR 208.3](d119-type-setting.md)
  leaves noncreature permanents without power or toughness.
- [CR 301.5, 303.4, 704.5m–p](d114-attach.md). Check an Aura or
  Equipment as it is now. An illegal Aura goes to the graveyard.
  Equipment on a noncreature detaches. A former attachment that is
  neither Aura nor Equipment also detaches. Losing an attachment
  subtype differs from losing the ability used to attach.
- [CR 305.7](d119-type-setting.md) is a distinct rule for setting a
  land's subtype to a basic land type. It removes the old land
  subtypes and abilities derived from the land's own text, earlier
  land types and copy effects, and gives the corresponding mana
  ability. Abilities from other effects remain. [CR 614.12](614.12-enters-tapped-unless.md)
  also requires prospective battlefield effects when determining
  replacement effects of a land entering.

Forge's AddType and Types are additions unless paired with a removal
flag. RemoveCardTypes, RemoveCreatureTypes and RemoveLandTypes operate
on different sets. Do not infer replacement from an addition alone.
