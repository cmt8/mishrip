//! D-370. Additional effects of entering as a copy (CR 707.9e).
//! All scripts are invented.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const MIRROR: &str = "Name:Test Faceted Twin\nManaCost:0\nTypes:Creature Illusion\nPT:1/1\n\
K:ETBReplacement:Copy:Select:Optional\n\
SVar:Select:DB$ Clone | Choices$ Creature.Other+YouCtrl,Planeswalker.Other+YouCtrl | NonLegendary$ True | SubAbility$ Prepare | SpellDescription$ Text.\n\
SVar:Prepare:DB$ Effect | RememberObjects$ Self | ReplacementEffects$ AsArrives\n\
SVar:AsArrives:Event$ Moved | Destination$ Battlefield | ValidCard$ Creature.IsRemembered,Planeswalker.IsRemembered | ReplaceWith$ Grow | ReplacementResult$ Updated | Description$ Text.\n\
SVar:Grow:DB$ PutCounter | Defined$ ReplacedNewCard.Creature | CounterType$ P1P1 | ETB$ True | CounterNum$ 1 | SubAbility$ Lead\n\
SVar:Lead:DB$ PutCounter | Defined$ ReplacedNewCard.Planeswalker | CounterType$ LOYALTY | ETB$ True | CounterNum$ 1 | SubAbility$ End\n\
SVar:End:DB$ ChangeZone | Defined$ Self | Origin$ Command | Destination$ Exile\nOracle:Text.";
const PLAIN: &str = "Name:Test Plain Pattern\nManaCost:0\nTypes:Creature Illusion\nPT:2/2\n\
K:ETBReplacement:Copy:Find:Optional\n\
SVar:Find:DB$ Clone | Choices$ Creature.Other | ChoiceTitle$ Select a creature | SpellDescription$ Text.\nOracle:Text.";
const VARIABLE: &str = "Name:Test Flexible Pattern\nManaCost:X\nTypes:Creature Illusion\nPT:1/1\n\
K:ETBReplacement:Copy:Find:Optional\n\
SVar:Find:DB$ Clone | Choices$ Creature.Other | SubAbility$ Grow | SpellDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | Defined$ Self | ETB$ True | CounterType$ P1P1 | CounterNum$ X\n\
SVar:X:Count$xPaid\nOracle:Text.";
const SHIELDED: &str = "Name:Test Wary Pattern\nManaCost:0\nTypes:Creature Illusion\nPT:1/1\n\
K:ETBReplacement:Copy:Find:Optional\n\
SVar:Find:DB$ Clone | Choices$ Creature.Other | RememberCloneOrigin$ True | SubAbility$ Gift | SpellDescription$ Text.\n\
SVar:Gift:DB$ PutCounter | Defined$ Self | ETB$ True | CounterType$ SHIELD | ConditionDefined$ Remembered | ConditionPresent$ Creature.YouCtrl | SubAbility$ Done\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BEAST: &str = "Name:Test Mottled Beast\nManaCost:0\nTypes:Legendary Creature Beast\nPT:2/2\nK:etbCounter:P1P1:2\nOracle:Text.";
const WALKER: &str = "Name:Test Patient Mist\nManaCost:0\nTypes:Legendary Planeswalker Mist\nLoyalty:3\n\
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:[+1]: You gain 1 life.";
const STONE: &str = "Name:Test Shifting Stone\nManaCost:0\nTypes:Artifact\n\
A:AB$ Animate | Cost$ 0 | Defined$ Self | Types$ Creature | Power$ 2 | Toughness$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Double Growth\nManaCost:0\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\n\
SVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[
                MIRROR, PLAIN, VARIABLE, SHIELDED, BEAST, WALKER, STONE, DOUBLE,
            ],
            &[],
        ),
        370,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn copy(s: &mut Script, id: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: id });
}
fn counters(s: &Script, name: &str, kind: CounterKind) -> u32 {
    let id = s.find(A, Zone::Battlefield, name).unwrap();
    s.st.object(id).counters_of(kind)
}
#[test]
fn a_copy_of_the_copy_gets_the_original_entry_ability_and_no_extra_counter() {
    let mut sc = setup();
    let beast = sc.card(A, Zone::Battlefield, "Test Mottled Beast");
    let other = sc.card(B, Zone::Battlefield, "Test Mottled Beast");
    sc.counters(beast, CounterKind::PlusOne, 8);
    let twin = sc.card(A, Zone::Hand, "Test Faceted Twin");
    sc.card(A, Zone::Hand, "Test Plain Pattern");
    let mut s = Script::new(sc.build());
    let text = &rules_text(s.st.card_def(twin))[0];
    assert!(
        text.contains("creature or planeswalker you control")
            && text.contains("additional +1/+1 counter")
            && text.contains("loyalty counter"),
        "{text}"
    );
    s.cast("Test Faceted Twin").pass_all();
    assert!(!s.has(|_, o| *o == OptionDesc::Card { card: other }));
    copy(&mut s, beast);
    let copy_id = s.find(A, Zone::Battlefield, "Test Faceted Twin").unwrap();
    assert!(chars(&s.st, copy_id).supertypes.is_empty());
    assert_eq!(counters(&s, "Test Faceted Twin", CounterKind::PlusOne), 3);
    assert_eq!(counters(&s, "Test Faceted Twin", CounterKind::LOYALTY), 0);
    s.cast("Test Plain Pattern").pass_all();
    copy(&mut s, copy_id);
    let second = s.find(A, Zone::Battlefield, "Test Plain Pattern").unwrap();
    assert!(chars(&s.st, second).supertypes.is_empty());
    assert_eq!(counters(&s, "Test Plain Pattern", CounterKind::PlusOne), 2);
}
#[test]
fn an_extra_loyalty_counter_uses_printed_loyalty_and_the_entry_replacement() {
    let mut sc = setup();
    let walker = sc.card(A, Zone::Battlefield, "Test Patient Mist");
    sc.counters(walker, CounterKind::LOYALTY, 8);
    sc.card(A, Zone::Battlefield, "Test Double Growth");
    sc.card(A, Zone::Hand, "Test Faceted Twin");
    let mut s = Script::new(sc.build());
    s.cast("Test Faceted Twin").pass_all();
    copy(&mut s, walker);
    if s.kind() == ChoiceKind::ChooseReplacement {
        // Choose the copied walker's own effect before the doubler.
        s.pick("loyalty",|st,o|matches!(o,OptionDesc::Replacement{source,..} if st.name(*source)=="Test Faceted Twin"));
    }
    assert_eq!(counters(&s, "Test Faceted Twin", CounterKind::LOYALTY), 8);
    assert_eq!(counters(&s, "Test Faceted Twin", CounterKind::PlusOne), 0);
}
#[test]
fn an_animated_artifact_is_eligible_but_its_copy_is_not_a_creature() {
    let mut sc = setup();
    let stone = sc.card(A, Zone::Battlefield, "Test Shifting Stone");
    sc.card(A, Zone::Hand, "Test Faceted Twin");
    let mut s = Script::new(sc.build());
    s.activate("Test Shifting Stone")
        .pass_all()
        .cast("Test Faceted Twin")
        .pass_all();
    copy(&mut s, stone);
    let entered = s.find(A, Zone::Battlefield, "Test Faceted Twin").unwrap();
    assert!(!chars(&s.st, entered).is(CardType::Creature));
    assert!(s.st.object(entered).counters.is_empty());
}
#[test]
fn only_an_accepted_second_copy_overwrites_the_first_extra_effect() {
    for accept in [false, true] {
        let mut sc = setup();
        let pattern = sc.card(A, Zone::Battlefield, "Test Plain Pattern");
        let beast = sc.card(B, Zone::Battlefield, "Test Mottled Beast");
        sc.card(A, Zone::Hand, "Test Faceted Twin");
        let mut s = Script::new(sc.build());
        s.cast("Test Faceted Twin").pass_all();
        copy(&mut s, pattern);
        s.st = load_json(&save_json(&s.st)).unwrap();
        if accept {
            copy(&mut s, beast);
        } else {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(
            counters(&s, "Test Faceted Twin", CounterKind::PlusOne),
            if accept { 2 } else { 1 }
        );
    }
}
#[test]
fn x_is_on_the_entering_spell_and_applies_only_if_it_copies() {
    for accept in [false, true] {
        let mut sc = setup();
        let beast = sc.card(B, Zone::Battlefield, "Test Mottled Beast");
        sc.cards(A, Zone::Battlefield, &["Forest", "Forest", "Forest"]);
        sc.card(A, Zone::Hand, "Test Flexible Pattern");
        let mut s = Script::new(sc.build());
        s.cast("Test Flexible Pattern").x(3).pay().pass_all();
        if accept {
            copy(&mut s, beast);
        } else {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(
            counters(&s, "Test Flexible Pattern", CounterKind::PlusOne),
            if accept { 5 } else { 0 }
        );
    }
}
#[test]
fn shield_depends_on_the_controller_of_the_chosen_permanent() {
    for owner in [A, B] {
        let mut sc = setup();
        let beast = sc.card(owner, Zone::Battlefield, "Test Mottled Beast");
        sc.card(A, Zone::Hand, "Test Wary Pattern");
        let mut s = Script::new(sc.build());
        s.cast("Test Wary Pattern").pass_all();
        copy(&mut s, beast);
        assert_eq!(
            counters(&s, "Test Wary Pattern", CounterKind::SHIELD),
            u32::from(owner == A)
        );
    }
}
#[test]
fn unrelated_side_effects_stay_blocked() {
    for bad in [
        MIRROR.replace("ValidCard$ Creature.IsRemembered", "ValidCard$ Creature"),
        MIRROR.replace("CounterType$ LOYALTY", "CounterType$ P1P1"),
        MIRROR.replace("CounterNum$ 1", "CounterNum$ 2"),
        MIRROR.replace("Destination$ Exile", "Destination$ Hand"),
        MIRROR.replace("Defined$ Self", "Defined$ Opponent"),
        VARIABLE.replace("Count$xPaid", "Count$Valid Creature"),
        VARIABLE.replace("ETB$ True", "ETB$ False"),
        SHIELDED.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        SHIELDED.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
