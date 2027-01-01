# D-1076 Targeting as though a player or permanent lacked hexproof

[CR 115, 601.2c, 603.2, 608.2b, 609.4, 611.2c, 611.3, 702.11 and 702.21](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* Treat a matching player or permanent as lacking all variants of
  hexproof only for the targeting check. The permission does not
  defeat shroud or protection. A permission limited to spells and
  abilities you control checks the targeting object's controller.
* Check the current battlefield and lasting effects both at selection
  and resolution. If the permission expires the sole target can become
  illegal. A turn-long permission covers new creatures as well.
* Ward is a triggered ability. A rule suppressing ward doesn't remove
  ward or counter a trigger already on the stack. Use the keyword's
  own event for printed, granted and intrinsic ward. Test the current
  creature type and controller as a target is acquired.
* Forge `IgnoreHexproof` and `DisableTriggers` are independent.
  Only support the stated target classes, activator, duration and
  battlefield scope. Tests are in `forge_target_through_hexproof`.
