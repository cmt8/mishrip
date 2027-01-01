//! D-1398. See docs/rules-notes/d1398-return-with-attachments.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target, testing::Scenario,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Restoration";
const REVIVE: &str = "Name:Test Restoration\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | SubAbility$ Pack | SpellDescription$ Text.\n\
SVar:Pack:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Aura.YouCtrl,Equipment.YouCtrl | AttachedTo$ ParentTarget | TargetMin$ 0 | TargetMax$ 2\nOracle:Text.";
const FOX: &str =
    "Name:Test Courier Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nK:Shroud\nOracle:Text.";
const OWL: &str = "Name:Test Courier Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nK:Protection:Artifact:artifacts\nK:Protection:Enchantment:enchantments\nOracle:Text.";
const BELT: &str =
    "Name:Test Courier Belt\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Text.";
const CLOAK: &str =
    "Name:Test Courier Cloak\nManaCost:W\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const LIVING: &str = "Name:Test Courier Sled\nManaCost:2\nTypes:Artifact Creature Equipment Construct\nPT:2/3\nOracle:Text.";
const VOID: &str = "Name:Test Void Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[REVIVE, FOX, OWL, BELT, CLOAK, LIVING, VOID], &[]),
        1398,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.cards(A, Hand, &[NAME, "Test Void Wind", "Test Void Wind"]);
    sc.card(B, Battlefield, "Test Courier Fox");
    sc.cards(B, Graveyard, &["Test Courier Fox", "Test Courier Belt"]);
    let ids = sc.cards(
        A,
        Graveyard,
        &[
            "Test Courier Fox",
            "Test Courier Owl",
            "Test Courier Belt",
            "Test Courier Cloak",
            "Test Courier Sled",
            "Forest",
        ],
    );
    let s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("up to two target Aura and/or Equipment cards")
            && words.contains("attached to that creature"),
        "{words}"
    );
    (s, ids)
}
fn options(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect()
}

#[test]
fn choose_the_cards_separately_then_return_both_attached_to_the_new_creature() {
    let (mut s, c) = scene();
    s.cast(NAME);
    assert_eq!(options(&s), [c[0], c[1], c[4]]);
    s.target_object(c[0]);
    assert_eq!(options(&s), c[2..5]);
    s.target_object(c[2]);
    assert_eq!(options(&s), c[3..5]);
    s.target_object(c[3]).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let host = g.find(A, Battlefield, "Test Courier Fox").unwrap();
        assert_ne!(host, c[0]);
        for name in ["Test Courier Belt", "Test Courier Cloak"] {
            assert_eq!(
                g.st.object(g.find(A, Battlefield, name).unwrap())
                    .attached_to,
                Some(host)
            );
        }
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn both_a_missing_host_and_protection_leave_only_the_equipment_in_play() {
    for remove in [true, false] {
        let (mut s, c) = scene();
        s.cast(NAME)
            .target_object(c[usize::from(!remove)])
            .target_object(c[2])
            .target_object(c[3])
            .pay();
        if remove {
            s.cast("Test Void Wind")
                .target_object(c[0])
                .pay()
                .pass_all();
        }
        s.pass_all();
        let belt = s.find(A, Battlefield, "Test Courier Belt").unwrap();
        assert_eq!(s.st.object(belt).attached_to, None);
        assert_eq!(s.find(A, Graveyard, "Test Courier Cloak"), Some(c[3]));
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn an_illegal_attachment_is_skipped_and_an_empty_group_is_permitted() {
    for choose in [false, true] {
        let (mut s, c) = scene();
        s.cast(NAME).target_object(c[0]);
        if choose {
            s.target_object(c[2]).target_object(c[3]).pay();
            s.cast("Test Void Wind")
                .target_object(c[2])
                .pay()
                .pass_all();
        } else {
            s.respond(Response::Pick(vec![])).pay();
        }
        s.pass_all();
        let host = s.find(A, Battlefield, "Test Courier Fox").unwrap();
        assert!(s.find(A, Battlefield, "Test Courier Belt").is_none());
        assert_eq!(
            s.find(A, Battlefield, "Test Courier Cloak")
                .map(|a| s.st.object(a).attached_to),
            choose.then_some(Some(host))
        );
    }
}

#[test]
fn different_target_words_can_use_the_same_creature_equipment_but_it_enters_once() {
    let (mut s, c) = scene();
    s.cast(NAME).target_object(c[4]);
    assert!(options(&s).contains(&c[4]));
    s.target_object(c[4]).target_object(c[2]).pay().pass_all();
    let sled = s.find(A, Battlefield, "Test Courier Sled").unwrap();
    let belt = s.find(A, Battlefield, "Test Courier Belt").unwrap();
    assert_eq!(s.st.object(belt).attached_to, Some(sled));
    assert_eq!(s.count(|e| matches!(e, Event::Attached { .. })), 1);
}

#[test]
fn all_targets_illegal_means_no_resolution() {
    let (mut s, c) = scene();
    s.cast(NAME)
        .target_object(c[0])
        .respond(Response::Pick(vec![]))
        .pay();
    s.cast("Test Void Wind")
        .target_object(c[0])
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
}

#[test]
fn a_different_host_or_filter_remains_blocked() {
    assert!(forge_test_blockers(REVIVE).is_empty());
    for bad in [
        REVIVE.replace("ParentTarget", "Self"),
        REVIVE.replace("Aura.YouCtrl", "Aura"),
        REVIVE.replace("TargetMin$ 0", "TargetMin$ 1"),
        REVIVE.replace("TargetMax$ 2", "TargetMax$ X"),
        REVIVE.replace("Creature.YouCtrl", "Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
