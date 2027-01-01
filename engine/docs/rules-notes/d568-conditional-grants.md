# D-568 — Conditions on abilities and their instructions

See [casting prohibitions](d109-cast-and-activation-rules.md),
[layer six](613-layers.md), [power comparisons](d305-greatest-power.md)
and [CR 113.6, 301.5, 611.3, 613.1f, 613.11, 615.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* A prohibition that names both a turn and the source's attachment
  applies only while both are true. Check the source's controller
  and its host separately. The host need not share that controller.
* An Equipment can grant its host a prevention ability along with
  keywords in layer six. Measure life for the Equipment's controller.
  Check prevention when damage would be dealt. Losing abilities
  after the grant removes it like the other granted abilities.
* A conditional instruction on a trigger is tested at resolution.
  Requiring a creature and comparing the greatest power among yours
  with that among all others asks whether a creature you control is
  tied for or has the greatest power, even at negative values.

Forge StaticAbility.checkConditions tests Condition and IsPresent
separately. StaticAbilityContinuous distinguishes AddKeyword from
AddHiddenKeyword. A prevention ability granted by the former belongs
to the recipient.
