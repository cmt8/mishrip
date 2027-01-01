# D-2625. Scaling damage to an enchanted player

[CR 120.3a,f, 303.4a,c, 614.1a, 614.5, 616.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- A player Aura modifies damage to the player it currently enchants.
  Control of the Aura and control of the damage source are separate
  from this relationship. The Aura does not affect damage dealt to a
  permanent the enchanted player controls.
- Apply each applicable replacement at most once to an event. The
  affected player chooses the order when prevention and a damage
  multiplier compete. The modified damage is dealt by the original
  source, including for lifelink.
- Loss of life without damage does not invoke a damage replacement.
  If the Aura leaves before the damage event, its replacement is gone.
