//! D-2338. See docs/rules-notes/d2338-targeted-spell-exchange.md.
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::controller_of, player_view,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Trial Switch";
const SWITCH:&str="Name:Trial Switch
ManaCost:0
Types:Instant
K:Split second
A:SP$ Pump | TargetType$ Spell | TgtZone$ Stack | ValidTgts$ Card.nonCreature | ImprintCards$ TargetedSource | SubAbility$ Mark | SpellDescription$ Text.
SVar:Mark:DB$ Pump | ValidTgts$ Creature | RememberObjects$ ThisTargetedCard | SubAbility$ Note
SVar:Note:DB$ Pump | RememberObjects$ RememberedController | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ Give
SVar:Give:DB$ GainControl | Defined$ Remembered.Creature | NewController$ ImprintedController | ConditionDefined$ Imprinted | ConditionPresent$ Card | SubAbility$ Take
SVar:Take:DB$ ControlSpell | Mode$ Gain | Defined$ Targeted | NewController$ Player.IsRemembered | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ Pick
SVar:Pick:DB$ ChangeTargets | Defined$ Targeted | Chooser$ ImprintedController | Optional$ True | ConditionDefined$ Imprinted | ConditionPresent$ Card | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True
Oracle:Text.";
const FOX: &str = "Name:Trial Runner\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:Text.";
const FLEET: &str = "Name:Trial Fleet\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nT:Mode$ BecomesTarget | ValidTarget$ Card.Self | TriggerZones$ Battlefield | Execute$ Leave | TriggerDescription$ Text.\nSVar:Leave:DB$ Sacrifice | Defined$ Self\nOracle:Text.";
const ROCK: &str = "Name:Trial Lapis\nManaCost:0\nTypes:Artifact\nOracle:Text.";
const BOLT: &str = "Name:Trial Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Opponent | NumDmg$ 3 | SubAbility$ Read | SpellDescription$ Text.\nSVar:Read:DB$ Draw\nOracle:Text.";
const DENY: &str = "Name:Trial Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn scene(owner: PlayerId, fox: &str, spell: &str, split: bool) -> (Script, ObjectId) {
    let switch = if split {
        SWITCH.into()
    } else {
        SWITCH.replace("K:Split second\n", "")
    };
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&switch, FOX, FLEET, ROCK, BOLT, DENY], &[]),
        2338,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 7);
    }
    let id = sc.card(owner, Battlefield, fox);
    sc.card(A, Hand, spell);
    sc.cards(B, Hand, &[NAME, "Trial Denial"]);
    (Script::new(sc.build()), id)
}
fn exchange(s: &mut Script, fox: ObjectId) -> ObjectId {
    s.cast("Trial Spark").target_player(C);
    let spell = s.st.stack[0].id;
    s.pass().cast(NAME).target_object(spell).target_object(fox);
    spell
}
fn chooser(s: &Script, who: PlayerId, object: ObjectId) {
    assert_eq!(s.who(), who);
    assert_eq!(s.kind(), ChoiceKind::NewTarget { object, slot: 0 });
    assert!(player_view(&s.st, B).decision.is_none());
}
#[test]
fn third_party_exchange_retargets_for_the_new_controller_and_preserves_the_caster() {
    let (mut s, fox) = scene(C, "Trial Runner", "Trial Spark", true);
    let spell = exchange(&mut s, fox);
    assert!(!s.can_cast("Trial Denial"));
    s.pass_all();
    assert_eq!(controller_of(&s.st, fox), A);
    assert_eq!(s.st.stack[0].controller, C);
    assert_eq!(s.st.object(spell).arrived.cast.unwrap().by, A);
    chooser(&s, C, spell);
    // CR 115.7d. C is no longer their own opponent but may keep the old target.
    assert!(s.options().contains(&OptionDesc::Target {
        target: Target::Player(C)
    }));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_player(A).pass_all();
        assert_eq!(g.st.player(A).life, 37);
        assert_eq!(g.st.player(C).drawn_this_turn, 1);
        assert!(g.find(A, Graveyard, "Trial Spark").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn same_controller_or_departed_creature_still_permits_the_original_spell_controller_to_choose() {
    for (owner, creature) in [(A, "Trial Runner"), (C, "Trial Fleet")] {
        let (mut s, id) = scene(owner, creature, "Trial Spark", true);
        let spell = exchange(&mut s, id);
        if owner == C {
            s.pass_all();
            assert!(s.find(C, Graveyard, creature).is_some());
        }
        s.pass_all();
        assert_eq!(s.st.stack[0].controller, A);
        chooser(&s, A, spell);
        s.target_player(B).pass_all();
        assert_eq!(s.st.player(B).life, 37);
        assert_eq!(s.st.player(A).drawn_this_turn, 1);
    }
}
#[test]
fn a_countered_spell_prevents_both_the_exchange_and_retargeting() {
    let (mut s, id) = scene(C, "Trial Runner", "Trial Spark", false);
    let spell = exchange(&mut s, id);
    s.cast("Trial Denial")
        .target_object(spell)
        .pass_all()
        .pass_all();
    assert_eq!(controller_of(&s.st, id), C);
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_permanent_spell_enters_under_its_new_controller_but_creature_spells_are_excluded() {
    let (mut s, id) = scene(C, "Trial Runner", "Trial Lapis", true);
    s.cast("Trial Lapis")
        .pass()
        .cast(NAME)
        .target("Trial Lapis")
        .target_object(id)
        .pass_all()
        .pass_all();
    let rock = s.find(A, Battlefield, "Trial Lapis").unwrap();
    assert_eq!(controller_of(&s.st, rock), C);
    assert_eq!(controller_of(&s.st, id), A);
    let (mut f, _) = scene(C, "Trial Runner", "Trial Fleet", true);
    f.cast("Trial Fleet").pass();
    assert!(!f.can_cast(NAME));
}
#[test]
fn reject_different_recipients_conditions_and_costs() {
    for bad in [
        SWITCH.replace("NewController$ Player.IsRemembered", "NewController$ You"),
        SWITCH.replace("ConditionPresent$ Card", "ConditionPresent$ Creature"),
        SWITCH.replace("TargetType$ Spell", "TargetType$ Spell.numTargets EQ1"),
        SWITCH.replace("Chooser$ ImprintedController", "Chooser$ You"),
        SWITCH.replace("Optional$ True", "Optional$ False"),
        SWITCH.replace("ClearImprinted$ True", "ClearImprinted$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
