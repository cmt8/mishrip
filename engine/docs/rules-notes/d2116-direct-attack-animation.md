# D-2116 — Changing a creature controlled by a directly attacked player

[CR 205.1a, 508.3e, 509.1b, 603.3d, 608.2b, 611.2a, 613.1d](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [November 8, 2024 rulings](https://mtg.wtf/card/j25/49/Gornog-the-Red-Reaper).

- Group qualifying attackers per directly attacked player. Select a
  creature that player controls when putting each trigger on the
  stack. Never substitute a planeswalker’s controller or a battle’s
  protector. Recheck control when resolving.
- The layer-four effect removes existing creature types, then adds
  the new type. It lasts while the same object remains. Keep other
  subtypes and abilities. Count creatures with the new type as the
  state changes. Apply blocking restrictions when declaring blockers.

See `tests/forge_direct_attack_animation.rs`.
