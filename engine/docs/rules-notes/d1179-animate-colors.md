# D-1179 Adding colors to animated permanents

[CR 105.2–3, 205.1b, 611.2a–c and 613.1d–g](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See [Forge Animate](../forge/effects.md#17-animate--920-cards-1053-lines--animateeffect-base-animateeffectbase).

- Apply type changes before colors, then granted abilities before power and toughness adjustments. Keep colored objects' previous colors only for an explicit addition. A colorless object has no colors to retain. Making something all colors yields exactly the five colors.
- AnimateEffectBase adds colors by default. Some scripts for lands omit OverwriteColors even though the text retains only types. Require an explicit addition to other colors for the default path with named colors. Decline unverified changes, dynamic choices and contradictory options.
- Determine affected objects on resolution. Recheck continuous grants that depend on the changed colors and types. Expiration at cleanup removes the temporary change.
