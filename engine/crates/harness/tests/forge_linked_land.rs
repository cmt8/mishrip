//! D-836. Invented scripts. See docs/rules-notes/d836-linked-land.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, mana::ManaType::*, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ECHO: &str = "Test Echo Stone";
const SOURCE:&str="Name:Test Echo Stone
ManaCost:0
Types:Artifact
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Keep | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Keep:DB$ ChangeZone | Imprint$ True | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Land.YouCtrl | TgtPrompt$ Pick a land.
T:Mode$ TapsForMana | ValidCard$ Land.sharesNameWith Imprinted | Execute$ More | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.
SVar:More:DB$ ManaReflected | ColorOrType$ Type | ReflectProperty$ Produced | Defined$ TriggeredCardController
T:Mode$ ChangesZone | Origin$ Battlefield | ValidCard$ Card.Self | Destination$ Any | Execute$ Unlink | Static$ True
SVar:Unlink:DB$ Cleanup | ClearImprinted$ True
T:Mode$ ChangesZone | ValidCard$ Card.IsImprinted+ExiledWithSourceLKI | Origin$ Exile | Execute$ Forget | Static$ True
SVar:Forget:DB$ Pump | ForgetImprinted$ TriggeredCard
Oracle:When this artifact enters, you may exile target land you control.\\nWhenever a land with the same name as the exiled card is tapped for mana, its controller adds one mana of any type that land produced.";
const DOUBLE: &str = "Name:Test Crystal Pier\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ W C | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Moss Trail\nManaCost:no cost\nTypes:Land Forest\nOracle:Text.";
const SPELL: &str = "Name:Test Moss Cat\nManaCost:G G\nTypes:Creature Cat\nPT:2/2\nOracle:";
const BOUNCE: &str = "Name:Test Lost Step\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, DOUBLE, OTHER, SPELL, BOUNCE], &[]),
        836,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Hand, ECHO);
    sc
}
fn decide(s: &mut Script, yes: bool) {
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, A));
    s.pick("exile", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn cr_605_4a_immediate_controller_mana_is_counted_by_the_payment_planner() {
    for yes in [true, false] {
        let mut sc = setup();
        sc.card(A, Hand, "Test Moss Cat");
        let land = sc.card(A, Battlefield, "Forest");
        sc.card(A, Battlefield, "Forest");
        sc.cards(B, Battlefield, &["Forest", "Test Moss Trail"]);
        let mut s = Script::new(sc.build());
        s.cast(ECHO).pass_all().target_object(land);
        decide(&mut s, yes);
        let src = s.find(A, Battlefield, ECHO).unwrap();
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains("target land you control")
                && text.contains("with the same name as the exiled card"),
            "{text}"
        );
        assert_eq!(s.find(A, Exile, "Forest").is_some(), yes);
        assert!(s.can_cast("Test Moss Cat"));
        let mut pay = Script::new(s.st.clone());
        pay.cast("Test Moss Cat").pay().pass_all();
        assert!(pay.find(A, Battlefield, "Test Moss Cat").is_some());
        s.tap("Forest", Green);
        assert_eq!(s.st.player(A).mana_pool.total(), if yes { 2 } else { 1 });
        s.pass().tap("Test Moss Trail", Green);
        assert_eq!(s.st.player(B).mana_pool.total(), 1);
        s.tap("Forest", Green);
        assert_eq!(s.st.player(B).mana_pool.total(), if yes { 3 } else { 2 });
        assert_eq!(
            s.count(|e| matches!(e,Event::ManaAdded{source:Some(id),..} if *id==src)),
            if yes { 2 } else { 0 }
        );
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn cr_106_12a_choose_one_type_including_colorless_after_save_and_restore() {
    let mut sc = setup();
    let card = sc.card(A, Battlefield, "Test Crystal Pier");
    sc.card(B, Battlefield, "Test Crystal Pier");
    let mut s = Script::new(sc.build());
    s.cast(ECHO).pass_all().target_object(card);
    decide(&mut s, true);
    s.pass().tap("Test Crystal Pier", White);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseColor, B));
    assert_eq!(
        s.options(),
        [
            OptionDesc::Mana { mana: White },
            OptionDesc::Mana { mana: Colorless }
        ]
    );
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut restored] {
        g.pick("extra", |_, o| *o == OptionDesc::Mana { mana: Colorless });
        assert_eq!(g.st.player(B).mana_pool.amounts[Colorless.index()], 2);
        assert_eq!(g.st.player(B).mana_pool.total(), 3);
    }
    assert_eq!(&s.events[mark..], &restored.events);
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_400_7_a_returning_source_has_no_access_to_its_old_link() {
    let mut sc = setup();
    let first = sc.card(A, Battlefield, "Forest");
    let second = sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Lost Step");
    let mut s = Script::new(sc.build());
    s.cast(ECHO).pass_all().target_object(first);
    decide(&mut s, true);
    s.cast("Test Lost Step")
        .target(ECHO)
        .pass_all()
        .cast(ECHO)
        .pass_all()
        .target_object(second);
    decide(&mut s, false);
    s.tap("Forest", Green);
    assert!(s.find(A, Exile, "Forest").is_some());
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
}
#[test]
fn cr_608_2b_invalid_target_does_not_link_a_card() {
    let mut sc = setup();
    let land = sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Lost Step");
    sc.card(B, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(ECHO).pass_all().target_object(land);
    s.cast("Test Lost Step")
        .target_object(land)
        .pass_all()
        .pass_all();
    assert!(s.st.zones.exile.is_empty());
    s.pass().tap("Forest", Green);
    assert_eq!(s.st.player(B).mana_pool.total(), 1);
}
#[test]
fn all_parts_of_the_link_are_required() {
    for bad in [
        SOURCE.replace("Land.YouCtrl", "Land"),
        SOURCE.replace("Imprint$ True", "Imprint$ False"),
        SOURCE.replace("ClearImprinted$ True", "ClearImprinted$ False"),
        SOURCE.replace(
            "ForgetImprinted$ TriggeredCard",
            "ForgetImprinted$ TriggeredCard | NumAtt$ +1",
        ),
        SOURCE.replace("TriggerZones$ Battlefield", "TriggerZones$ Command"),
        SOURCE.replace("Defined$ TriggeredCardController", "Defined$ You"),
        SOURCE.replace("ColorOrType$ Type", "ColorOrType$ Color"),
        SOURCE.replace(
            "Origin$ Exile | Execute",
            "Origin$ Exile | Destination$ Hand | Execute",
        ),
        SOURCE.replace("Static$ True", "Static$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
