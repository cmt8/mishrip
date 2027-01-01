//! D-929. CR 301.5, 303.4, 508.1 and 603.2c.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Dune Captain";
const CAPTAIN: &str = "Name:Test Dune Captain\nManaCost:0\nTypes:Creature Soldier\nPT:1/4\n\
 T:Mode$ Attacks | ValidCard$ Creature.enchanted+YouCtrl,Creature.YouCtrl+equipped | Execute$ Rush | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Rush:DB$ Pump | Defined$ TriggeredAttackerLKICopy | KW$ Double Strike\nOracle:Text.";
const FOX: &str = "Name:Test Dune Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/4\nOracle:Text.";
const BLADE: &str =
    "Name:Test Dune Blade\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:0\nOracle:Equip {0}";
const AURA: &str = "Name:Test Dune Cloak\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const BOUNCE: &str = "Name:Test Dune Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(captain: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[captain, FOX, BLADE, AURA, BOUNCE], &[]),
        929,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc
}
fn attack(s: &mut Script, ids: &[ObjectId]) {
    for _ in 0..60 {
        match s.kind() {
            ChoiceKind::DeclareAttackers => {
                let picks = s
                    .options()
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| {
                        matches!(o,OptionDesc::Attack{attacker,..} if ids.contains(attacker))
                            .then_some(i)
                    })
                    .collect();
                s.respond(Response::Pick(picks));
            }
            ChoiceKind::Priority if s.st.turn.step == Step::DeclareAttackers => return,
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::OrderTriggers | ChoiceKind::DeclareBlockers => return,
            k => panic!("{k:?}"),
        }
    }
    panic!("no attack");
}
#[test]
fn either_attachment_qualifies_once_and_control_of_the_attachment_is_irrelevant() {
    for (aura, blade) in [(true, true), (false, true), (true, false), (false, false)] {
        let mut sc = scene(CAPTAIN);
        let fox = sc.card(A, Battlefield, "Test Dune Fox");
        if aura {
            let id = sc.card(B, Battlefield, "Test Dune Cloak");
            sc.attach(id, fox);
        }
        if blade {
            let id = sc.card(B, Battlefield, "Test Dune Blade");
            sc.attach(id, fox);
        }
        let mut s = Script::new(sc.build());
        let captain = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(captain)).join(" ");
        assert!(
            text.contains("enchanted") && text.contains("equipped"),
            "{text}"
        );
        attack(&mut s, &[fox]);
        assert_eq!(s.st.stack.len(), usize::from(aura || blade));
        if aura || blade {
            s.pass_all();
        }
        assert_eq!(chars(&s.st, fox).has(Keyword::DoubleStrike), aura || blade);
        assert!(!chars(&s.st, captain).has(Keyword::DoubleStrike));
    }
}
#[test]
fn separate_attackers_remain_distinct_after_an_attachment_leaves() {
    let mut sc = scene(CAPTAIN);
    let ids = sc.cards(
        A,
        Battlefield,
        &["Test Dune Fox", "Test Dune Fox", "Test Dune Fox"],
    );
    let blade = sc.card(A, Battlefield, "Test Dune Blade");
    let aura = sc.card(B, Battlefield, "Test Dune Cloak");
    sc.attach(blade, ids[0]);
    sc.attach(aura, ids[1]);
    sc.card(A, Hand, "Test Dune Recall");
    let mut s = Script::new(sc.build());
    attack(&mut s, &ids);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Order(vec![1, 0]))
            .cast("Test Dune Recall")
            .target_object(aura)
            .pay()
            .pass_all()
            .pass_all()
            .pass_all();
        for (i, id) in ids.iter().copied().enumerate() {
            assert_eq!(chars(&g.st, id).has(Keyword::DoubleStrike), i < 2);
        }
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn an_opponents_attacker_is_excluded_from_both_alternatives() {
    let mut sc = scene(CAPTAIN);
    sc.turn(B, Step::PrecombatMain);
    let fox = sc.card(B, Battlefield, "Test Dune Fox");
    for name in ["Test Dune Blade", "Test Dune Cloak"] {
        let id = sc.card(A, Battlefield, name);
        sc.attach(id, fox);
    }
    let mut s = Script::new(sc.build());
    attack(&mut s, &[fox]);
    assert!(s.st.stack.is_empty());
    assert!(!chars(&s.st, fox).has(Keyword::DoubleStrike));
}
#[test]
fn unknown_alternative_and_missing_subject_do_not_silently_narrow() {
    for bad in [
        CAPTAIN.replace("equipped", "equippedBySomethingUnknown"),
        CAPTAIN.replace("TriggeredAttackerLKICopy", "TriggeredBlockerLKICopy"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_blocker_meeting_two_stat_checks_is_one_occurrence() {
    let source = CAPTAIN
        .replace("Mode$ Attacks", "Mode$ Blocks")
        .replace(
            "Creature.enchanted+YouCtrl,Creature.YouCtrl+equipped",
            "Creature.OppCtrl+powerLE1,Creature.OppCtrl+toughnessLE1",
        )
        .replace(
            "Pump | Defined$ TriggeredAttackerLKICopy | KW$ Double Strike",
            "DealDamage | Defined$ TriggeredBlockerController | NumDmg$ 1",
        );
    for (pt, expected) in [("1/1", 1), ("1/2", 1), ("2/1", 1), ("2/2", 0)] {
        let blocker = FOX.replace("2/4", pt);
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&source, &blocker], &[]),
            929,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.turn(A, Step::BeginningOfCombat);
        sc.card(A, Battlefield, NAME);
        sc.card(B, Battlefield, "Test Dune Fox");
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pick("attack", |_, o| matches!(o, OptionDesc::Attack { .. }))
            .pass_all()
            .pick("block", |_, o| matches!(o, OptionDesc::Block { .. }));
        assert_eq!(s.st.stack.len(), expected);
        if expected == 1 {
            s.pass_all();
            assert_eq!(s.st.player(B).life, 39);
        }
    }
}
