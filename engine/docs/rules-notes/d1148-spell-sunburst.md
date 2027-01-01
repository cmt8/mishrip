# D-1148 Granting sunburst to a spell on the stack

Comprehensive Rules, November 6, 2026. See [spell grants](d881-spell-grants.md),
[sunburst](d289-sunburst.md), [triggered abilities](603-triggered-abilities.md)
and [mana abilities](601-casting-602-activating-605-mana.md).

- CR 605.3b, 601.2g–i, 603.7a–b. The tap ability creates a
  delayed trigger immediately. The next matching spell cast by
  that player this turn triggers it even if announced before mana
  production or paid from another source. A direct spell copy
  is not a cast.
- CR 400.7a, 603.3, 608.2, 613.1f. Resolve the trigger before
  the spell. Grant sunburst only if the spell is still on the
  stack. The effect follows that spell to the permanent it
  becomes. Countering the spell cannot transfer the grant.
- CR 702.44, 614.12, 616.1. Every instance applies separately.
  Count distinct colors actually spent. Use the ordinary
  sunburst test for creature or noncreature counter type.

Forge grants must reference the triggering spell and specify
sunburst as their sole change. Tests in `forge_spell_sunburst.rs`
use invented cards.
