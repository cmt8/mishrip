//! D-1036. CR 603.3c. An optional pair of modes with distinct player targets.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, events::StackExit,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Spring Drake";
const DRAKE:&str="Name:Test Spring Drake
ManaCost:3
Types:Creature Drake
PT:1/4
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Pair | TriggerDescription$ Text.
SVar:Pair:DB$ Charm | CharmNum$ 2 | Optional$ True | Choices$ Beast,Study,Grow | AdditionalDescription$ Use distinct players.
SVar:Beast:DB$ Token | ValidTgts$ Player | TargetUnique$ True | TokenScript$ test_spring_beast | TokenOwner$ ThisTargetedPlayer
SVar:Study:DB$ Draw | ValidTgts$ Player | TargetUnique$ True | NumCards$ 2 | SubAbility$ Pay
SVar:Pay:DB$ LoseLife | Defined$ ParentTarget | LifeAmount$ 3
SVar:Grow:DB$ PutCounterAll | ValidTgts$ Player | Placer$ TargetedPlayer | TargetUnique$ True | ValidCards$ Creature.TargetedPlayerCtrl | CounterType$ P1P1 | CounterNum$ 2
Oracle:Text.";
const TOKEN: &str =
    "Name:Test Spring Beast\nManaCost:no cost\nTypes:Creature Beast\nPT:1/1\nOracle:";
const SHIELD: &str = "Name:Test Spring Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Spring Mirror\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const CAT: &str =
    "Name:Test Spring Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nK:Shroud\nOracle:Text.";
const DOUBLE: &str = "Name:Test Spring Pool\nManaCost:0\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ You | ValidObject$ Permanent.inZoneBattlefield,Player | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[DRAKE, SHIELD, COPY, CAT, DOUBLE],
            &[("test_spring_beast", TOKEN)],
        ),
        1036,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc
}
fn pair(s: &mut Script, modes: &[u8]) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    s.pick(
        "pair",
        |_, o| matches!(o, OptionDesc::ModeGroup{modes:group} if group==modes),
    );
}
fn offered(s: &Script, p: PlayerId) -> bool {
    s.options().contains(&OptionDesc::Target {
        target: Target::Player(p),
    })
}
#[test]
fn decline_or_insufficient_targets_remove_the_trigger_before_priority() {
    for scarce in [false, true] {
        let mut sc = scene();
        if scarce {
            for p in [B, C] {
                sc.card(p, Battlefield, "Test Spring Veil");
            }
        }
        let mut s = Script::new(sc.build());
        if scarce {
            s.pass_all();
        } else {
            s.pass_all();
            let groups = s
                .options()
                .iter()
                .map(|o| match o {
                    OptionDesc::ModeGroup { modes } => modes.clone(),
                    _ => panic!("not a group"),
                })
                .collect::<Vec<_>>();
            assert_eq!(groups, [vec![], vec![0, 1], vec![0, 2], vec![1, 2]]);
            s.respond(Response::Pick(vec![0]));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::AbilityRemoved {
                    reason: StackExit::Abandoned,
                    ..
                }
            )),
            1
        );
    }
}

#[test]
fn each_mode_has_one_distinct_player_and_the_target_places_the_counters() {
    let mut sc = scene();
    let cat = sc.card(C, Battlefield, "Test Spring Cat");
    sc.card(C, Battlefield, "Test Spring Pool");
    let mut s = Script::new(sc.build());
    let drake = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(drake)).join(" ");
    assert!(
        text.contains("may choose two")
            && text.contains("target a different player")
            && text.contains("Target player puts"),
        "{text}"
    );
    pair(&mut s, &[1, 2]);
    s.target_player(B);
    assert!(!offered(&s, B) && offered(&s, A) && offered(&s, C));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_player(C).pass_all();
        assert_eq!(g.st.zones.hands[B.index()].len(), 2);
        assert_eq!(g.st.player(B).life, 37);
        assert_eq!(g.st.object(cat).counters_of(CounterKind::PlusOne), 4);
        assert_eq!(g.st.object(drake).counters_of(CounterKind::PlusOne), 0);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn an_empty_group_can_target_and_only_the_illegal_player_loses_their_mode() {
    let mut sc = scene();
    sc.card(B, Hand, "Test Spring Veil");
    let mut s = Script::new(sc.build());
    pair(&mut s, &[0, 2]);
    s.target_player(C);
    assert!(offered(&s, B));
    s.target_player(B)
        .pass()
        .cast("Test Spring Veil")
        .pay()
        .pass_all()
        .pass_all();
    let token = s.find(C, Battlefield, "Test Spring Beast").unwrap();
    assert_eq!(s.st.object(token).counters_of(CounterKind::PlusOne), 0);
    assert!(s.st.stack.is_empty());
}

#[test]
fn copies_keep_modes_and_can_swap_targets_without_duplicating_a_player() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Spring Mirror");
    let mut s = Script::new(sc.build());
    pair(&mut s, &[0, 1]);
    s.target_player(B).target_player(C);
    let id = s.st.stack[0].id;
    s.activate("Test Spring Mirror")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(offered(&s, C));
    s.target_player(C);
    assert!(!offered(&s, C) && offered(&s, B));
    s.target_player(B);
    assert_eq!(s.st.stack[1].modes, [0, 1]);
    s.pass_all();
    assert!(s.find(C, Battlefield, "Test Spring Beast").is_some());
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.player(C).life, 40);
    s.pass_all();
    assert!(s.find(B, Battlefield, "Test Spring Beast").is_some());
    assert_eq!(s.st.player(C).life, 37);
}
#[test]
fn reject_mixed_targets_and_a_different_placer() {
    for bad in [
        DRAKE.replace("TargetUnique$ True", "TargetUnique$ False"),
        DRAKE.replacen("ValidTgts$ Player", "ValidTgts$ Opponent", 1),
        DRAKE.replace("CharmNum$ 2", "CharmNum$ 1"),
        DRAKE.replace("Optional$ True", "Optional$ False"),
        DRAKE.replace("Placer$ TargetedPlayer", "Placer$ You"),
        DRAKE.replace("Creature.TargetedPlayerCtrl", "Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
