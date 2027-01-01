# CR 605, 106, 607: what mana abilities make (D-102)

- **Source:** Comprehensive Rules effective **November 6, 2026** (local `docs/rules/MagicCompRules.txt`, not committed). Every number below checked against this edition.
- **Earlier:** `605-mana-abilities-costs-and-yields.md` (D-066).

## Verbatim text

> 605.1a An activated ability is a mana ability if it meets all of the following criteria: it doesn’t require a target (see rule 115.6), it could add mana to a player’s mana pool when it resolves, it’s not a loyalty ability (see rule 606, “Loyalty Abilities”), and its cost and effect don’t move any card to or from a library. Do not take into account replacement effects that may apply, other than self-replacement effects, when evaluating these criteria.
>
> 605.1b A triggered ability is a mana ability if it meets all of the following criteria: it doesn’t require a target (see rule 115.6), it triggers from the activation or resolution of an activated mana ability (see rule 605.1a) or from mana being added to a player’s mana pool, and it could add mana to a player’s mana pool when it resolves.
>
> 605.3b An activated mana ability doesn’t go on the stack, so it can’t be targeted, countered, or otherwise responded to. Rather, it resolves immediately after it is activated. (See rule 405.6c.)
>
> 605.4. Triggered mana abilities follow all the rules for other triggered abilities (see rule 603, “Handling Triggered Abilities”), with the following exception:
>
> 605.4a A triggered mana ability doesn’t go on the stack, so it can’t be targeted, countered, or otherwise responded to. Rather, it resolves immediately after the mana ability that triggered it, without waiting for priority.
>
> 605.5a An ability with a target is not a mana ability, even if it could put mana into a player’s mana pool when it resolves. The same is true for a triggered ability that could produce mana but triggers from an event other than activating a mana ability, or a triggered ability that triggers from activating a mana ability but couldn’t produce mana. These follow the normal rules for activated or triggered abilities, as appropriate.
>
> 106.6. Some spells or abilities that produce mana restrict how that mana can be spent, have an additional effect that affects the spell or ability that mana is spent on, or create a delayed triggered ability (see rule 603.7a) that triggers when that mana is spent. This doesn’t affect the mana’s type.
>
> 106.6a Some replacement effects increase the amount of mana produced by a spell or ability. In these cases, any restrictions or additional effects created by the spell or ability will apply to all mana produced. If the spell or ability creates a delayed triggered ability that triggers when the mana is spent, a separate delayed triggered ability is created for each mana produced. If the spell or ability creates a continuous effect or replacement effect if the mana is spent, a separate effect is created once for each mana produced.
>
> 106.7. Some abilities produce mana based on the type of mana another permanent or permanents “could produce.” The type of mana a permanent could produce at any time includes any type of mana that an ability of that permanent would produce if the ability were to resolve at that time, taking into account any applicable replacement effects in any possible order. Ignore whether any costs of the ability could or could not be paid. If that permanent wouldn’t produce any mana under these conditions, or no type of mana can be defined this way, there’s no type of mana it could produce.
>
> 106.12. To “tap [a permanent] for mana” is to activate a mana ability of that permanent that includes the {T} symbol in its activation cost. See rule 605, “Mana Abilities.”
>
> 106.12a An ability that triggers whenever a permanent “is tapped for mana” or is tapped for mana of a specified type triggers whenever such a mana ability resolves and produces mana or the specified type of mana.
>
> 106.12b A replacement effect that applies if a permanent “is tapped for mana” or tapped for mana of a specific type and/or amount modifies the mana production event while such an ability is resolving and producing mana or the specified type and/or amount of mana.
>
> 607.2d If an object has an ability printed on it that causes a player to “choose a [value]” and an ability printed on it that refers to “the chosen [value],” “the last chosen [value],” or similar, those abilities are linked. The second ability refers only to a choice made as a result of the first ability.
>
> 607.5a If an object gains an ability that refers to a choice, but either (a) doesn’t copy that ability’s linked ability or (b) does copy the linked ability but no choice is made for it, then the choice is considered to be “undefined.” If an ability refers to an undefined choice, that part of the ability won’t do anything.

## Part 1: amounts and kinds (what the tests check)

1. **Counted amounts (605.3b).** A mana ability resolves as soon as it is activated, so "Add {C}
   for each charge counter on this", "{G} for each creature card in your graveyard", "X mana in
   any combination of colors, where X is …" are counted then. The payment planner counts them
   before paying (D-066): only amounts that paying with mana abilities can't change are
   compiled (`card_db::mana_countable`): permanents counted without asking whether they are
   tapped (tapping is what paying does), counters on the source unless its own cost removes
   some, cards in graveyards or hands, devotion, domain, players. Not life (life is paid), not
   "tapped/untapped" counts, not the source's power (not counted by static amounts yet), and
   none of these with a sacrifice in the ability's own cost.
2. **The chosen color (607.2d, 607.5a).** "Add one mana of the chosen color" reads the color
   chosen as that permanent entered (`GameObject::chosen`); "Add {B} or one mana of the chosen
   color" offers both. With no color chosen (a copy that never chose, 607.5a) only the printed
   part adds anything.

## Part 2: triggered mana abilities and reflected colors (what the tests check)

3. **Triggered mana abilities (605.1b, 605.4a, 106.12, 106.12a).** "Whenever enchanted land /
   a Swamp you tap / a land is tapped for mana, [its controller / you / that player] adds an
   additional …" is a mana ability: no target, triggered by a mana ability's resolution, it
   adds mana. It triggers when a mana ability with {T} in its cost of a matching permanent
   resolves and makes mana (106.12, 106.12a), and resolves right after it — no stack, no
   priority (605.4a). "Whenever you tap" — only the ability's controller tapping it. What it
   adds: fixed mana, one mana of any color, mana in any combination of colors, one mana of the
   chosen color (607.2d), or "one mana of any type that land produced" (106.12a: a type the
   land's ability just made; with several types made, the player chooses among them). A type
   to choose is chosen by the player who gets it as it resolves; while paying, only a type that
   keeps the cost payable.
4. **Not mana abilities (605.5a).** A "whenever … is tapped for mana" ability that doesn't add
   mana (it deals damage, makes a token) is an ordinary triggered ability; not built.
5. **The payment planner counts it.** The mana a permanent's tapping triggers for the player
   is part of what tapping it makes. Exact where it can be said as units or as "more of the
   one type it made" (all but two narrow cases, which are left uncounted: several mana of one
   chosen type plus mana of another type; mana of chosen types plus "any type it produced").
6. **"One mana of any color among [permanents]"** (Mox Amber): the colors those permanents have
   now — not 106.7's "could produce".

