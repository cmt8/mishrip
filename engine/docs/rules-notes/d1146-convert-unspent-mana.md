# D-1146 Replacing loss of unspent mana with a change of type

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [release notes on unspent mana](https://magic.wizards.com/en/news/feature/avatar-the-last-airbender-release-notes).
See [keeping unspent mana](d502-unspent-mana.md).

- CR 106.4, 500.5, 703.4q. At the end of each step or phase,
  durations ending there expire before the player's pool empties.
  Firebending mana lasts through combat (CR 702.189a). At the end
  of combat, it is subject to the normal loss and replacements.
- CR 101.2, 614.6, 616.1. Existing permissions that keep some
  mana remove it from the loss. For each remaining pool loss,
  its owner chooses among competing conversions. Replacing the
  loss changes all mana in that event. Nothing is left to lose
  in a second replacement. Apply the rule anew at each boundary.
- CR 106.6, 106.12. Conversion preserves each unit's source,
  restrictions and riders. It adds no mana and triggers no mana
  abilities. A player starts losing mana again at the next boundary
  after the replacement source leaves the battlefield.
- CR 611.3, 613. Unspent mana includes colorless and restricted
  mana. Riders on unrestricted units do not count a second time.

Forge `LoseMana` here covers a battlefield replacement changing
the controller's unspent mana to one fixed type. Tests use
invented cards in `forge_convert_unspent_mana.rs`.

- CR 101.4. Collect replacement choices in APNAP order, then apply all
  pool changes together. Keep the established seat order for the
  public records of simultaneous losses and conversions.
