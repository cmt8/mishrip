# D-170. Following an Aura when the enchanted permanent leaves

CR effective 2026-11-06. Existing texts in [zone changes](400-hidden-information.md),
[triggers](d100-this-turn.md), [Auras](303-auras-613-control.md), and
[double-faced cards](712-double-faced-cards.md).

> 400.7f Abilities that trigger when an enchanted permanent leaves the battlefield can find the new object that each Aura enchanting that permanent became in its owner’s graveyard if it was put into that graveyard at the same time the enchanted permanent left the battlefield. It can also find the new object that each Aura enchanting it became in its owner’s graveyard as a result of being put there as a state-based action for not being attached to a permanent. (See rule 704.5m.)

> 603.10a Some zone-change triggers look back in time. These are leaves-the-battlefield abilities, abilities that trigger when a player sacrifices a permanent, abilities that trigger when a card leaves a graveyard, and abilities that trigger when an object that all players can see is put into a hand or library.

> 704.5m If an Aura is attached to an illegal object or player, or to nothing, that Aura is put into its owner’s graveyard.

The triggering source needs its attachment before the batch even if the Aura
left in the same batch. The trigger can follow two different objects. For the
permanent itself keep using its ordinary zone-change reference (603.6c). For
the Aura capture the specific new graveyard object either during the same
event or when resolving the unattached Aura state-based action before stacking
pending abilities. Check the final zone after replacements. Destroying the
Aura in a separate effect before state-based actions does not qualify. Further
zone changes break either link (400.7), even if the card later returns to the
same graveyard. “Your graveyard” also requires ownership.

> 303.4f If an Aura is entering the battlefield under a player’s control by any means other than by resolving as an Aura spell, and the effect putting it onto the battlefield doesn’t specify the object or player the Aura will enchant, that player chooses what it will enchant as the Aura enters the battlefield. The player must choose a legal object or player according to the Aura’s enchant ability and any other applicable effects.

> 712.11a If a spell or ability puts a double-faced card onto the battlefield “transformed” or “converted,” it enters the battlefield with its back face up. If a player is instructed to put a card that isn’t a double-faced card onto the battlefield transformed or converted, that card stays in its current zone.

Use ordinary entry handling for the actual entering face. For an Aura the
entering controller chooses what it enchants without targeting, and it stays
in the graveyard when no legal choice exists (303.4g). For a transformed
non-Aura permanent no attachment is needed. The departed permanent's last
controller can differ from both its owner and the Aura's owner.

## Related returns from a graveyard

> 400.7e Abilities that trigger when an object moves from one zone to another (for example, “When this Aura is put into a graveyard from the battlefield”) can find the new object that it became in the zone it moved to when the ability triggered, if that zone is a public zone.

- [CR 602.2, 608.2h](601-casting-602-activating-605-mana.md) and
  [CR 113.7a](d108-protection.md). The activation cost is paid before
  resolution and the ability can resolve after its source moved. An
  ability of a card in the graveyard returning itself to the battlefield
  can only move that same object from the graveyard. A dies trigger
  returning that card can use the new object as described above.
- [CR 800.4b](800.4-leaving-the-game.md). “If an object would be put
  onto the battlefield or onto the stack under the control of a player
  who has left the game, that object remains in its current zone.”
  A specified entering controller who left the game cannot default
  to the card's owner.
