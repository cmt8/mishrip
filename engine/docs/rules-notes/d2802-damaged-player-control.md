# D-2802. Give the damaged player control before the trigger pays its controller

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt) and [Kain, Traitorous Dragoon](https://mtg.wtf/card/fin/105/Kain-Traitorous-Dragoon). No card-specific ruling was listed for an intervening control effect.

- CR 109.5, 603.3a and 608.2c. The controller of the trigger keeps the draw, tapped tokens and life loss even after the recipient gains control of the source. Use the amount of damage actually dealt for each instruction. A replacement changing the number of cards drawn or tokens created cannot change the other amounts.
- CR 118.3, 118.12, 400.7, 611.2a, 613.1b and 800.4a. Begin the mandatory payment only with the same battlefield object and a player still in the game. A second control effect can still apply when that player already controls the object. It gets its own timestamp and persists when a prior temporary control effect expires. The condition tests whether payment began, so a separate change-of-controller event is unnecessary.
- CR 110.5b and 701.7. Tapped tokens enter that way for the ability controller. Each token still uses the ordinary creation path and its replacements.
