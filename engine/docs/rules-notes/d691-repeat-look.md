# D-691. Repeated private looks with life payment

[CR 118.3, 119.4, 401.4, 608.2, 701.20e, 701.24b, 701.24e, 704.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and the [Lim-Dûl's Vault rulings (2007-09-16)](https://mtg.wtf/card/c13/197/Lim-Duls-Vault).

* The controller looks at the top cards privately in their current
  order. The decision to continue is optional. Pay only when legal.
  Even a short library does not remove this choice. A player can pay
  their last point of life before state-based actions are checked.
* After a payment put all of those cards on the bottom in the chosen
  order. Look again at the new top group, which can overlap the first
  group. Each order and look is private, including across saves.
* At the end, even after zero payments, shuffle the rest of the library
  and arrange the last group on top. Only the rest is randomized.
  Emit the shuffle even with fewer than two remaining cards. Neither
  looking nor ordering is a zone change, search, scry or draw.
