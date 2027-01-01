//! D-613. See docs/rules-notes/d613-next-end-step.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, events::Until, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Dawn Flash";
const LOOK: &str = "Name:Test Dawn Flash\nManaCost:0\nTypes:Instant\n\
 A:SP$ Dig | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant | SpellDescription$ Text.\n\
 SVar:Grant:DB$ Effect | StaticAbilities$ Play | RememberObjects$ Remembered | Duration$ UntilYourNextEndStep | ForgetOnMoved$ Exile | SubAbility$ Done\n\
 SVar:Play:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Exile the top card of your library. You may play it until your next end step.";
const SPELL: &str = "Name:Test Quick Exit\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:You gain 2 life.";
const QUICK: &str = "Test Quick Exit";
fn scene(active: PlayerId, step: Step, top: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LOOK, SPELL], &[]),
        613,
    );
    sc.turn(active, step);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
        sc.cards(p, Hand, &[NAME, NAME]);
        sc.card(p, Library, QUICK);
        sc.card(p, Library, top);
    }
    Script::new(sc.build())
}
fn advance(s: &mut Script, active: PlayerId, step: Step) {
    for _ in 0..80 {
        if s.st.turn.active == active && s.st.turn.step == step && s.decision().player == active {
            return;
        }
        s.pass();
    }
    panic!("failed to reach {step:?}");
}
#[test]
fn a_permission_created_before_my_end_step_expires_as_the_step_begins() {
    let mut s = scene(A, Step::PostcombatMain, QUICK);
    let spell = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.to_lowercase()
            .contains("until your next end step, you may play that card"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    let card = s.find(A, Exile, QUICK).unwrap();
    assert!(s.can_cast(QUICK));
    assert!(s.events.iter().any(|e|matches!(e,Event::MayPlay{player,cards,until:Until::YourNextEndStep,..} if *player==A && cards==&[card])));
    for p in [A, B] {
        let view = player_view(&s.st, p);
        assert_eq!(view.lasting.len(), 1);
        let l = &view.lasting[0];
        assert!(l.until_your_next_end_step && !l.until_end_of_turn && !l.until_your_next_turn);
        assert_eq!(l.objects, [card]);
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let n = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass();
        assert!(!g.can_cast(QUICK));
        g.pass();
        assert_eq!(g.st.turn.step, Step::End);
        assert!(g.st.lasting.is_empty());
        assert!(!g.can_cast(QUICK));
        assert_eq!(g.find(A, Exile, QUICK), Some(card));
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_opponents_end_step_does_not_expire_my_permission_and_land_timing_still_applies() {
    let mut s = scene(B, Step::PostcombatMain, "Mountain");
    s.cast(NAME).pass_all().pass().cast(NAME).pass_all();
    let card = s.find(A, Exile, "Mountain").unwrap();
    let playable = |s: &Script| s.has(|_, o| *o == OptionDesc::PlayLand { card });
    assert_eq!(s.st.lasting.len(), 2);
    advance(&mut s, B, Step::End);
    assert_eq!(s.st.lasting.len(), 1);
    assert_eq!(s.st.lasting[0].controller, A);
    s.pass();
    assert!(!playable(&s));
    advance(&mut s, A, Step::PrecombatMain);
    assert!(playable(&s));
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card });
    assert!(s.find(A, Battlefield, "Mountain").is_some());
    assert!(
        player_view(&s.st, B)
            .lasting
            .iter()
            .all(|e| !e.objects.contains(&card))
    );
}
#[test]
fn a_permission_created_during_my_end_step_survives_cleanup() {
    for cast in [false, true] {
        let mut s = scene(A, Step::End, QUICK);
        s.cast(NAME).pass_all();
        let card = s.find(A, Exile, QUICK).unwrap();
        let playable = |s: &Script| s.has(|_, o| *o == OptionDesc::CastSpell { card });
        advance(&mut s, B, Step::End);
        assert!(!playable(&s));
        s.pass();
        assert!(playable(&s));
        if cast {
            s.pick("cast exiled card", |_, o| {
                *o == OptionDesc::CastSpell { card }
            })
            .pass_all();
            assert_eq!(s.st.player(A).life, 42);
            assert!(s.find(A, Graveyard, QUICK).is_some());
        } else {
            advance(&mut s, A, Step::PostcombatMain);
            assert!(playable(&s));
        }
        advance(&mut s, A, Step::End);
        assert!(s.st.lasting.is_empty());
        assert!(!playable(&s));
    }
}
#[test]
fn other_boundaries_and_zones_are_blocked() {
    for bad in [
        LOOK.replace("UntilYourNextEndStep", "UntilNextEndStep"),
        LOOK.replace("until your next end step", "until your next turn"),
        LOOK.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Graveyard"),
        LOOK.replace("AffectedZone$ Exile", "AffectedZone$ Graveyard"),
        LOOK.replace(" | ForgetOnMoved$ Exile", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_discard_trigger_during_an_opponents_turn_keeps_the_card_until_my_end_step() {
    let watcher=LOOK.replace("Types:Instant\nA:SP$ Dig","Types:Enchantment\nT:Mode$ DiscardedAll | ValidPlayer$ You | ValidCard$ Card | TriggerZones$ Battlefield | Execute$ Look | TriggerDescription$ Text.\nSVar:Look:DB$ Dig | Defined$ You")
        .replace(" | SpellDescription$ Text.","")
        .replace("RememberObjects$ Remembered","RememberObjects$ RememberedCard")
        .replace("Oracle:Exile","Oracle:Whenever you discard one or more cards, exile");
    let outlet = "Name:Test Night Trade\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ Discard<2/Card> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Discard two cards: You gain 1 life.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&watcher, SPELL, outlet], &[]),
        613,
    );
    sc.turn(B, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &[NAME, "Test Night Trade"]);
    sc.cards(A, Hand, &["Forest", "Forest"]);
    sc.card(A, Library, QUICK);
    let mut s = Script::new(sc.build());
    s.pass().activate("Test Night Trade");
    if s.kind() == engine_core::ChoiceKind::Discard {
        s.respond(engine_core::Response::Pick(vec![0, 1]))
            .keep_graveyard_order();
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.lasting.len(), 1);
    advance(&mut s, A, Step::PrecombatMain);
    assert!(s.can_cast(QUICK));
    advance(&mut s, A, Step::End);
    assert!(!s.can_cast(QUICK));
}
