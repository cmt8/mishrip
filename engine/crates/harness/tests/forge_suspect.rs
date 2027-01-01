//! D-1425. See docs/rules-notes/d1425-suspect.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Brass Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const GUIDE: &str = "Name:Test Brass Guide\nManaCost:1\nTypes:Creature Goblin\nPT:1/2\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ NameOne | TriggerDescription$ Text.\n\
 SVar:NameOne:DB$ AlterAttribute | ValidTgts$ Creature | Attributes$ Suspected | SubAbility$ Urge\n\
 SVar:Urge:DB$ Goad | Defined$ Valid Creature.IsSuspected\nOracle:Text.";
const MARK: &str = "Name:Test Brass Seal\nManaCost:0\nTypes:Instant\nA:SP$ AlterAttribute | ValidTgts$ Creature | Attributes$ Suspected | SpellDescription$ Text.\nOracle:Text.";
const MASK: &str = "Name:Test Brass Mask\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const SELF: &str = "Name:Test Brass Thief\nManaCost:0\nTypes:Creature Cat\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ AlterAttribute | Defined$ Self | Attributes$ Suspected\nOracle:Text.";
const OUT: &str = "Name:Test Brass Exit\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const PRINT: &str = "Name:Test Brass Copy\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[FOX, GUIDE, MARK, MASK, SELF, OUT, PRINT], &[]),
        1425,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, step);
    sc
}
fn check(s: &Script, id: ObjectId, suspected: bool, menace: bool) {
    for viewer in [A, B] {
        let view = player_view(&s.st, viewer);
        let o = view.battlefield.iter().find(|o| o.id == id).unwrap();
        assert_eq!(o.suspected, suspected);
        assert_eq!(o.keywords.contains(&Keyword::Menace), menace);
    }
    assert_eq!(chars(&s.st, id).has(Keyword::Menace), menace);
}
fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
}
#[test]
fn a_legal_already_suspected_target_still_goads_every_suspected_creature() {
    for same in [false, true] {
        let mut sc = scene(Step::BeginningOfCombat);
        let guide = sc.card(A, Battlefield, "Test Brass Guide");
        let first = sc.card(B, Battlefield, "Test Brass Fox");
        let second = sc.card(A, Battlefield, "Test Brass Fox");
        sc.tapped(second);
        let other = sc.card(B, Battlefield, "Test Brass Fox");
        sc.card(B, Hand, "Test Brass Seal");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(guide)).join(" ");
        assert!(
            words.contains("suspect target creature")
                && words.contains("goad all suspected creatures"),
            "{words}"
        );
        s.pass()
            .cast("Test Brass Seal")
            .target_object(first)
            .pass_all();
        check(&s, first, true, true);
        attack(&mut s, guide);
        s.target_object(if same { first } else { second });
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            check(g, first, true, true);
            check(g, second, !same, !same);
            check(g, other, false, false);
            assert_eq!(g.st.object(first).goaded, [A]);
            assert_eq!(g.st.object(second).goaded.is_empty(), same);
            assert!(g.st.object(other).goaded.is_empty());
            assert_eq!(g.st.continuous.len(), if same { 1 } else { 2 });
            g.pass_all();
            assert_eq!(g.kind(), ChoiceKind::DeclareBlockers);
            assert!(g.options().contains(&OptionDesc::Block {
                attacker: guide,
                blocker: other
            }));
            assert!(!g.options().contains(&OptionDesc::Block {
                attacker: guide,
                blocker: first
            }));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_608_2b_no_goad_if_the_only_target_has_left() {
    let mut sc = scene(Step::BeginningOfCombat);
    let guide = sc.card(A, Battlefield, "Test Brass Guide");
    let id = sc.card(B, Battlefield, "Test Brass Fox");
    sc.cards(A, Hand, &["Test Brass Seal", "Test Brass Exit"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Brass Seal").target_object(id).pass_all();
    attack(&mut s, guide);
    s.target_object(guide)
        .cast("Test Brass Exit")
        .target_object(guide)
        .pass_all()
        .pass_all();
    check(&s, id, true, true);
    assert!(s.st.object(id).goaded.is_empty());
}
#[test]
fn cr_613_7_losing_abilities_removes_the_grant_and_repetition_does_not_refresh_it() {
    let mut sc = scene(Step::BeginningOfCombat);
    let block = sc.card(B, Battlefield, "Test Brass Fox");
    let attacker = sc.card(A, Battlefield, "Test Brass Fox");
    sc.cards(
        A,
        Hand,
        &["Test Brass Seal", "Test Brass Mask", "Test Brass Seal"],
    );
    let mut s = Script::new(sc.build());
    for spell in ["Test Brass Seal", "Test Brass Mask", "Test Brass Seal"] {
        s.cast(spell).target_object(block).pass_all();
    }
    assert_eq!(s.count(|e| matches!(e, Event::Suspected { .. })), 1);
    check(&s, block, true, false);
    attack(&mut s, attacker);
    s.pass_all().pick("block", |_, o| {
        *o == OptionDesc::Block {
            blocker: block,
            attacker,
        }
    });
}
#[test]
fn cr_702_111_one_blocker_is_insufficient() {
    let mut sc = scene(Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Brass Fox");
    sc.cards(B, Battlefield, &["Test Brass Fox"; 2]);
    sc.card(A, Hand, "Test Brass Seal");
    let mut s = Script::new(sc.build());
    s.cast("Test Brass Seal").target_object(attacker).pass_all();
    attack(&mut s, attacker);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
    s.respond(Response::Pick(vec![0]));
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(s.st.state_hash(), before);
    s.respond(Response::Pick(vec![0]));
}

#[test]
fn cr_701_60b_neither_a_copy_nor_a_new_object_inherits_the_designation() {
    let mut sc = scene(Step::PrecombatMain);
    let id = sc.card(B, Battlefield, "Test Brass Fox");
    sc.cards(
        A,
        Hand,
        &[
            "Test Brass Seal",
            "Test Brass Exit",
            "Test Brass Copy",
            "Test Brass Thief",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Brass Seal").target_object(id).pass_all();
    s.cast("Test Brass Copy").target_object(id).pass_all();
    let copy = s.find(A, Battlefield, "Test Brass Fox").unwrap();
    check(&s, copy, false, false);
    s.cast("Test Brass Exit").target_object(id).pass_all();
    let card = s.find(B, Hand, "Test Brass Fox").unwrap();
    assert!(!s.st.object(card).suspected);
    s.cast("Test Brass Thief").pass_all().pass_all();
    check(
        &s,
        s.find(A, Battlefield, "Test Brass Thief").unwrap(),
        true,
        true,
    );
}
#[test]
fn cr_608_2h_suspect_an_auras_host_even_when_the_aura_left_first() {
    let aura = "Name:Test Brass Wrap\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ AlterAttribute | Defined$ Enchanted | Attributes$ Suspected\nOracle:Enchant creature";
    let out = OUT.replace("ValidTgts$ Creature", "ValidTgts$ Enchantment");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[aura, FOX, &out], &[]),
        1425,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    let host = sc.card(B, Battlefield, "Test Brass Fox");
    sc.cards(A, Hand, &["Test Brass Wrap", "Test Brass Exit"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Brass Wrap").target_object(host).pass_all();
    s.cast("Test Brass Exit")
        .target("Test Brass Wrap")
        .pass_all()
        .pass_all();
    check(&s, host, true, true);
}

#[test]
fn an_optional_target_can_be_omitted_or_explicitly_named() {
    let optional = SELF.replace(
        "Defined$ Self",
        "ValidTgts$ Creature | Defined$ Targeted | TargetMin$ 0 | TargetMax$ 1",
    );
    for mark in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[&optional, FOX], &[]),
            1425,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 7);
        }
        let host = sc.card(B, Battlefield, "Test Brass Fox");
        sc.card(A, Hand, "Test Brass Thief");
        let mut s = Script::new(sc.build());
        s.cast("Test Brass Thief").pass_all();
        if mark {
            s.target_object(host);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        check(&s, host, mark, mark);
    }
}

#[test]
fn other_attribute_shapes_stay_closed() {
    for bad in [
        MARK.replace("Suspected", "Suspected | Activate$ False"),
        MARK.replace("Creature", "Player"),
        GUIDE.replace("Creature.IsSuspected", "Creature.IsSuspected+Flying"),
        SELF.replace("Defined$ Self", "Defined$ Targeted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
