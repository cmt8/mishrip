//! D-183. CR 110.5, 505.1, 603.4, 608.2a,h. Invented Forge cards.
//! See docs/rules-notes/d183-step-status.md.
use engine_core::actions::{GameAction, execute};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const TILT: &str = "Name:Test Dawn Tilt\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const UNTILT: &str = "Name:Test Dawn Rise\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Dawn Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FADE: &str = "Name:Test Dawn Fade\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Dawn Prism\nManaCost:0\nTypes:Artifact\n\
    A:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | SpellDescription$ Text.\n\
    Oracle:Copy target triggered ability you control.";
fn watcher(status: &str) -> String {
    format!(
        "Name:Test Dawn Herald\nManaCost:0\nTypes:Creature Scout\nPT:2/2\n\
    T:Mode$ Phase | Phase$ Draw | ValidPlayer$ You | PresentDefined$ Self | IsPresent$ Card.{status} | Execute$ Mark | TriggerDescription$ Text.\n\
    SVar:Mark:DB$ GainLife | LifeAmount$ 3\nOracle:At the beginning of your draw step, if this creature is {status}, you gain 3 life."
    )
}
fn scene(watch: &str, n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[watch, TILT, UNTILT, KILL, FADE, COPY], &[]),
        183,
    );
    for i in 0..n {
        sc.library(PlayerId(i), "Forest", 12);
    }
    // These watches need a draw step. Start at P0's second
    // upkeep because a duel skips the opening draw step (CR 103.8a).
    sc.turn(P0, Step::Upkeep);
    sc.st.turn.turn_number = u32::from(n) + 1;
    sc
}

#[test]
fn step_trigger_tests_only_its_own_status_at_both_checks() {
    for (status, answer) in [("tapped", "Test Dawn Rise"), ("untapped", "Test Dawn Tilt")] {
        let mut sc = scene(&watcher(status), 2);
        let a = sc.card(P0, Zone::Battlefield, "Test Dawn Herald");
        let b = sc.card(P0, Zone::Battlefield, "Test Dawn Herald");
        let hits = if status == "tapped" { a } else { b };
        sc.tapped(a);
        sc.card(P0, Zone::Hand, answer);
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(s.st.card_def(a)).join(" ");
        assert!(
            text.contains(&format!("if this creature is {status}")),
            "{text}"
        );
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Draw);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..}if *source==hits)),
            1
        );
        s.cast(answer)
            .target_object(hits)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(P0).life, 40);
    }
}

#[test]
fn source_really_was_tapped_or_untapped_as_it_left_for_original_and_copy() {
    for (status, change) in [
        ("tapped", None),
        ("untapped", None),
        ("tapped", Some("Test Dawn Rise")),
        ("untapped", Some("Test Dawn Tilt")),
    ] {
        for leave in ["Test Dawn Dust", "Test Dawn Fade"] {
            let mut sc = scene(&watcher(status), 2);
            let id = sc.card(P0, Zone::Battlefield, "Test Dawn Herald");
            if status == "tapped" {
                sc.tapped(id);
            }
            sc.card(P0, Zone::Battlefield, "Test Dawn Prism");
            sc.card(P0, Zone::Hand, leave);
            if let Some(name) = change {
                sc.card(P0, Zone::Hand, name);
            }
            let mut s = Script::new(sc.build());
            s.pass_all();
            let trigger = s.st.stack[0].id;
            if let Some(name) = change {
                s.cast(name).target_object(id).pay().pass_all();
            }
            s.cast(leave).target_object(id).pay().pass_all();
            let last = (status == "tapped") ^ change.is_some();
            assert_eq!(s.st.stack[0].facts.source_tapped, Some(last));
            s.activate("Test Dawn Prism")
                .target_object(trigger)
                .pay()
                .pass_all();
            assert_eq!(s.st.stack.len(), 2);
            assert_eq!(s.st.stack[1].facts.source_tapped, Some(last));
            let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
            for game in [&mut s, &mut saved] {
                game.pass_all().pass_all();
                assert_eq!(
                    game.st.player(P0).life,
                    if change.is_some() { 40 } else { 46 }
                );
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}

#[test]
fn triggered_ability_survives_the_departure_of_the_sources_owner() {
    let mut sc = scene(&watcher("tapped"), 3);
    let src = sc.card(P1, Zone::Battlefield, "Test Dawn Herald");
    sc.tapped(src);
    let helper = sc.card(P0, Zone::Battlefield, "Test Dawn Prism");
    let mut st = sc.build();
    let card = st.object(helper).card;
    execute(
        &mut st,
        GameAction::AddContinuous {
            source: helper,
            controller: P0,
            affected: vec![src],
            effects: vec![card_model::ContinuousEffect::GainControl],
            until_end_of_turn: false,
            card,
        },
    );
    let mut s = Script::new(st);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, P0);
    s.st.players[P1.index()].has_lost = true;
    execute(&mut s.st, GameAction::LeaveGame { player: P1 });
    assert!(!s.st.objects.contains_key(&src));
    assert_eq!(s.st.stack[0].facts.source_tapped, Some(true));
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 43);
}

#[test]
fn survival_checks_the_second_main_only_even_with_no_attackers() {
    let survival = watcher("tapped")
        .replace(
            "Phase$ Draw",
            "Phase$ Main | PhaseCount$ 2 | TriggerZones$ Battlefield",
        )
        .replace(
            "PresentDefined$ Self | IsPresent$ Card.tapped",
            "IsPresent$ Card.Self+tapped",
        );
    let mut sc = scene(&survival, 2);
    let src = sc.card(P0, Zone::Battlefield, "Test Dawn Herald");
    sc.tapped(src);
    let mut s = Script::new(sc.build());
    for _ in 0..50 {
        if s.st.turn.step == Step::PostcombatMain && s.kind() == ChoiceKind::Priority {
            break;
        }
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..}if *source==src)),
            0
        );
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected choice {k:?}"),
        };
    }
    assert_eq!(s.st.turn.step, Step::PostcombatMain);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 43);
}

#[test]
fn status_guards_do_not_default_other_sources_or_phases() {
    let valid = watcher("tapped");
    assert!(forge_test_blockers(&valid).is_empty());
    for bad in [
        valid.replace("PresentDefined$ Self", "PresentDefined$ Targeted"),
        valid.replace("Card.tapped", "Card.tapped+Blue"),
        valid.replace("Card.tapped", "Card.tapped | CheckSVar$ X"),
        valid.replace("Card.tapped", "Card.tapped | PresentZone$ Exile"),
        valid.replace("Card.tapped", "Card.tapped | PresentCompare$ GE2"),
        valid.replace("Card.tapped", "Card.tapped | NoResolvingCheck$ True"),
        valid.replace("Card.tapped", "Card.tapped | TriggerZones$ Hand"),
        valid.replace("Phase$ Draw", "Phase$ Main | PhaseCount$ 3"),
        valid.replace("Phase$ Draw", "Phase$ Main"),
        valid.replace("Phase$ Draw", "Phase$ Draw | PhaseCount$ 2"),
        valid.replace("Types:Creature Scout\nPT:2/2", "Types:Sorcery"),
        valid.replace("PresentDefined$ Self | IsPresent$ Card.tapped | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "accepted {bad}");
    }
}

#[test]
fn an_upkeep_payment_controls_whether_the_tapped_draw_trigger_fires() {
    let relic = "Name:Test Dawn Relic\nManaCost:0\nTypes:Artifact\n\
        R:Event$ Untap | ValidCard$ Card.Self | ValidStepTurnToController$ You | Layer$ CantHappen\n\
        T:Mode$ Phase | Phase$ Upkeep | TriggerZones$ Battlefield | ValidPlayer$ You | OptionalDecider$ You | Execute$ Rise | TriggerDescription$ Text.\n\
        SVar:Rise:AB$ Untap | Cost$ 1 | Defined$ Self\n\
        T:Mode$ Phase | Phase$ Draw | ValidPlayer$ You | PresentDefined$ Self | IsPresent$ Card.tapped | Execute$ Sting | TriggerDescription$ Text.\n\
        SVar:Sting:DB$ DealDamage | Defined$ You | NumDmg$ 2\n\
        Oracle:You may pay {1}. If you do, untap this artifact. It deals 2 damage to you.";
    for pay in [true, false] {
        let mut sc = scene(relic, 2);
        sc.turn(P1, Step::End);
        let id = sc.card(P0, Zone::Battlefield, "Test Dawn Relic");
        sc.tapped(id);
        sc.card(P0, Zone::Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert!(s.st.object(id).tapped);
        s.pass_all();
        s.pick("pay or decline", |_, o| {
            matches!(o, engine_core::OptionDesc::Decline) != pay
        })
        .pay();
        assert_eq!(s.st.object(id).tapped, !pay);
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Draw);
        assert_eq!(s.st.stack.len(), usize::from(!pay));
        if !pay {
            s.pass_all();
        }
        assert_eq!(s.st.player(P0).life, if pay { 40 } else { 38 });
    }
}

#[test]
fn a_triggered_player_draw_is_in_addition_to_the_turn_based_draw() {
    let mine = watcher("untapped")
        .replace(
            "ValidPlayer$ You",
            "ValidPlayer$ Player | TriggerZones$ Battlefield",
        )
        .replace(
            "DB$ GainLife | LifeAmount$ 3",
            "DB$ Draw | Defined$ TriggeredPlayer",
        );
    let mut sc = scene(&mine, 2);
    sc.turn(P1, Step::Upkeep);
    sc.card(P0, Zone::Battlefield, "Test Dawn Herald");
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.zones.hands[1].len(), 1);
    s.pass_all();
    assert_eq!(s.st.zones.hands[1].len(), 2);
    assert!(s.st.zones.hands[0].is_empty());
}
