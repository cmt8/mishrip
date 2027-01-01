//! D-1273. CR 502.3, 603.7, 608.2b, 611.2a, 114. Invented cards.

use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Traveling Scholar";
const SCOUT: &str = "Name:Test Observer\nManaCost:3 G\nTypes:Creature Elf\nPT:2/2\nOracle:";
const RETURN: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "A:AB$ Effect | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2 | Triggers$ Observe | ForgetOnMoved$ Battlefield | Duration$ UntilYourNextTurn | RememberObjects$ Targeted | SpellDescription$ Text.\n\
    SVar:Observe:Mode$ DamageDealtOnce | CombatDamage$ True | ValidSource$ Creature.IsRemembered | Execute$ Learn | TriggerDescription$ Text.\n\
    SVar:Learn:DB$ Draw | Defined$ You";
const TAP: &str = "A:AB$ Tap | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | ValidTgts$ Permanent.nonLand | TargetMin$ 0 | TargetMax$ 2 | SubAbility$ Sleep | SpellDescription$ Text.\n\
    SVar:Sleep:DB$ Pump | Defined$ Targeted | Duration$ Permanent | KW$ HIDDEN This card doesn't untap during your next untap step.";
const STUDY: &str = "A:AB$ Draw | Cost$ SubCounter<7/LOYALTY> | Planeswalker$ True | Ultimate$ True | NumCards$ 3 | SubAbility$ Prize | SpellDescription$ Text.\n\
    SVar:Prize:DB$ Effect | Name$ Emblem | StaticAbilities$ Free | Duration$ Permanent\n\
    SVar:Free:Mode$ Continuous | Affected$ Card.nonLand+YouOwn | MayPlay$ True | MayPlayWithoutManaCost$ True | AffectedZone$ Hand | Description$ Text.";

fn card(ability: &str) -> String {
    format!(
        "Name:{NAME}\nManaCost:2 U\nTypes:Legendary Planeswalker Jace\nLoyalty:7\n{ability}\nOracle:Text."
    )
}

fn setup(ability: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[&card(ability), SCOUT, RETURN], &[]),
        1273,
    );
    let pw = sc.card(A, Zone::Battlefield, NAME);
    sc.counters(pw, CounterKind::LOYALTY, 7);
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    (sc, pw)
}

fn advance(s: &mut Script, player: PlayerId, step: Step, attackers: &[ObjectId]) {
    for _ in 0..160 {
        if s.st.turn.active == player && s.st.turn.step == step && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        if matches!(s.decision().prim, Primitive::Order) {
            s.respond(Response::Order((0..s.options().len()).collect()));
        } else {
            match s.kind() {
                ChoiceKind::Priority => {
                    s.pass();
                }
                ChoiceKind::DeclareAttackers => {
                    let picked = s
                        .options()
                        .iter()
                        .enumerate()
                        .filter_map(|(i, o)| match o {
                            OptionDesc::Attack { attacker, .. } if attackers.contains(attacker) => {
                                Some(i)
                            }
                            _ => None,
                        })
                        .collect();
                    s.respond(Response::Pick(picked));
                }
                ChoiceKind::DeclareBlockers => {
                    s.respond(Response::Pick(vec![]));
                }
                kind => panic!("unexpected {kind:?}"),
            }
        }
    }
    panic!("did not reach {step:?}")
}

#[test]
fn draws_for_both_simultaneous_sources_but_not_the_third_and_expires() {
    let (mut sc, pw) = setup(WATCH);
    let ids = sc.cards(A, Zone::Battlefield, &["Test Observer"; 3]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(pw)).join(" ");
    assert!(text.contains("either of those creatures"), "{text}");
    s.activate(NAME)
        .target_object(ids[0])
        .target_object(ids[1])
        .pass_all();
    assert_eq!(s.st.delayed.len(), 2);
    assert!(
        player_view(&s.st, B)
            .delayed
            .iter()
            .all(|d| d.until_your_turn && d.every_time)
    );
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::DelayedCreated {
                until_your_turn: true,
                ..
            }
        )),
        2
    );
    s.st = serde_json::from_slice(&serde_json::to_vec(&s.st).unwrap()).unwrap();
    advance(&mut s, A, Step::PostcombatMain, &ids);
    assert_eq!(s.st.zones.hands[0].len(), 2);
    advance(&mut s, B, Step::Upkeep, &[]);
    assert_eq!(s.st.delayed.len(), 2);
    advance(&mut s, A, Step::Upkeep, &[]);
    assert!(s.st.delayed.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::DelayedEnded { .. })), 2);
}

#[test]
fn only_the_still_legal_target_is_watched_even_on_the_opponents_turn() {
    let (mut sc, _) = setup(WATCH);
    let ids = sc.cards(B, Zone::Battlefield, &["Test Observer"; 2]);
    sc.card(A, Zone::Hand, "Test Retreat");
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_object(ids[0]).target_object(ids[1]);
    s.cast("Test Retreat")
        .target_object(ids[0])
        .pass_all()
        .pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects, vec![ids[1]]);
    advance(&mut s, B, Step::PostcombatMain, &ids[1..]);
    assert_eq!(s.st.zones.hands[0].len(), 1);
}

#[test]
fn no_target_means_no_listener() {
    let (mut sc, _) = setup(WATCH);
    sc.card(A, Zone::Battlefield, "Test Observer");
    let mut s = Script::new(sc.build());
    s.activate(NAME).respond(Response::Pick(vec![])).pass_all();
    assert!(s.st.delayed.is_empty());
}

#[test]
fn skips_each_controllers_next_untap_even_for_a_tapped_target() {
    let (mut sc, _) = setup(TAP);
    let a = sc.card(A, Zone::Battlefield, "Test Observer");
    let b = sc.card(B, Zone::Battlefield, "Test Observer");
    sc.tapped(a);
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .target_object(a)
        .target_object(b)
        .pass_all();
    assert!(s.st.object(a).tapped && s.st.object(b).tapped);
    advance(&mut s, A, Step::Upkeep, &[]);
    assert!(s.st.object(a).tapped && s.st.object(b).tapped);
    advance(&mut s, B, Step::Upkeep, &[]);
    assert!(s.st.object(a).tapped && !s.st.object(b).tapped);
    advance(&mut s, A, Step::Upkeep, &[]);
    assert!(!s.st.object(a).tapped);
}

#[test]
fn draw_before_the_emblem_then_cast_from_own_hand() {
    let (mut sc, _) = setup(STUDY);
    sc.card(A, Zone::Hand, "Test Observer");
    sc.card(A, Zone::Graveyard, "Test Observer");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast_with("Test Observer"));
    s.activate(NAME).pass_all();
    let order: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Drew { player: A, .. } => Some("draw"),
            Event::EmblemCreated { player: A, .. } => Some("emblem"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["draw", "draw", "draw", "emblem"]);
    s.cast_with("Test Observer").pass_all();
    assert!(s.find(A, Zone::Battlefield, "Test Observer").is_some());
    assert!(!s.can_cast_with("Test Observer"));
}

#[test]
fn reject_changed_instructions() {
    for bad in [
        WATCH.replace("CombatDamage$ True", "CombatDamage$ False"),
        WATCH.replace("Defined$ You", "Defined$ Opponent"),
        WATCH.replace("Battlefield", "Hand"),
        WATCH.replace("DamageDealtOnce", "DamageDone"),
        TAP.replace("Defined$ Targeted", "Defined$ Self"),
        STUDY.replace("AffectedZone$ Hand", "AffectedZone$ Exile"),
    ] {
        assert!(!forge_test_blockers(&card(&bad)).is_empty(), "{bad}");
    }
}
