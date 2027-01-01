# D-1116 — A targeted opponent may prevent a death return with life

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
111.7–8, 118.12, 119.4, 400.7e, 603.3d, 603.10a, 608.2b–d,
704.5d, 903.9a. See the
[Journey into Nyx release notes, Athreos](https://media.wizards.com/2026/downloads/JOU_Release_Notes/EN_MTGJOU_RELEASENOTES.pdf#page=5).

* Check the creature's owner immediately before death, regardless
  of control. A token dying also triggers the ability.
* Choose the opposing player on stacking. The card that went to
  the graveyard is identified by the event. It is not a target.
  Without a legal opponent there is no return, including when
  the sole target becomes illegal before resolution.
* Offer the life payment to that player on resolution even if a
  token ceased to exist or the card has left the graveyard.
  A player may pay exactly their remaining life. A player who
  cannot pay must decline. Only a nonpayment and the continued
  presence of that same graveyard object allow the return.

Invented games in `tests/forge_opponent_life_return.rs`.
