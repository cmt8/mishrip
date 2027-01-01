# D-158 — Resolving effects that set entering characteristics

Use the [November 6, 2026 Comprehensive Rules, CR 611.2e](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
When an instruction puts a nontoken permanent onto the battlefield and
states what it “is” or “has” or that it lacks a characteristic, that
continuous effect applies simultaneously with entry. “Becomes” and
“gains” apply after entry. Distinguish these before compiling a script
that sets characteristics on a zone change.

- [CR 611.2a, 611.2c](611.2-lasting-effects-615-prevention.md) and
  [CR 613.1d–g, 613.7n, 613.8](613-layers.md). The resolution's
  effect has a fixed recipient, the new permanent, and a timestamp
  after that permanent’s own static abilities. It keeps affecting that
  object even if the source goes away. A later zone change makes a
  different object (CR 400.7).
- [CR 614.12](d167-entering-abilities.md). Test replacement effects
  using those entering characteristics, including ability loss. An
  event redirected elsewhere never gets a battlefield effect.
  Triggers see the entering permanent that way too (CR 603.6a).
- [CR 205.1a and 205.3d](d155-card-types.md). A new artifact or
  enchantment may lose creature types. Adding a creature type requires
  creature or kindred. CR 105.3 keeps existing colors when the text says
  “in addition”. CR 707.2 excludes these continuous effects from
  copiable values. The effect still applies to an object that itself
  enters as a copy.
- An Aura requires its own handling on entry ([CR 303.4f](d114-attach.md)).
  A transformation into an Aura and new enchant ability cannot be
  approximated by adding ordinary creature keywords.

Forge's ChangeZone StaticEffect points to a Mode Continuous record
for Card.IsRemembered. It describes the moved objects in this
instruction, independently of later links using RememberChanged.
