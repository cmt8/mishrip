//! D-810. See docs/rules-notes/d810-controller-graveyard-pair.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const GATE: &str = "Test Burrow Gate";
const ANT: &str = "Test Ripe Ant";
const WREN: &str = "Test Tired Wren";
const FIXED: &str = "Test Silent Ox";
const SWAP: &str = "Name:Test Burrow Gate\nManaCost:3\nTypes:Artifact\n\
 A:AB$ Pump | Cost$ T | ValidTgts$ Creature | RememberObjects$ ThisTargetedCard | SubAbility$ Find | SpellDescription$ Text.\n\
 SVar:Find:DB$ Pump | ValidTgts$ Creature | TargetsWithDefinedController$ ParentTargetedController | TgtZone$ Graveyard | PumpZone$ Graveyard | ImprintCards$ ThisTargetedCard | SubAbility$ Check\n\
 SVar:Check:DB$ Branch | BranchConditionSVar$ CountBoth | BranchConditionSVarCompare$ GE2 | TrueSubAbility$ Spend | FalseSubAbility$ Done\n\
 SVar:CountBoth:SVar$Field/Plus.Yard\n\
 SVar:Field:Remembered$Valid Creature.sharesControllerWith Imprinted\n\
 SVar:Yard:Imprinted$Valid Creature.sharesControllerWith Remembered\n\
 SVar:Spend:DB$ SacrificeAll | ValidCards$ Card.IsRemembered | SubAbility$ Bring\n\
 SVar:Bring:DB$ ChangeZone | Defined$ Imprinted | Origin$ Graveyard | Destination$ Battlefield | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True\nOracle:Text.";
const ECHO: &str = "Name:Test Burrow Echo\nManaCost:0\nTypes:Instant\n\
 A:SP$ CopySpellAbility | TargetType$ Activated,Triggered,Instant,Sorcery | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target activated or triggered ability or instant or sorcery spell. You may choose new targets for the copy.";
fn scene() -> Scenario {
    let sleepy = "Name:Test Tired Wren\nManaCost:1\nTypes:Creature Bird\nPT:2/1\n\
 R:Event$ Moved | ValidCard$ Permanent | Destination$ Battlefield | ReplaceWith$ Rest | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.\n\
 SVar:Rest:DB$ Tap | ETB$ True | Defined$ ReplacedCard\nOracle:Text.";
    let ant = "Name:Test Ripe Ant\nManaCost:G\nTypes:Creature Insect\nPT:1/1\nOracle:";
    let ox = "Name:Test Silent Ox\nManaCost:2\nTypes:Creature Ox\nPT:1/2\n\
 S:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\nOracle:Text.";
    let banish = "Name:Test Burrow Seal\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
    let take = "Name:Test Burrow Lure\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let destroy = "Name:Test Burrow Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SWAP, sleepy, ant, ox, banish, take, destroy, ECHO], &[]),
        810,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, GATE);
    sc.cards(
        A,
        Hand,
        &[
            "Test Burrow Seal",
            "Test Burrow Lure",
            "Test Burrow Break",
            "Test Burrow Echo",
        ],
    );
    sc
}
fn targets(s: &Script) -> Vec<ObjectId> {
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
fn no_activation_without_a_legal_pair() {
    let mut sc = scene();
    sc.card(B, Battlefield, ANT);
    sc.card(B, Graveyard, GATE);
    sc.card(C, Graveyard, ANT);
    let s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
}
#[test]
fn first_choice_reserves_the_second_and_entry_sees_the_departing_permanent() {
    let mut sc = scene();
    sc.card(A, Battlefield, ANT);
    let bird = sc.card(B, Battlefield, WREN);
    let ant = sc.card(B, Graveyard, ANT);
    sc.card(C, Graveyard, WREN);
    let mut s = Script::new(sc.build());
    let gate = s.find(A, Battlefield, GATE).unwrap();
    let text = rules_text(s.st.card_def(gate)).join(" ");
    assert!(
        text.contains("target creature card in that player's graveyard"),
        "{text}"
    );
    s.activate(GATE);
    assert_eq!(targets(&s), [bird]);
    s.target_object(bird);
    assert_eq!(targets(&s), [ant]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(ant).pay().pass_all();
        let new = g.find(B, Battlefield, ANT).unwrap();
        assert_ne!(new, ant);
        assert!(g.st.object(new).tapped);
        assert_eq!(g.st.object(new).controller, B);
        assert!(g.find(B, Graveyard, WREN).is_some());
        assert_eq!(
            g.count(|e| matches!(e, Event::Sacrificed { player: B, .. })),
            1
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn one_illegal_target_leaves_the_other_alone_and_both_illegal_fizzle() {
    for which in ["graveyard", "battlefield", "controller", "both"] {
        let mut sc = scene();
        let bird = sc.card(B, Battlefield, WREN);
        let ant = sc.card(B, Graveyard, ANT);
        let mut s = Script::new(sc.build());
        s.activate(GATE)
            .target_object(bird)
            .target_object(ant)
            .pay();
        if matches!(which, "battlefield" | "both") {
            s.cast("Test Burrow Break")
                .target_object(bird)
                .pay()
                .pass_all();
        }
        if matches!(which, "graveyard" | "both") {
            s.cast("Test Burrow Seal")
                .target_object(ant)
                .pay()
                .pass_all();
        }
        if which == "controller" {
            s.cast("Test Burrow Lure")
                .target_object(bird)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
        assert!(s.find(B, Battlefield, ANT).is_none());
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(which == "both"),
            "{which}"
        );
    }
}
#[test]
fn cr_609_3_return_the_card_even_if_sacrifice_is_impossible() {
    let mut sc = scene();
    let ox = sc.card(B, Battlefield, FIXED);
    let ant = sc.card(B, Graveyard, ANT);
    let mut s = Script::new(sc.build());
    s.activate(GATE)
        .target_object(ox)
        .target_object(ant)
        .pay()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
    assert_eq!(s.find(B, Battlefield, FIXED), Some(ox));
    assert!(s.find(B, Battlefield, ANT).is_some());
}
#[test]
fn the_permanent_can_have_a_different_owner() {
    let mut sc = scene();
    let bird = sc.card(B, Battlefield, WREN);
    let ant = sc.card(A, Graveyard, ANT);
    sc.card(B, Graveyard, ANT);
    let mut s = Script::new(sc.build());
    s.cast("Test Burrow Lure")
        .target_object(bird)
        .pay()
        .pass_all();
    s.activate(GATE).target_object(bird);
    assert_eq!(targets(&s), [ant]);
    s.target_object(ant).pay().pass_all();
    assert!(s.find(B, Graveyard, WREN).is_some());
    assert!(s.find(A, Battlefield, ANT).is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::Sacrificed { player: A, .. })),
        1
    );
}
#[test]
fn cr_115_7e_copy_can_change_both_slots_to_a_new_matching_pair() {
    let mut sc = scene();
    let original = sc.card(A, Battlefield, ANT);
    let first = sc.card(A, Graveyard, WREN);
    let other = sc.card(B, Battlefield, ANT);
    let second = sc.card(B, Graveyard, WREN);
    let alternate = sc.card(B, Graveyard, FIXED);
    sc.card(C, Battlefield, ANT);
    let mut s = Script::new(sc.build());
    s.activate(GATE)
        .target_object(original)
        .target_object(first)
        .pay();
    let id = s.st.stack[0].id;
    s.cast("Test Burrow Echo")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(targets(&s).contains(&other));
    assert!(targets(&s).iter().all(|x| *x == other || *x == original));
    s.target_object(other);
    assert_eq!(targets(&s), [second, alternate]);
    s.target_object(second).pass_all().pass_all();
    for p in [A, B] {
        assert!(s.find(p, Battlefield, WREN).is_some());
        assert!(s.find(p, Graveyard, ANT).is_some());
    }
}
#[test]
fn reject_other_links_references_and_incomplete_checks() {
    for bad in [
        SWAP.replace("GE2", "GE1"),
        SWAP.replace("ThisTargetedCard", "Targeted"),
        SWAP.replace("ParentTargetedController", "You"),
        SWAP.replace("PumpZone$ Graveyard", "PumpZone$ Hand"),
        SWAP.replace(
            "Creature.sharesControllerWith Imprinted",
            "Artifact.sharesControllerWith Imprinted",
        ),
        SWAP.replace("Card.IsRemembered", "Card.Self"),
        SWAP.replace("Destination$ Battlefield", "Destination$ Hand"),
        SWAP.replace("ClearImprinted$ True", "ClearImprinted$ False"),
        SWAP.replace("Defined$ Imprinted", "Defined$ Imprinted | Tapped$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
