//! D-556. See docs/rules-notes/d556-targeted-filters.md.
use card_model::{CounterKind::PlusOne, Keyword::Flying, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KEY: &str = "Test Latch";
const TOY: &str = "Test Clock Dove";
const CAT: &str = "Test Stray";
const CLEAN: &str = "Test Polish";
const MARK: &str = "Test Makers Mark";
const GIFT: &str = "Test Sky Gifts";
const POLISH:&str="Name:Test Polish
ManaCost:0
Types:Sorcery
A:SP$ Untap | ValidTgts$ Artifact,Creature | SubAbility$ Bonus | SpellDescription$ Text.
SVar:Bonus:DB$ PutCounter | Defined$ Targeted.Artifact+Creature | CounterType$ P1P1 | CounterNum$ 2
Oracle:Untap target artifact or creature. If it's an artifact creature, put two +1/+1 counters on it.";
const EMBLEM:&str="Name:Test Makers Mark
ManaCost:0
Types:Sorcery
A:SP$ Effect | Name$ Emblem — Test Maker | Duration$ Permanent | Triggers$ Build | SpellDescription$ Text.
SVar:Build:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Polish | TriggerDescription$ Text.
SVar:Polish:DB$ PutCounter | ValidTgts$ Artifact.YouCtrl | CounterType$ P1P1 | CounterNum$ 2 | SubAbility$ Wake
SVar:Wake:DB$ Animate | Defined$ Targeted.!Creature | Power$ 0 | Toughness$ 0 | Types$ Artifact,Creature,Robot | Duration$ Permanent
Oracle:You get an emblem with an ability.";
const GIFTS:&str="Name:Test Sky Gifts
ManaCost:1
Types:Enchantment
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | Execute$ Draw | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Draw:DB$ Draw | ValidTgts$ Opponent | SubAbility$ Growth
SVar:Growth:DB$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Lift
SVar:Lift:DB$ Pump | Defined$ Targeted.Creature | KW$ Flying | SubAbility$ Reward
SVar:Reward:DB$ Draw | NumCards$ 2 | ConditionCheckSVar$ Resolved | ConditionSVarCompare$ EQ2
SVar:Resolved:Count$ResolvedThisTurn
Oracle:Whenever you cast a spell, target opponent draws a card. Put a +1/+1 counter on target creature. It gains flying until end of turn. If this is the second time this ability resolved this turn, draw two cards.";
fn setup() -> Scenario {
    let key = "Name:Test Latch\nManaCost:1\nTypes:Artifact\nOracle:";
    let toy = "Name:Test Clock Dove\nManaCost:1\nTypes:Artifact Creature Bird\nPT:1/2\nOracle:";
    let cat = "Name:Test Stray\nManaCost:1\nTypes:Creature Cat\nPT:2/1\nOracle:";
    let db = forge_test_catalog(&[POLISH, EMBLEM, GIFTS, key, toy, cat], &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), db, 556);
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc
}
#[test]
fn the_type_test_only_qualifies_the_second_instruction() {
    for (name, n) in [(KEY, 0), (CAT, 0), (TOY, 2)] {
        let mut sc = setup();
        let oid = sc.card(A, Battlefield, name);
        sc.tapped(oid);
        let spell = sc.card(A, Hand, CLEAN);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(text.contains("if it's an artifact creature"), "{text}");
        s.cast(CLEAN).target_object(oid).pay().pass_all();
        assert!(!s.st.object(oid).tapped);
        assert_eq!(s.st.object(oid).counters_of(PlusOne), n);
    }
}
#[test]
fn an_emblem_checks_the_current_type_before_setting_a_base_under_counters() {
    for (name, pt) in [(KEY, (2, 2)), (TOY, (3, 4))] {
        let mut sc = setup();
        let oid = sc.card(A, Battlefield, name);
        let spell = sc.card(A, Hand, MARK);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(text.contains("a Robot artifact creature"), "{text}");
        s.cast(MARK).pay().pass_all().pass_all().target_object(oid);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        let c = chars(&s.st, oid);
        assert_eq!((c.power.unwrap(), c.toughness.unwrap()), pt);
        assert_eq!(c.subtypes.iter().any(|t| t == "Robot"), name == KEY);
    }
}
#[test]
fn a_player_target_does_not_hide_the_one_card_target_from_a_later_link() {
    let mut sc = setup();
    let oid = sc.card(A, Battlefield, CAT);
    let gifts = sc.card(A, Battlefield, GIFT);
    sc.cards(A, Hand, &[CLEAN, CLEAN]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(gifts)).join(" ");
    assert!(!text.contains("if it's a creature"), "{text}");
    for turn in 1..=2 {
        s.cast(CLEAN)
            .target(CAT)
            .pay()
            .target_player(B)
            .target(CAT)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.object(oid).counters_of(PlusOne), turn);
        assert!(chars(&s.st, oid).keywords.contains(&Flying));
        assert_eq!(s.st.zones.hands[B.index()].len(), turn as usize);
        assert_eq!(s.st.zones.hands[A.index()].len(), turn as usize);
    }
}
#[test]
fn reject_multiple_objects_unknown_qualifications_and_extra_conditions() {
    for bad in [
        GIFTS.replace("Draw | ValidTgts$ Opponent", "Untap | ValidTgts$ Artifact"),
        POLISH.replace("Targeted.Artifact+Creature", "Targeted.YouCtrl"),
        POLISH.replace("Targeted.Artifact+Creature", "Targeted.!Artifact+Creature"),
        POLISH.replace("Artifact,Creature", "Artifact,Creature | TargetMax$ 2"),
        POLISH.replace("CounterNum$ 2", "CounterNum$ 2 | ConditionPresent$ Land"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
