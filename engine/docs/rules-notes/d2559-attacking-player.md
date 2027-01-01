# D-2559. The player a triggered attacker is attacking

CR 109.5, 303.4e, 508.1, 508.7, 608.2h. An ability of the
attachment resolves for its own controller. The attacking
creature is the event subject, even if the attachment moves.
Check the player it is attacking on resolution. An attack on a
planeswalker or battle does not count, even when the defending
player is an opponent. If the creature is still on the battlefield
but was removed from combat, the test fails. Use its current
controller for any life loss.

For a departed creature use the last attack, including a reselected
destination, and the controller recorded before it left. Preserve
the original declaration for rules which refer specifically to it.
An optional extension records a new destination only if the latest
defending player and the declaration cannot reconstruct it, such as
a change to a planeswalker. In that case an old replay paused after
the attacker left can have a different state hash. Historical saves
lack that detail. Otherwise preserve the existing wire layout.

CR 303.4i, 608.2b. An illegal target prevents the trigger from
resolving. Even a legal target must be enchantable by the incoming
Aura for that token to be created. See also the
[release notes](https://media.wizards.com/2026/downloads/SOS_Release_Notes_FwhcBWdFIE/EN_MTGSOS_ReleaseNotes_20260410.pdf#page=85).
