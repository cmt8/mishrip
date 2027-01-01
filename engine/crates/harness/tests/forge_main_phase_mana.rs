//! D-608. See docs/rules-notes/d608-main-phase-mana.md.
use card_model::{ManaType::Red, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Blue Carpet";
const WATCH: &str = "Name:Test Blue Carpet\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ Main1,Main2 | ValidPlayer$ You | OptionalDecider$ You | TriggerZones$ Battlefield | Execute$ Count | ResolvedLimit$ 1 | TriggerDescription$ Text.\n\
 SVar:Count:DB$ Pump | ValidTgts$ Opponent | IsCurse$ True | SubAbility$ Produce\n\
 SVar:Produce:DB$ Mana | Amount$ N | Produced$ Any\n\
 SVar:N:Count$Valid Island.TargetedPlayerCtrl\n\
 Oracle:At the beginning of each of your main phases, if you haven't added mana with this ability this turn, you may add X mana of any one color, where X is the number of Islands target opponent controls.";
const LAND: &str = "Name:Test Blue Bay\nManaCost:no cost\nTypes:Land Island Mountain\nOracle:";
const FALL: &str = "Name:Test Wave Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Destroy target land.";
const COPY: &str = "Name:Test Blue Mirror\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const STOP: &str = "Name:Test Wave Pause\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | TgtPrompt$ Select target triggered ability | SpellDescription$ Text.\nOracle:Counter target triggered ability.";
const PAIR: &str = "Name:Test Two Waves\nManaCost:0\nTypes:Instant\nA:SP$ AddPhase | ExtraPhase$ Combat | FollowedBy$ Main2 | ConditionPhases$ Main1,Main2 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, LAND, FALL, COPY, STOP, PAIR], &[]),
        608,
    );
    sc.turn(A, Step::Upkeep);
    for p in [A, B, C] {
        sc.library(p, "Forest", 14);
    }
    sc.cards(
        A,
        Hand,
        &["Test Wave Pause", "Test Wave Break", "Test Two Waves"],
    );
    sc.cards(A, Battlefield, &[NAME, "Test Blue Mirror", "Island"]);
    sc.cards(
        B,
        Battlefield,
        &["Test Blue Bay", "Island", "Island", "Mountain"],
    );
    let mut s = Script::new(sc.build());
    until(&mut s, Step::PrecombatMain);
    s
}
fn until(s: &mut Script, phase: Step) {
    for _ in 0..64 {
        if s.st.turn.step == phase {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("missed {phase:?}");
}
fn answer(s: &mut Script, yes: bool) {
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::MayAbility));
    s.pick("decision", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
fn choose(s: &mut Script, n: u32) {
    assert_eq!(s.kind(), ChoiceKind::ChooseColor);
    assert_eq!(s.options().len(), 5);
    s.pick("red", |_, o| *o == OptionDesc::Mana { mana: Red });
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], n);
    assert_eq!(s.st.actions_taken_this_turn.len(), 1);
}
#[test]
fn choose_an_opponent_before_the_optional_effect_and_count_current_lands_on_resolution() {
    let mut s = scene();
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert_eq!(text, WATCH.split_once("Oracle:").unwrap().1);
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    assert_eq!(
        s.options(),
        [B, C].map(|p| OptionDesc::Target {
            target: Target::Player(p)
        })
    );
    s.target_player(B);
    let id = s.find(B, Battlefield, "Island").unwrap();
    s.cast("Test Wave Break")
        .target_object(id)
        .pass_all()
        .pass_all();
    answer(&mut s, true);
    assert!(player_view(&s.st, B).decision.is_none());
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, 2);
        until(g, Step::PostcombatMain);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.player(A).mana_pool.amounts[Red.index()], 0);
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn zero_decline_and_counter_leave_the_next_main_phase_available() {
    for mode in 0..3 {
        let mut s = scene();
        s.target_player(if mode == 0 { C } else { B });
        if mode == 2 {
            let id = s.st.stack[0].id;
            s.cast("Test Wave Pause").target_object(id).pass_all();
        } else {
            s.pass_all();
            answer(&mut s, mode == 0);
        }
        assert!(s.st.actions_taken_this_turn.is_empty());
        s.cast("Test Two Waves").pass_all();
        until(&mut s, Step::PostcombatMain);
        s.target_player(B).pass_all();
        answer(&mut s, true);
        choose(&mut s, 3);
        s.pass_all();
        until(&mut s, Step::PostcombatMain);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn adding_mana_through_a_copy_prevents_the_original_from_adding_more() {
    let mut s = scene();
    s.target_player(B);
    let id = s.st.stack[0].id;
    s.activate("Test Blue Mirror")
        .target_object(id)
        .pay()
        .pass_all();
    s.target_player(B).pass_all();
    answer(&mut s, true);
    choose(&mut s, 3);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 3);
}
#[test]
fn refuse_other_amounts_scopes_and_semantic_modifiers() {
    for bad in [
        WATCH.replace("Main1,Main2", "Main1"),
        WATCH.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        WATCH.replace("Island.TargetedPlayerCtrl", "Island.YouCtrl"),
        WATCH.replace("Island.TargetedPlayerCtrl", "Swamp.TargetedPlayerCtrl"),
        WATCH.replace("IsCurse$ True", "IsCurse$ True | NumAtt$ 1"),
        WATCH.replace("Produced$ Any", "Produced$ Combo Any"),
        WATCH.replace("ResolvedLimit$ 1", "ResolvedLimit$ 2"),
        WATCH.replace(
            "if you haven't added mana with this ability this turn, ",
            "",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
