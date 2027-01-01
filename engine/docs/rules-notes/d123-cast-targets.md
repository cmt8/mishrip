# A spell that targets something (D-123)

Comprehensive Rules effective 2026-11-06. Excerpts from the checked-in extracts
[casting](601-casting-602-activating-605-mana.md),
[objects by type](d108-protection.md),
[triggered abilities](603-triggered-abilities.md) and
[spell copies](707-spell-copies.md). See also [counting casts](d080-top100.md).
Tests in `crates/harness/tests/forge_cast_targets.rs`.

> 109.2. If a spell or ability uses a description of an object that includes a card type
> or subtype, but doesn’t refer to a specific zone or include the word “card,” “spell,”
> “source,” or “scheme,” it means a permanent of that card type or subtype on the battlefield.

> 115.1a … The target(s) are chosen as the spell is cast; see rule 601.2c. (If an activated
> or triggered ability of an instant or sorcery uses the word target, that ability is
> targeted, but the spell is not.)

> 115.1b Aura spells are always targeted. An Aura’s target is specified by its enchant
> keyword ability (see rule 702.5, “Enchant”). The target is chosen as the spell is cast;
> see rule 601.2c. An Aura permanent doesn’t target anything; only the spell is targeted. …

> 601.2a … It has all the characteristics of the card (or the copy of a card) associated
> with it, and that player becomes its controller. …

> 601.2c The player announces their choice of an appropriate object or player for each
> target the spell requires. … However, if the spell uses the word “target” in multiple
> places, the same object or player can be chosen once for each instance of the word
> “target” (as long as it fits the targeting criteria). …

> 601.2i Once the steps described in 601.2a–h are completed, effects that modify the
> characteristics of the spell as it’s cast are applied, then the spell becomes cast. Any
> abilities that trigger when a spell is cast or put onto the stack trigger at this time. …

> 603.2c An ability triggers only once each time its trigger event occurs. However, it can
> trigger repeatedly if one event contains multiple occurrences.

> 603.10. Normally, objects that exist immediately after an event are checked to see if
> the event matched any trigger conditions, and continuous effects that exist at that time
> are used to determine what the trigger conditions are and what the objects involved in
> the event look like. …

> 707.10. … a copy of a spell isn’t cast and a copy of an activated ability isn’t activated. …

## Reading

- One cast is one event, including a spell that targets the same object twice, two
  matching creatures, or both a matching player and a matching permanent. Read all
  chosen modes and all their targets. Merely affecting something doesn't qualify.
- Heroic checks the identity of the ability's source. Other filters can ask what a
  targeted permanent is and who controls it, judged after costs are paid. A creature
  card in a graveyard and a creature spell aren't creatures on the battlefield.
- A later change of targets or a copy put onto the stack doesn't cause another cast.
  As with other cast triggers, “that spell” refers to the cast spell. The triggered
  ability can have targets of its own.
- The caster controls the spell when casting it. Repeating the same controller test on
  a spell already filtered by its caster adds no restriction. A player's second spell
  this turn counts that player's casts, including this cast, even if the first spell
  was cast before the source entered the battlefield.

## Order of target and cast events

Further excerpts from [casting](601-casting-602-activating-605-mana.md),
[priority](117-priority-101.4-apnap.md), [state-based actions](704-sba.md) and
[leaving the game](800.4-leaving-the-game.md).

> 601.2c … The chosen objects and/or players each become a target of that spell. (Any
> abilities that trigger when those objects and/or players become the target of a spell
> trigger at this point; they’ll wait to be put on the stack until the spell has finished
> being cast.)

> 601.2h The player pays the total cost. …

> 117.5. Each time a player would get priority, the game first performs all applicable
> state-based actions as a single event (see rule 704, “State-Based Actions”), then
> repeats this process until no state-based actions are performed. Then triggered
> abilities are put on the stack (see rule 603, “Handling Triggered Abilities”). …

> 704.5a If a player has 0 or less life, that player loses the game.

> 800.4a When a player leaves the game, all objects (see rule 109) owned by that player
> leave the game and any effects which give that player control of any objects or players
> end. …

“Becomes the target” (D-089) checks the targets at 601.2c. “Cast a spell that targets”
waits until 601.2i. Sacrificing the targeted permanent to pay a cost can remove the
source of the latter ability between these events. Cost replacement decisions have to
finish first. A cost taking the caster to zero life still precedes a completed cast,
then the usual state-based actions and pending triggers at the next priority check.

## Checking the chosen targets

The [November 6, 2026 rules, CR 115.9b–c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
specify that a spell “that targets” something checks the current target even when
its targeting has become illegal, ignoring objects that changed zones and players
who left the game. “Targets only” counts different objects or players first. The
same object named by two target words is one distinct object. If there is only
one, check its current information as above. Compare [115.3](601-casting-602-activating-605-mana.md).

The [616.1 replacement choice](614-616-replacement-prevention.md) and
[118.9d additional costs](118.9-alternative-costs.md) can both occur before a
cast completes, including a [608.2g cast during another resolution](d103-play-permission.md).
