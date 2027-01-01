# D-2503. Fixed limits on noncreature spells

[CR 101.2, 107.3, 118.9d, 202.3e, 601.2b, 601.2e, 601.3a, 601.3e](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* Test the spell as proposed, using the face and spell types that apply on the stack. A creature spell is exempt even if it has additional types.
* For noncreature spells the tightest applicable upper bound controls. Each X in the mana cost contributes its announced value. The caster cannot announce an X that violates the bound. Discounts, free casts and alternative costs leave the mana value unchanged.
* A separate restriction on X symbols forbids a noncreature spell containing X even if the announced value would be zero.
