//! D-615. See docs/rules-notes/d615-group-life-loss.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Pale Sentinel";
const WATCH: &str = "Name:Test Pale Sentinel\nManaCost:3\nTypes:Creature Spirit\nPT:2/2\n\
 T:Mode$ LifeLostAll | ValidPlayer$ Opponent | ValidAmountEach$ EQ1 | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | CounterType$ P1P1 | SubAbility$ Look\n\
 SVar:Look:DB$ Dig | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant\n\
 SVar:Grant:DB$ Effect | StaticAbilities$ Play | RememberObjects$ Remembered | Duration$ UntilYourNextEndStep | ForgetOnMoved$ Exile | SubAbility$ Done\n\
 SVar:Play:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Whenever one or more opponents each lose exactly 1 life, put a +1/+1 counter on Test Pale Sentinel. Exile the top card of your library. Until your next end step, you may play that card.";
const EACH: &str = "Name:Test Moon Light\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidPlayers$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Test Moon Light deals 1 damage to each player.";
const TWICE: &str = "Name:Test Twice Lost\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ Opponent | LifeAmount$ 1 | SubAbility$ Again | SpellDescription$ Text.\nSVar:Again:DB$ LoseLife | Defined$ Opponent | LifeAmount$ 1\nOracle:Each opponent loses 1 life. Each opponent loses 1 life.";
const DOUBLE: &str = "Name:Test Sunset Shade\nManaCost:2\nTypes:Artifact\n\
 R:Event$ LifeReduced | ValidPlayer$ Opponent | PlayerTurn$ True | ReplaceWith$ Double | ActiveZones$ Battlefield | Description$ Text.\n\
 SVar:Double:DB$ ReplaceEffect | VarName$ Amount | VarValue$ ReplaceCount$Amount/Twice\n\
 Oracle:If an opponent would lose life during your turn, they lose twice that much life instead.";
const PAY: &str = "Name:Test Pale Locket\nManaCost:1\nTypes:Artifact\nA:AB$ Draw | Cost$ PayLife<1> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Pay 1 life: Draw a card.";
const FOX: &str = "Name:Test Pale Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, EACH, TWICE, DOUBLE, PAY, FOX], &[]),
        615,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Hand, &["Test Moon Light", "Test Twice Lost"]);
    sc
}
#[test]
fn one_simultaneous_loss_triggers_once_and_uses_the_post_replacement_value() {
    for doubled in [false, true] {
        let mut sc = scene(Step::PrecombatMain);
        let id = sc.card(A, Battlefield, NAME);
        if doubled {
            sc.card(A, Battlefield, "Test Sunset Shade");
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("Whenever one or more opponents each lose exactly 1 life"),
            "{text}"
        );
        s.cast("Test Moon Light").pass_all();
        assert_eq!(s.st.player(A).life, 39);
        for p in [B, C] {
            assert_eq!(s.st.player(p).life, 39 - i32::from(doubled));
        }
        assert_eq!(s.st.stack.len(), usize::from(!doubled));
        if doubled {
            continue;
        }
        let n = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 1);
            let view = player_view(&g.st, C);
            assert_eq!(view.lasting.len(), 1);
            assert!(view.lasting[0].until_your_next_end_step);
            let card = g.find(A, Exile, "Forest").unwrap();
            assert!(g.has(|_, o| *o == OptionDesc::PlayLand { card }));
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn separate_instructions_can_trigger_twice_in_one_resolution() {
    let mut sc = scene(Step::PrecombatMain);
    let id = sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Twice Lost").pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1])).pass_all().pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(s.st.lasting.len(), 2);
}
#[test]
fn life_paid_by_an_opponent_triggers_and_life_paid_by_you_does_not() {
    let mut sc = scene(Step::PrecombatMain);
    sc.cards(A, Battlefield, &[NAME, "Test Pale Locket"]);
    sc.card(B, Battlefield, "Test Pale Locket");
    let mut s = Script::new(sc.build());
    s.activate("Test Pale Locket").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass().activate("Test Pale Locket").pay();
    assert_eq!(s.st.stack.len(), 3);
    assert_eq!(s.st.stack.last().unwrap().controller, A);
}
#[test]
fn combat_damage_is_totaled_for_each_defender_and_any_qualifying_opponent_is_enough() {
    for (attacks, want) in [(vec![B, B], 0), (vec![B, C], 1), (vec![B, B, C], 1)] {
        let mut sc = scene(Step::BeginningOfCombat);
        let id = sc.card(A, Battlefield, NAME);
        sc.tapped(id);
        for _ in &attacks {
            sc.card(A, Battlefield, "Test Pale Fox");
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        for defender in attacks {
            s.pick(
                "attack",
                |_, o| matches!(o,OptionDesc::Attack{defender:p,..} if *p==defender),
            );
        }
        for _ in 0..30 {
            if s.st.turn.step == Step::CombatDamage {
                break;
            }
            s.pass();
        }
        assert_eq!(s.st.turn.step, Step::CombatDamage);
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..} if *source==id)),
            want
        );
    }
}
#[test]
fn other_comparisons_and_single_player_references_stay_blocked() {
    for bad in [
        WATCH.replace("EQ1", "GE1"),
        WATCH.replace("EQ1", "EQ0"),
        WATCH.replace("EQ1", "EQ2"),
        WATCH.replace(" | ValidAmountEach$ EQ1", ""),
        WATCH.replace("Opponent |", "You |"),
        WATCH.replace("exactly 1", "at least 1"),
        WATCH.replace("DB$ Dig |", "DB$ Dig | Defined$ TriggeredPlayer |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
