# D-107 part 4 — Branch: "if X, A. Otherwise, B"

- **Source:** Comprehensive Rules effective **November 6, 2026** (local `docs/rules/MagicCompRules.txt`, not committed).
- **Used by:** `Effect::IfElse { test, then, otherwise }`, compiled from Forge's `Branch` (`BranchConditionSVar$`, `BranchConditionSVarCompare$`, `TrueSubAbility$`, `FalseSubAbility$`).

## Verbatim text

> 608.2c The controller of the spell or ability follows its instructions in the order written. However, replacement effects may modify these actions. In some cases, later text on the card may modify the meaning of earlier text (for example, “Destroy target creature. It can’t be regenerated” or “Counter target spell. If that spell is countered this way, put it on top of its owner’s library instead of into its owner’s graveyard.”) Don’t just apply effects step by step without thinking in these cases—read the whole text and apply the rules of English to the text.
>
> 608.2h If an effect requires information from the game (such as the number of creatures on the battlefield), the answer is determined only once, when the effect is applied. If the effect requires information from a specific object, including the source of the ability itself, the effect uses the current information of that object if it’s in the public zone it was expected to be in; if it’s no longer in that zone, or if the effect has moved it from a public zone to a hidden zone, the effect uses the object’s last known information. See rule 113.7a. If an ability states that an object does something, it’s the object as it exists—or as it most recently existed—that does it, not the ability.
>

## What the engine takes from it

- **The instructions are followed in order, and the text sets what happens (608.2c)**: "If [condition], [A]. Otherwise, [B]" is one decision: the condition is looked at when the instruction is reached, and exactly one of A and B is done. 608.2h: a count the effect needs is answered once, when the effect is applied. So the engine counts the condition once and then runs one half; it never looks again.
- **Why not two opposite `If`s.** The cards that already compile "instead"/"otherwise" as two opposite conditions (Withering Curse: "if exactly 0 … then if 1 or more …"; Rumor Gatherer: "if not 2 … then if exactly 2 …") count the condition twice, at two moments. They agree with one decision only when nothing between them changes the count. A half that changes what the condition counts ("if you control a creature, destroy your creatures. Otherwise, gain 5 life") makes the second look different from the first: the second `If` would find no creature and gain the 5 life as well. `IfElse` is exact; the two-condition form is exact only where the first half can't change the count. They are left as they are (a card that compiles stays what it was): proposed to move them to `IfElse` when next touched.
- **Halves are whole chains** (their own `SubAbility$` links), then the Branch's own `SubAbility$` follows whichever half happened (Forge `BranchEffect` resolves the half, then the chain goes on).

## Forge's reading (for the compiler)

`BranchEffect.resolve`: `svarValue` is `calculateAmount(BranchConditionSVar)`, `operand` the compare's number (default `GE1`); true: `TrueSubAbility`, else `FalseSubAbility` (either may be missing); `AbilityUtils.resolve(sub)`. Built: exactly that, for a condition on an amount the engine counts (`self.expr`): `Effect::IfElse` with both halves; with only one half a plain `Effect::If` (only a false half: the opposite comparison — `GE n` becomes `LE n-1`, `EQ` becomes `NE` —, counted the same way, once). Not built, named: a Branch with `ValidTgts$`/`Defined$` of its own (`Branch:ValidTgts`, `Branch:Defined`), a half that records anything about the chain — a target, a moved target, a note, the chain's X, a countered spell — (`Branch:a half that targets, notes or sets X`), no half at all (`Branch:no half`), a false half whose opposite condition can never hold (`Branch:a half that never happens`, `GE0`), a condition that is not a count (`BranchConditionSVar$` of other kinds).
