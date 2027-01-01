//! D-2043. See docs/rules-notes/d2043-counter-activation-ban.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Winter Hush";
const HUSH: &str = "Name:Test Winter Hush\nManaCost:0\nTypes:Instant\nK:Split second\n\
 A:SP$ Counter | ValidTgts$ Card,Emblem | TargetType$ Activated,Triggered | RememberCountered$ True | SubAbility$ Quiet | SpellDescription$ Text.\n\
 SVar:Quiet:DB$ Effect | StaticAbilities$ Bar | RememberObjects$ Remembered | ExileOnMoved$ Battlefield | ConditionDefined$ Remembered | ConditionCompare$ EQ1 | ConditionPresent$ Card.inZoneBattlefield | SubAbility$ End\n\
 SVar:Bar:Mode$ CantBeActivated | ValidCard$ Permanent.IsRemembered\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Split second\\nText.";
const SPRING: &str = "Name:Test Winter Spring\nManaCost:0\nTypes:Enchantment\nK:Hexproof\n\
 A:AB$ GainLife | Cost$ 0 | LifeAmount$ 2 | SpellDescription$ Text.\n\
 A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Winter Bell\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Chime | TriggerDescription$ Text.\n\
 SVar:Chime:DB$ GainLife | LifeAmount$ 3\n\
 A:AB$ GainLife | Cost$ 0 | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Winter Shield\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ Counter | ValidSA$ Spell,Activated,Triggered | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Spells and abilities can't be countered.";
const BLINK: &str = "Name:Test Winter Trip\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Artifact | RememberChanged$ True | SubAbility$ Home | SpellDescription$ Text.\n\
 SVar:Home:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const TAKE: &str = "Name:Test Winter Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[HUSH, SPRING, BELL, SHIELD, BLINK, TAKE], &[]),
        2043,
    );
    sc.turn(A, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
        sc.cards(p, Hand, &[NAME, "Test Winter Trip", "Test Winter Borrow"]);
    }
    sc
}
fn can_activate(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn mana(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id))
}
fn counter(s: &mut Script, id: ObjectId) {
    s.cast(NAME).target_object(id).pay().pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Countered{object} if *object==id)),
        1
    );
}
#[test]
fn split_second_allows_mana_until_resolution_then_only_the_source_is_restricted() {
    let mut sc = scene();
    let springs = sc.cards(A, Battlefield, &["Test Winter Spring"; 2]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(B, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("counter target activated or triggered ability")
            || text.contains("Counter target activated or triggered ability"),
        "{text}"
    );
    assert!(
        text.contains("activated abilities of that permanent can't be activated this turn"),
        "{text}"
    );
    assert!(!s.can_cast(NAME));
    let source = springs[0];
    s.pick(
        "first ability",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source:s,..} if *s==source),
    )
    .pay();
    let ability = s.st.stack[0].id;
    s.pass().cast(NAME).target_object(ability).pay().pass();
    assert!(mana(&s, source) && !can_activate(&s, source));
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass();
        assert_eq!(g.st.player(A).life, 20);
        assert!(g.st.stack.is_empty());
        assert!(!mana(g, source) && !can_activate(g, source));
        assert!(mana(g, springs[1]) && can_activate(g, springs[1]));
        assert!(chars(&g.st, source).has(Keyword::Hexproof));
        g.pass_all();
        assert_eq!((g.st.turn.active, g.st.turn.step), (B, Step::Upkeep));
        g.pass();
        assert!(mana(g, source) && can_activate(g, source));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn triggered_ability_identifies_the_source_even_after_control_changes() {
    let mut sc = scene();
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Winter Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Winter Bell").pay().pass_all();
    let trigger = s.st.stack[0].id;
    let bell = s.find(A, Battlefield, "Test Winter Bell").unwrap();
    counter(&mut s, trigger);
    assert!(!can_activate(&s, bell));
    s.pass()
        .cast("Test Winter Borrow")
        .target_object(bell)
        .pay()
        .pass_all()
        .pass();
    assert_eq!(chars(&s.st, bell).controller, B);
    assert!(!can_activate(&s, bell));
    s.cast("Test Winter Trip")
        .target_object(bell)
        .pay()
        .pass_all()
        .pass_all();
    let new = s.find(A, Battlefield, "Test Winter Bell").unwrap();
    assert_ne!(bell, new);
    assert_eq!(s.st.player(A).life, 23);
    assert!(can_activate(&s, new));
}
#[test]
fn countering_an_old_activation_does_not_restrict_a_returned_object() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Winter Bell");
    let mut s = Script::new(sc.build());
    s.activate("Test Winter Bell").pay();
    let ability = s.st.stack[0].id;
    s.cast("Test Winter Trip")
        .target("Test Winter Bell")
        .pay()
        .pass_all()
        .pass_all();
    counter(&mut s, ability);
    let bell = s.find(A, Battlefield, "Test Winter Bell").unwrap();
    assert!(can_activate(&s, bell));
    assert_eq!(s.st.player(A).life, 23);
}
#[test]
fn counter_prohibition_prevents_the_activation_ban() {
    let mut sc = scene();
    let spring = sc.card(A, Battlefield, "Test Winter Spring");
    sc.card(B, Battlefield, "Test Winter Shield");
    let mut s = Script::new(sc.build());
    s.activate("Test Winter Spring").pay();
    let ability = s.st.stack[0].id;
    s.cast(NAME).target_object(ability).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(can_activate(&s, spring) && mana(&s, spring));
    s.pass_all();
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn earlier_abilities_resolve_and_later_ones_are_prohibited() {
    let mut sc = scene();
    let spring = sc.card(A, Battlefield, "Test Winter Spring");
    let mut s = Script::new(sc.build());
    s.activate("Test Winter Spring")
        .pay()
        .activate("Test Winter Spring")
        .pay();
    let second = s.st.stack[1].id;
    counter(&mut s, second);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(!can_activate(&s, spring));
    s.pass_all();
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn partial_links_and_different_prohibitions_are_blocked() {
    for bad in [
        HUSH.replace("RememberCountered$ True", "RememberCountered$ False"),
        HUSH.replace("Card.inZoneBattlefield", "Artifact.inZoneBattlefield"),
        HUSH.replace("ExileOnMoved$ Battlefield", "Duration$ Permanent"),
        HUSH.replace("ConditionCompare$ EQ1", "ConditionCompare$ EQ0"),
        HUSH.replace("Activated,Triggered", "Activated"),
        HUSH.replace("Permanent.IsRemembered", "Permanent"),
        HUSH.replace("CantBeActivated", "CantBeCast"),
        HUSH.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
