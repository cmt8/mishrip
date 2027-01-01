# D-358 — Auras enchanting creature cards and returning them

[Comprehensive Rules effective 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See the notes on [Auras](303-auras-613-control.md), [attachments](d114-attach.md),
[delayed triggers](603-delayed.md), [tracking moved cards](608.2c-400.7j-those-cards.md)
and [resolution](608-resolution.md). Paraphrases follow.

* CR 303.4a–g, 608.3b and 702.5a,c. An Aura spell targets an object
  permitted by its enchant ability. This can be a creature card in any
  graveyard. When entering without being cast, its incoming controller
  chooses a legal object without targeting. The Aura stays where it is
  if none is available. A graveyard card's protection ordinarily doesn't
  function in that zone (CR 113.6).
* CR 603.4, 608.2a and 400.7. An intervening condition that requires the
  source on the battlefield checks the very same object twice. Neither
  last known characteristics nor a returned incarnation can satisfy it.
  Countering the trigger leaves the original enchant ability intact.
* CR 608.2c, 611.2a, 613.1d,f, 704.4. Make the stated persistent changes
  to the source before putting the card onto the battlefield. The old
  enchant restriction goes away, or a regular enchantment becomes an
  Aura. The new restriction allows only a creature returned this way.
  State-based actions don't interrupt this transition.
* CR 400.7j, 701.3, 702.16c. Follow the move to its actual new battlefield
  object. Attachment to this object doesn't target. Protection can
  prohibit attachment even when it didn't prohibit returning the card.
  The unattached or illegally attached Aura goes to its owner's graveyard
  at the next check (CR 704.5m), triggering the delayed ability if created.
* CR 603.7, 603.10a and 701.21. A delayed ability watches for the original
  source to leave for any zone. It uses the controller of the resolving
  trigger that created it and survives loss of the Aura's abilities. It
  goes onto the stack once. The same returned permanent's controller at
  resolution sacrifices it. It need no longer be a creature. Subsequent
  zone changes break that reference, even if the card has returned.

Forge's CardProperty.java (StrictlySelf, IsRemembered), ChangeZoneEffect.java
(GainControl, RememberChanged), AnimateEffect.java (Keywords, RemoveKeywords),
AttachEffect.java and DelayedTriggerEffect.java (RememberObjects) encode the
link as several dependent instructions. Compile only a complete chain including
its leave cleanup. Engine object identity scopes the memory to that incarnation.
