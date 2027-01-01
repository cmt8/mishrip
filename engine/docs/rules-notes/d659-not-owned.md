# D-659. Not owned by the ability's controller

[CR 102.3, 108.3, 109.5, 110.2, 111.2, 112.2, 603.4 and 603.10a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and Forge's CardProperty.java, YouDontOwn branch.

Compare the object's owner to the ability's controller, independently of
who controls the object. In a free-for-all all other players are opponents.
A change of control does not change a card's owner. When matching a spell,
use the card's owner, even if another player has permission to cast it.
The SpellAbility property relative to the caster is a separate test
(D-875). A token's owner is its creator. A leaves-the-battlefield trigger
uses the previous battlefield, while an intervening if clause tests the
current condition again as it resolves.
