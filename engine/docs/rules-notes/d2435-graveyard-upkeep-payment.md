# D-2435 — Graveyard upkeep with payment

[CR 108.4a, 113.6k,m, 113.7a, 118.3, 118.12, 400.7, 603.3d, 603.4, 608.2a–c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
Checked the conditions and costs on [Genesis](https://mtg.wtf/card/jud/117/Genesis),
[Master of Death](https://www.mtg.wtf/card/mh2/205/Master-of-Death),
[Pyre Zombie](https://www.mtg.wtf/card/dmr/194/Pyre-Zombie)
and [Gigapede](https://mtg.wtf/card/vma/214/Gigapede).

- A graveyard card uses its owner for control. At the beginning of
  that player's upkeep, check the exact source in their graveyard.
  An intervening condition about that object must be checked again
  on resolution. A card that leaves and comes back has a new identity.
- Put the triggered ability on the stack even if the owner has no
  resources to pay yet. When targeting, choose an eligible card from
  that graveyard now. The source can itself be an eligible target.
- Resolve only if the source condition still holds and any sole target
  is still legal. Offer the single optional cost at this point. Paying
  in full returns the indicated card. Declining leaves it in place.
  An instruction to return the source itself need not target it.
