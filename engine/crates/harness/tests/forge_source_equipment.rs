//! D-1034. CR 122.8 counter copies, CR 608.2h and 701.3 Equipment on a sacrificed source.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Forge Guard";
const GUARD:&str="Name:Test Forge Guard
ManaCost:2
Types:Creature Human
PT:1/1
A:AB$ Pump | Cost$ Sac<1/CARDNAME> | ValidTgts$ Creature.YouCtrl | KW$ Indestructible | SubAbility$ Transfer | SpellDescription$ Text.
SVar:Transfer:DB$ PutCounter | Defined$ Targeted | CounterType$ EachFromSource | EachFromSource$ Self | SubAbility$ Outfit
SVar:Outfit:DB$ Attach | Choices$ Equipment.Attached | ChoiceTitle$ Choose one | Defined$ Targeted
Oracle:Sacrifice this creature: Target creature you control gains indestructible until end of turn. Give it this creature's counters and one of its Equipment.";
const CROWN: &str = "Name:Test Rivet Crown\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:0\nK:Shroud\nOracle:Text.";
const AXE: &str =
    "Name:Test Rivet Axe\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:0\nK:Flash\nOracle:Text.";
const FOX: &str = "Name:Test Hills Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const SAFE: &str = "Name:Test Hills Hawk\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nK:Protection:Artifact:artifacts\nOracle:Protection from artifacts";
const BANK:&str="Name:Test Rivet Store
ManaCost:3
Types:Artifact
T:Mode$ ChangesZone | ValidCard$ Creature.YouCtrl+HasCounters | Origin$ Battlefield | Destination$ Any | TriggerZones$ Battlefield | Execute$ Copy | TriggerDescription$ Text.
SVar:Copy:DB$ PutCounter | Defined$ Self | CounterType$ EachFromSource | EachFromSource$ TriggeredCardLKICopy
Oracle:Text.";
const DOUBLE:&str="Name:Test Second Bell
ManaCost:1
Types:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.
SVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ H
SVar:H:ReplaceCount$CounterNum/Twice
Oracle:Text.";
const WIND: &str = "Name:Test Lifting Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const GIFT:&str="Name:Test Hills Gift
ManaCost:0
Types:Instant
A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +1 | SubAbility$ Gift | SpellDescription$ Text.
SVar:Gift:DB$ Attach | ConditionDefined$ ParentTarget | ConditionPresent$ Fox | ConditionCompare$ EQ1 | Choices$ Equipment.YouCtrl | Optional$ True | Defined$ ParentTarget
Oracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[GUARD, CROWN, AXE, FOX, SAFE, BANK, DOUBLE, WIND, GIFT],
            &[],
        ),
        1034,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
#[test]
fn each_ability_can_copy_all_kinds_and_the_opponents_equipment_is_a_legal_choice() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    let host = sc.card(A, Battlefield, "Test Hills Fox");
    let bank = sc.card(A, Battlefield, "Test Rivet Store");
    sc.card(A, Battlefield, "Test Second Bell");
    sc.counters(source, CounterKind::PlusOne, 2);
    sc.counters(source, CounterKind::CHARGE, 3);
    let ours = sc.card(A, Battlefield, "Test Rivet Axe");
    let theirs = sc.card(B, Battlefield, "Test Rivet Crown");
    sc.card(A, Battlefield, "Test Rivet Crown");
    sc.attach(ours, source);
    sc.attach(theirs, source);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("creature's counters") && text.contains("Equipment that was attached"),
        "{text}"
    );
    s.activate(NAME).target_object(host).pay();
    assert!(!s.st.still_there(source));
    assert_eq!(s.st.object(theirs).attached_to, None);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all();
        for card in [bank, host] {
            assert_eq!(g.st.object(card).counters_of(CounterKind::PlusOne), 4);
            assert_eq!(g.st.object(card).counters_of(CounterKind::CHARGE), 6);
        }
        assert!(chars(&g.st, host).has(Keyword::Indestructible));
        assert_eq!(g.kind(), ChoiceKind::ChooseEquipment { optional: false });
        assert_eq!(
            g.options(),
            [ours, theirs].map(|card| OptionDesc::Card { card })
        );
        assert!(engine_core::step(&mut g.st, Response::Pick(vec![])).is_err());
        g.respond(Response::Pick(vec![1]));
        assert_eq!(g.st.object(theirs).attached_to, Some(host));
        assert_eq!(g.st.object(ours).attached_to, None);
        assert_eq!(chars(&g.st, theirs).controller, B);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_returned_equipment_is_a_new_object_and_cannot_be_reattached() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    let host = sc.card(A, Battlefield, "Test Hills Fox");
    let axe = sc.card(A, Battlefield, "Test Rivet Axe");
    sc.attach(axe, source);
    sc.card(A, Hand, "Test Lifting Wind");
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .target_object(host)
        .pay()
        .cast("Test Lifting Wind")
        .target_object(axe)
        .pay()
        .pass_all()
        .cast("Test Rivet Axe")
        .pay()
        .pass_all()
        .pass_all();
    let new = s.find(A, Battlefield, "Test Rivet Axe").unwrap();
    assert_ne!(new, axe);
    assert_eq!(s.st.object(new).attached_to, None);
    assert!(chars(&s.st, host).has(Keyword::Indestructible));
    assert!(s.st.stack.is_empty());
}
#[test]
fn protection_stops_attachment_only_and_an_illegal_target_stops_every_instruction() {
    for illegal in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        sc.counters(source, CounterKind::CHARGE, 2);
        let hawk = sc.card(A, Battlefield, "Test Hills Hawk");
        let axe = sc.card(A, Battlefield, "Test Rivet Axe");
        sc.attach(axe, source);
        let mut s = Script::new(sc.build());
        s.activate(NAME)
            .target_object(if illegal { source } else { hawk })
            .pay()
            .pass_all();
        assert_eq!(
            s.st.object(hawk).counters_of(CounterKind::CHARGE),
            if illegal { 0 } else { 2 }
        );
        assert_eq!(s.st.object(axe).attached_to, None);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn a_later_attachment_changes_neither_identity_nor_eligibility() {
    for decline in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        let host = sc.card(A, Battlefield, "Test Hills Fox");
        let other = sc.card(B, Battlefield, "Test Hills Fox");
        let axe = sc.card(A, Battlefield, "Test Rivet Axe");
        sc.card(B, Battlefield, "Test Rivet Crown");
        sc.attach(axe, source);
        sc.card(A, Hand, "Test Hills Gift");
        let mut s = Script::new(sc.build());
        s.activate(NAME)
            .target_object(host)
            .pay()
            .cast("Test Hills Gift")
            .target_object(other)
            .pay()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseEquipment { optional: true });
        assert_eq!(s.options(), [OptionDesc::Card { card: axe }]);
        s.respond(Response::Pick(if decline { vec![] } else { vec![0] }));
        assert_eq!(s.st.object(axe).attached_to, (!decline).then_some(other));
        s.pass_all();
        assert_eq!(s.st.object(axe).attached_to, Some(host));
    }
}
#[test]
fn reject_a_different_source_or_an_extra_chooser() {
    for bad in [
        GUARD.replace(
            "EachFromSource$ Self",
            "EachFromSource$ TriggeredCardLKICopy",
        ),
        GUARD.replace(
            "EachFromSource$ Self",
            "EachFromSource$ Self | CounterNum$ 2",
        ),
        GUARD.replace("Equipment.Attached", "Equipment.OppCtrl"),
        GUARD.replace(
            "Equipment.Attached",
            "Equipment.Attached | Chooser$ Opponent",
        ),
        GIFT.replace("Equipment.YouCtrl", "Equipment.Attached"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn one_equipment_chooses_among_multiple_remembered_tokens() {
    const BELL: &str = "Name:Test Rally Bell
ManaCost:2
Types:Artifact
A:AB$ Token | Cost$ T | TokenScript$ test_hill_scout | TokenAmount$ 2 | RememberTokens$ True | SubAbility$ Gift | SpellDescription$ Text.
SVar:Gift:DB$ Attach | Optional$ True | Choices$ Equipment.YouCtrl | Defined$ Remembered | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
    const SCOUT: &str =
        "Name:Test Hill Scout\nManaCost:no cost\nTypes:Creature Scout\nPT:2/1\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BELL, CROWN], &[("test_hill_scout", SCOUT)]),
        1034,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, "Test Rally Bell");
    let hat = sc.card(A, Battlefield, "Test Rivet Crown");
    let mut s = Script::new(sc.build());
    s.activate("Test Rally Bell").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseEquipment { optional: true });
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.kind(), ChoiceKind::AuraHost);
        assert_eq!(g.options().len(), 2);
        let OptionDesc::Card { card } = g.options()[1] else {
            panic!("missing host")
        };
        assert!(g.st.object(card).is_token);
        g.respond(Response::Pick(vec![1]));
        assert_eq!(g.st.object(hat).attached_to, Some(card));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_newly_controlled_equipment_is_eligible_in_the_next_instruction() {
    const THIEF:&str="Name:Test Brass Thief
ManaCost:0
Types:Creature Rogue
PT:1/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Take | TriggerDescription$ Text.
SVar:Take:DB$ GainControl | ValidTgts$ Artifact.nonCreature | LoseControl$ LeavesPlay,LoseControl | SubAbility$ Outfit
SVar:Outfit:DB$ Attach | Optional$ True | Choices$ Equipment.YouCtrl | Defined$ Self
Oracle:When this creature enters, gain control of target noncreature artifact while you control this creature. You may attach an Equipment you control to it.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[THIEF, AXE], &[]),
        1034,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, "Test Brass Thief");
    let axe = sc.card(B, Battlefield, "Test Rivet Axe");
    let mut s = Script::new(sc.build());
    s.cast("Test Brass Thief")
        .pay()
        .pass_all()
        .target_object(axe)
        .pass_all();
    assert_eq!(chars(&s.st, axe).controller, A);
    assert_eq!(s.options(), [OptionDesc::Card { card: axe }]);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(
        s.st.object(axe).attached_to,
        s.find(A, Battlefield, "Test Brass Thief")
    );
}
