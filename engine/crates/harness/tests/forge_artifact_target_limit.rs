//! D-1649. See docs/rules-notes/d1649-artifact-target-limit.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STONE: &str = "Name:Test River Signal\nManaCost:2\nTypes:Artifact Clue\n\
A:AB$ Mana | Cost$ T | Produced$ Any | SpellDescription$ Text.\n\
A:AB$ Pump | Cost$ 1 T | TargetMin$ 0 | TargetMax$ N | ValidTgts$ Creature.YouCtrl | KW$ Haste | SubAbility$ Dash | SpellDescription$ Text.\n\
SVar:Dash:DB$ Effect | RememberObjects$ Targeted | ExileOnMoved$ Battlefield | StaticAbilities$ Block\n\
SVar:Block:Mode$ CantBlockBy | ValidAttacker$ Card.IsRemembered | ValidBlocker$ Creature.withoutHaste | Description$ Text.\n\
SVar:N:Count$Valid Clue.YouCtrl\nOracle:Up to X target creatures you control each gain haste until end of turn and can't be blocked this turn except by creatures with haste, where X is the number of Clues you control as you activate this ability.";
const NAME: &str = "Test River Signal";
const MAP: &str = "Name:Test Broken Map\nManaCost:2\nTypes:Artifact Clue\nOracle:Text.";
const UNIT: &str = "Name:Test River Guard\nManaCost:0\nTypes:Creature Elf\nPT:2/2\nOracle:Text.";
const GUARD: &str = "Test River Guard";
const FAST: &str =
    "Name:Test Swift Guard\nManaCost:2\nTypes:Creature Elf\nPT:2/2\nK:Haste\nOracle:Haste";
const LOST: &str = "Name:Test Crossing\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DULL: &str = "Name:Test Slumber\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";

fn game() -> (Script, [ObjectId; 3]) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[STONE, MAP, UNIT, FAST, LOST, DULL], &[]),
        1649,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &[NAME, "Test Broken Map", "Island"]);
    sc.cards(
        B,
        Battlefield,
        &["Test Broken Map", GUARD, "Test Swift Guard"],
    );
    sc.cards(A, Hand, &["Test Crossing", "Test Slumber"]);
    let ids = [0, 1, 2].map(|_| sc.card(A, Battlefield, GUARD));
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("Up to X target creatures you control")
            && text.contains("number of Clues you control as you activate"),
        "{text}"
    );
    s.activate(NAME);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert_eq!(s.options().len(), 3);
    (s, ids)
}
fn select(s: &mut Script, ids: &[ObjectId]) {
    let selection = ids
        .iter()
        .map(|id| {
            s.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Object(*id),
                    }
                })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(selection));
    s.pay();
}
fn blocks(s: &mut Script, attacker: ObjectId) {
    let slow = s.find(B, Battlefield, GUARD).unwrap();
    let fast = s.find(B, Battlefield, "Test Swift Guard").unwrap();
    s.pass_all().pass_all();
    let action = OptionDesc::Attack {
        attacker,
        defender: B,
    };
    for _ in 0..3 {
        if s.kind() != ChoiceKind::DeclareAttackers {
            break;
        }
        if s.options().contains(&action) {
            s.pick("attack", |_, o| *o == action);
        } else {
            s.respond(Response::Pick(vec![]));
        }
    }
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
    assert!(s.options().contains(&OptionDesc::Block {
        attacker,
        blocker: fast
    }));
    assert!(!s.options().contains(&OptionDesc::Block {
        attacker,
        blocker: slow
    }));
}

#[test]
fn announcement_caps_distinct_targets_and_is_not_repeated_after_losing_the_artifact() {
    let (mut s, ids) = game();
    for bad in [vec![0, 0], vec![0, 1, 2]] {
        let before = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(bad)).is_err());
        assert_eq!(before, s.st.state_hash());
    }
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        select(g, &ids[..2]);
        g.cast("Test Crossing").target(NAME).pass_all().pass_all();
        for (n, id) in ids.iter().enumerate() {
            assert_eq!(chars(&g.st, *id).keywords.contains(&Keyword::Haste), n < 2);
        }
        blocks(g, ids[1]);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn only_legal_targets_receive_the_rule_and_it_survives_losing_haste() {
    let (mut s, ids) = game();
    select(&mut s, &ids[..2]);
    s.cast("Test Crossing")
        .target_object(ids[0])
        .pass_all()
        .pass_all();
    assert!(chars(&s.st, ids[1]).keywords.contains(&Keyword::Haste));
    assert!(!chars(&s.st, ids[2]).keywords.contains(&Keyword::Haste));
    s.cast("Test Slumber").target_object(ids[1]).pass_all();
    assert!(!chars(&s.st, ids[1]).keywords.contains(&Keyword::Haste));
    blocks(&mut s, ids[1]);
}

#[test]
fn selecting_zero_is_legal_and_the_cost_is_still_paid() {
    let (mut s, ids) = game();
    select(&mut s, &[]);
    s.pass_all();
    assert!(s.st.object(s.find(A, Battlefield, NAME).unwrap()).tapped);
    assert!(
        ids.into_iter()
            .all(|id| !chars(&s.st, id).keywords.contains(&Keyword::Haste))
    );
}

#[test]
fn reject_other_controllers_target_ranges_blockers_and_durations() {
    for (before, after) in [
        ("Clue.YouCtrl", "Clue.OppCtrl"),
        ("Clue.YouCtrl", "Elf.YouCtrl"),
        ("Creature.YouCtrl", "Creature"),
        ("withoutHaste", "withoutReach"),
        ("TargetMin$ 0", "TargetMin$ 1"),
        ("Card.IsRemembered", "Card.Self"),
        (
            "ExileOnMoved$ Battlefield",
            "ExileOnMoved$ Battlefield | Duration$ Permanent",
        ),
    ] {
        assert!(
            !forge_test_blockers(&STONE.replace(before, after)).is_empty(),
            "{after}"
        );
    }
}

const FORT: &str = "Name:Test River Fort\nManaCost:2\nTypes:Artifact Clue\n\
A:AB$ Mana | Cost$ T | Produced$ Any | SpellDescription$ Text.\n\
A:AB$ Pump | Cost$ 1 T | TargetMin$ 0 | TargetMax$ N | ValidTgts$ Creature.YouCtrl | NumAtt$ +1 | KW$ Indestructible | SorcerySpeed$ True | SpellDescription$ Text.\n\
SVar:N:Count$Valid Clue.YouCtrl\nOracle:Up to X target creatures you control get +1/+0 and gain indestructible until end of turn, where X is the number of Clues you control as you activate this ability. Activate only as a sorcery.";
const FORT_NAME: &str = "Test River Fort";
fn protection(step: Step) -> (Script, [ObjectId; 3]) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FORT, MAP, UNIT, LOST], &[]),
        1493,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Plains", 5);
    }
    sc.cards(A, Battlefield, &[FORT_NAME, "Test Broken Map", "Island"]);
    sc.cards(B, Battlefield, &["Test Broken Map", GUARD]);
    sc.cards(A, Hand, &["Test Crossing"; 2]);
    let ids = [0, 1, 2].map(|_| sc.card(A, Battlefield, GUARD));
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, FORT_NAME).unwrap())).join(" ");
    assert!(
        text.contains("get +1/+0 and gain indestructible")
            && text.contains("number of Clues you control as you activate"),
        "{text}"
    );
    (s, ids)
}

#[test]
fn both_bonuses_follow_the_initial_target_group_and_expire_at_cleanup() {
    let (mut s, ids) = protection(Step::PrecombatMain);
    s.activate(FORT_NAME);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert_eq!(s.options().len(), 3);
    select(&mut s, &ids[..2]);
    s.cast("Test Crossing").target(FORT_NAME).pay().pass_all();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all();
        for (i, id) in ids.iter().enumerate() {
            let c = chars(&g.st, *id);
            assert_eq!(c.power, Some(if i < 2 { 3 } else { 2 }));
            assert_eq!(c.toughness, Some(2));
            assert_eq!(c.keywords.contains(&Keyword::Indestructible), i < 2);
        }
        g.cast("Test Crossing")
            .target_object(ids[0])
            .pay()
            .pass_all();
        assert!(g.st.still_there(ids[0]));
        for _ in 0..20 {
            if g.st.turn.active == B {
                break;
            }
            if g.kind() == ChoiceKind::DeclareAttackers {
                g.respond(Response::Pick(vec![]));
            } else {
                g.pass_all();
            }
        }
        assert_eq!(g.st.turn.active, B);
        assert_eq!(chars(&g.st, ids[0]).power, Some(2));
        assert!(
            !chars(&g.st, ids[1])
                .keywords
                .contains(&Keyword::Indestructible)
        );
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn allow_zero_and_only_apply_to_still_legal_targets() {
    for count in [0, 2] {
        let (mut s, ids) = protection(Step::PrecombatMain);
        s.activate(FORT_NAME);
        select(&mut s, &ids[..count]);
        if count > 0 {
            s.cast("Test Crossing")
                .target_object(ids[0])
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(
            chars(&s.st, ids[1])
                .keywords
                .contains(&Keyword::Indestructible),
            count > 0
        );
    }
    let (s, _) = protection(Step::BeginningOfCombat);
    let id = s.find(A, Battlefield, FORT_NAME).unwrap();
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
    );
}

#[test]
fn reject_other_pumps_and_counts() {
    for bad in [
        FORT.replace("NumAtt$ +1", "NumAtt$ +2"),
        FORT.replace("Clue.YouCtrl", "Clue.OppCtrl"),
        FORT.replace("Creature.YouCtrl", "Creature"),
        FORT.replace("SorcerySpeed$ True", "Duration$ Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
