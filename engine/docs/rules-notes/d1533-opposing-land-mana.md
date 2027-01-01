# D-1533. Cost reduction based on lands that could produce a mana type

CR 106.1b, 106.7 and 601.2f–h apply. Use the current mana abilities of lands an opponent controls, including granted and intrinsic abilities. Evaluate production and applicable replacements independently of whether a mana ability can be activated, its activation cost paid, or the mana spent on this spell.

* Each land contributes at most one generic discount. Ignore a land's tapped status. Being able to produce any color does not include colorless.
* Follow reflection using the land controller's own board. A cycle with no source for the type cannot produce it. Keep a fresh visited set for each root so that two lands that reflect the same source both count.
* Compute the total after announcement and before paying. Do not change the price while paying. Retain colored requirements, minimum costs and other reductions.
* Restrict this to a spell's own generic reduction from a count of opposing lands able to produce the specified mana type. It does not grant a general-purpose selector for use while evaluating other lands' mana abilities.
