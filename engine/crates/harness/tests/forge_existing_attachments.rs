//! D-2112. See docs/rules-notes/d2112-existing-attachments.md.
use card_model::{Color, Keyword, Quality, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, attach::may_attach,
    layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEAL: &str = "Test Reef Seal";
const HOST: &str = "Test Lake Crab";
const GEAR: &str = "Test Tide Gear";
const RIBBON: &str = "Test Sea Ribbon";
const WARD: &str = "Name:Test Reef Seal\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 K:ETBReplacement:Other:Pick\n\
 SVar:Pick:DB$ ChooseColor | Defined$ You | SpellDescription$ As CARDNAME enters, choose a color.\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddKeyword$ Protection:Card.ChosenColor:chosenColor:Aura.ControlledBy Player.PlayerUID_HostCardControllerUID,Equipment.ControlledBy Player.PlayerUID_HostCardControllerUID:SBA | Description$ Text.\n\
 Oracle:Enchanted creature has protection from the chosen color.";
const CRAB: &str = "Name:Test Lake Crab\nManaCost:0\nTypes:Creature Crab\nPT:2/3\nOracle:";
const TOOL: &str =
    "Name:Test Tide Gear\nManaCost:U\nTypes:Artifact Equipment\nK:Equip:0\nOracle:Equip {0}";
const STRING: &str =
    "Name:Test Sea Ribbon\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const EXTRA: &str = "Name:Test Wave\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Protection from blue | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Seize\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const WEAVE: &str = "Name:Test Thread Dance\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Defined$ ValidGraveyard Aura.YouOwn | Origin$ Graveyard | Destination$ Battlefield | AttachedTo$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MOVE: &str = "Name:Test Dockmaster\nManaCost:0\nTypes:Creature Elf\nPT:2/3\n\
 T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | Execute$ Pass | TriggerZones$ Battlefield | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Pass:DB$ Attach | Defined$ Targeted | ValidTgts$ Permanent,Player | Object$ Valid Aura.YouCtrl,Equipment.YouCtrl | Optional$ True\nOracle:At the beginning of combat on your turn, you may attach any number of Auras and Equipment you control to target permanent or player.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WARD, CRAB, TOOL, STRING, EXTRA, TAKE, WEAVE, MOVE], &[]),
        2112,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Island", "Island"]);
    sc.cards(A, Hand, &[SEAL, RIBBON, "Test Wave", "Test Thread Dance"]);
    sc.card(B, Hand, "Test Seize");
    sc
}
fn blue(s: &mut Script) {
    s.pick("blue", |_, o| {
        *o == OptionDesc::Color { color: Color::Blue }
    });
}
fn protect(s: &mut Script, host: ObjectId) {
    s.cast(SEAL).target_object(host).pay().pass_all();
    blue(s);
    assert!(chars(&s.st, host).has(Keyword::Protection(Quality::Color(Color::Blue))));
}
#[test]
fn snapshot_uses_the_auras_controller_and_survives_save_and_theft() {
    let mut sc = scene();
    let host = sc.card(B, Battlefield, HOST);
    let own = sc.cards(A, Battlefield, &[RIBBON, GEAR]);
    let theirs = sc.cards(B, Battlefield, &[RIBBON, GEAR]);
    for &id in own.iter().chain(&theirs) {
        sc.attach(id, host);
    }
    let newer = sc.card(A, Battlefield, GEAR);
    let mut s = Script::new(sc.build());
    protect(&mut s, host);
    let aura = s.find(A, Battlefield, SEAL).unwrap();
    let text = rules_text(s.st.card_def(aura)).join(" ");
    assert!(
        text.contains("already attached") && text.contains("Equipment you control"),
        "{text}"
    );
    assert!(s.find(B, Graveyard, RIBBON).is_some());
    assert_eq!(s.st.object(theirs[1]).attached_to, None);
    assert!(!s.can_cast(RIBBON));
    assert!(!may_attach(&s.st, newer, host));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let n = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass().cast("Test Seize").target_object(own[1]).pass_all();
        assert_eq!(chars(&g.st, own[1]).controller, B);
        for id in [aura, own[0], own[1]] {
            assert_eq!(g.st.object(id).attached_to, Some(host));
        }
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[n..], saved.events);
}
#[test]
fn each_instance_must_allow_the_attachment_and_moving_ends_the_exception() {
    let mut sc = scene();
    let host = sc.card(A, Battlefield, HOST);
    let other = sc.card(A, Battlefield, HOST);
    let gear = sc.card(A, Battlefield, GEAR);
    let ribbon = sc.card(A, Battlefield, RIBBON);
    sc.attach(gear, host);
    sc.attach(ribbon, host);
    let mut s = Script::new(sc.build());
    protect(&mut s, host);
    assert_eq!(s.st.object(gear).attached_to, Some(host));
    s.activate(GEAR).target_object(other).pay().pass_all();
    assert_eq!(s.st.object(gear).attached_to, Some(other));
    assert!(!may_attach(&s.st, gear, host));
    s.cast("Test Wave").target_object(host).pass_all();
    assert!(s.find(A, Graveyard, SEAL).is_some());
    assert!(s.find(A, Graveyard, RIBBON).is_some());
}
#[test]
fn simultaneous_aura_entries_are_included_in_both_orders() {
    for order in [[SEAL, RIBBON], [RIBBON, SEAL]] {
        let mut sc = scene();
        let host = sc.card(A, Battlefield, HOST);
        sc.cards(A, Graveyard, &order);
        let mut s = Script::new(sc.build());
        s.cast("Test Thread Dance").pass_all();
        while s.kind() == ChoiceKind::AuraHost {
            s.pick("host", |_, o| *o == OptionDesc::Card { card: host });
        }
        blue(&mut s);
        for name in [SEAL, RIBBON] {
            let id = s.find(A, Battlefield, name).unwrap();
            assert_eq!(s.st.object(id).attached_to, Some(host));
        }
        assert!(chars(&s.st, host).has(Keyword::Protection(Quality::Color(Color::Blue))));
    }
}
#[test]
fn moving_the_aura_and_equipment_together_establishes_a_new_group() {
    let mut sc = scene();
    let old = sc.card(A, Battlefield, HOST);
    let next = sc.card(A, Battlefield, "Test Dockmaster");
    let gear = sc.card(A, Battlefield, GEAR);
    sc.attach(gear, old);
    let mut s = Script::new(sc.build());
    protect(&mut s, old);
    let aura = s.find(A, Battlefield, SEAL).unwrap();
    s.pass_all().target_object(next).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseAttachments { host: next });
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::OrderAttachments);
    s.respond(Response::Order(vec![1, 0]));
    for id in [aura, gear] {
        assert_eq!(s.st.object(id).attached_to, Some(next));
    }
    let kw = Keyword::Protection(Quality::Color(Color::Blue));
    assert!(!chars(&s.st, old).has(kw) && chars(&s.st, next).has(kw));
}
#[test]
fn altered_restrictions_and_missing_choices_remain_blocked() {
    for bad in [
        WARD.replace("ControllerUID:SBA", "ControllerUID"),
        WARD.replace("Equipment.ControlledBy", "Equipment.OwnedBy"),
        WARD.replace("ChosenColor", "White"),
        WARD.replace("K:ETBReplacement:Other:Pick\n", ""),
        WARD.replace("AffectedDefined$ Enchanted", "AffectedDefined$ Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
