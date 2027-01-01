//! D-1657. Triggered modes chosen at random during announcement.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BOOK: &str = "Name:Test Drifting Book\nManaCost:0\nTypes:Enchantment Creature Saga Bird\nPT:3/4\n\
 K:Chapter:2:Path,Path\n\
 SVar:Path:DB$ Charm | Choices$ Mark,Guard,Clash | Random$ True\n\
 SVar:Mark:DB$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 2 | SpellDescription$ Text.\n\
 SVar:Guard:DB$ PutCounter | ValidTgts$ Creature | CounterType$ SHIELD | CounterNum$ 1 | SubAbility$ Prize | SpellDescription$ Text.\n\
 SVar:Prize:DB$ GainLife | LifeAmount$ 1\n\
 SVar:Clash:DB$ Fight | Defined$ TriggeredCardLKICopy | ValidTgts$ Creature.OppCtrl | TargetMin$ 0 | TargetMax$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Air Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const ARCH: &str = "Name:Test Day Arch\nManaCost:3\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Path | TriggerDescription$ Text.\n\
 SVar:Path:DB$ Charm | Choices$ Shine,Fade | Random$ True\n\
 SVar:Shine:DB$ PutCounter | ValidTgts$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\n\
 SVar:Fade:DB$ Destroy | ValidTgts$ Creature.OppCtrl | SpellDescription$ Text.\nOracle:At the beginning of your end step, choose one at random —\\n• Put a +1/+1 counter on target creature you control.\\n• Destroy target creature an opponent controls.";

fn scene(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BOOK, FOX, ARCH], &[]),
        seed,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn only_legal_modes_can_be_selected() {
    for p in [None, Some(A), Some(B)] {
        let mut sc = scene(1657);
        sc.turn(A, Step::PostcombatMain);
        sc.card(A, Battlefield, "Test Day Arch");
        let fox = p.map(|p| sc.card(p, Battlefield, "Test Air Fox"));
        let mut s = Script::new(sc.build());
        s.pass_all();
        if let Some(id) = fox {
            assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
            assert_eq!(s.st.stack[0].modes, [u8::from(p == Some(B))]);
            s.target_object(id).pass_all();
            if p == Some(A) {
                assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
            } else {
                assert!(s.find(B, Graveyard, "Test Air Fox").is_some());
            }
        } else {
            assert!(s.st.stack.is_empty());
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.count(|e| matches!(e, Event::ModesChosen { .. })), 0);
        }
    }
}

#[test]
fn the_selected_mode_is_public_before_targets_and_is_stable_after_reloading() {
    let mut seen = [false; 3];
    for seed in 0..48 {
        let mut sc = scene(seed);
        let fox = sc.card(B, Battlefield, "Test Air Fox");
        let hand = sc.card(A, Hand, "Test Drifting Book");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(hand)).join(" ");
        assert!(
            words.to_lowercase().contains("choose one at random"),
            "{words}"
        );
        s.cast("Test Drifting Book").pay();
        let mut before = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        before.pass_all();
        assert_eq!(s.st.state_hash(), before.st.state_hash());
        assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
        let mode = s.st.stack[0].modes[0];
        seen[mode as usize] = true;
        for p in [A, B] {
            assert_eq!(player_view(&s.st, p).stack[0].modes, [mode]);
        }
        assert_eq!(
            s.count(|e| matches!(e,Event::ModesChosen{modes,..} if modes==&[mode])),
            1
        );
        let hash = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![usize::MAX])).is_err());
        assert_eq!(hash, s.st.state_hash());
        let mut after = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut after] {
            g.target_object(fox).pass_all();
            match mode {
                0 => assert_eq!(g.st.object(fox).counters_of(CounterKind::PlusOne), 2),
                1 => {
                    assert_eq!(g.st.object(fox).counters_of(CounterKind::SHIELD), 1);
                    assert_eq!(g.st.player(A).life, 41);
                }
                2 => assert!(g.find(B, Graveyard, "Test Air Fox").is_some()),
                _ => unreachable!(),
            }
        }
        assert_eq!(s.st.state_hash(), after.st.state_hash());
        if seen == [true; 3] {
            break;
        }
    }
    assert_eq!(seen, [true; 3]);
}

#[test]
fn reject_random_multi_mode_and_optional_combinations() {
    for bad in [
        ARCH.replace("Random$ True", "Random$ True | CharmNum$ 2"),
        ARCH.replace("Random$ True", "Random$ True | Optional$ True"),
        ARCH.replace("Random$ True", "Random$ False"),
        ARCH.replace("Random$ True", "Random$ True | ChoiceRestriction$ ThisTurn"),
        ARCH.replace("Shine,Fade", "Shine,Shine"),
        ARCH.replace("Shine,Fade", "Shine"),
        ARCH.replace("DB$ Charm", "DB$ Charm | Cost$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_copy_keeps_the_result_instead_of_rerolling() {
    let echo = "Name:Test Day Echo\nManaCost:2\nTypes:Artifact\n\
        A:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Card,Emblem | TargetType$ Triggered.YouCtrl | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
    let dial = "Name:Test Day Dial\nManaCost:4\nTypes:Artifact\n\
        T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Path | TriggerDescription$ Text.\n\
        SVar:Path:DB$ Charm | Choices$ Left,Right | Random$ True\n\
        SVar:Left:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\n\
        SVar:Right:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[echo, dial], &[]),
        1657,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.cards(A, Battlefield, &["Test Day Echo", "Test Day Dial"]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    let id = s.st.stack[0].id;
    let chosen = s.st.stack[0].modes[0];
    s.activate("Test Day Echo")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack[1].modes, [chosen]);
    assert_eq!(s.count(|e| matches!(e, Event::ModesChosen { .. })), 1);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 42 + 2 * i32::from(chosen));
}
