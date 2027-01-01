//! D-1167. Private choices and completion of CR 701.22 and 701.25.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Marsh Reader\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ Scry | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ See | TriggerDescription$ Text.\n\
 T:Mode$ Surveil | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ See | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:See:DB$ Draw\nOracle:Text.";
const COUNT: &str = "Name:Test Marsh Mark\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ Scry | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggerCount$ScryNum\nOracle:Text.";
const SCRY: &str = "Name:Test Glimpse\nManaCost:0\nTypes:Instant\nA:SP$ Scry | ScryNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SURVEIL: &str = "Name:Test Glimpse\nManaCost:0\nTypes:Instant\nA:SP$ Surveil | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str, spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, spell], &[]),
        1167,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Glimpse");
    sc
}
#[test]
fn paired_trigger_draws_after_the_graveyard_or_bottom_move_once() {
    for (spell, prompt) in [
        (SCRY, ChoiceKind::ScryBottom),
        (SURVEIL, ChoiceKind::SurveilGraveyard),
    ] {
        let mut sc = scene(WATCH, spell);
        let reader = sc.card(A, Battlefield, "Test Marsh Reader");
        sc.card(B, Battlefield, "Test Marsh Reader");
        sc.cards(A, Library, &["Mountain", "Forest", "Island"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(reader)).join(" ");
        assert!(
            text.contains("Whenever you scry or surveil, draw a card."),
            "{text}"
        );
        s.cast("Test Glimpse").pass_all();
        assert_eq!(s.kind(), prompt);
        assert!(player_view(&s.st, B).revealed.is_empty());
        s.respond(Response::Pick(vec![0]));
        assert_eq!(s.st.stack.len(), 1);
        assert!(s.st.zones.hands[A.index()].is_empty());
        assert_eq!(s.find(A, Graveyard, "Island").is_some(), spell == SURVEIL);
        s.pass_all();
        assert!(s.find(A, Hand, "Forest").is_some());
        assert!(s.st.zones.hands[B.index()].is_empty());
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn a_positive_instruction_completes_on_an_empty_library_but_zero_does_not() {
    for spell in [SCRY, SURVEIL] {
        for n in [0, 2] {
            let mut sc = scene(
                &WATCH.replace("DB$ Draw", "DB$ GainLife | LifeAmount$ 3"),
                &spell.replace("$ 2", &format!("$ {n}")),
            );
            sc.card(A, Battlefield, "Test Marsh Reader");
            let mut s = Script::new(sc.build());
            s.cast("Test Glimpse").pass_all();
            let expected = usize::from(n > 0);
            assert_eq!(s.st.stack.len(), expected);
            assert_eq!(
                s.count(|e| matches!(
                    e,
                    Event::Scried { count: 0, .. } | Event::Surveilled { count: 0, .. }
                )),
                expected
            );
            if n > 0 {
                s.pass_all();
            }
            assert_eq!(s.st.player(A).life, if n > 0 { 43 } else { 40 });
        }
    }
}
#[test]
fn scry_binds_only_the_number_seen_including_cards_left_on_top() {
    for spell in [SCRY, SURVEIL] {
        let mut sc = scene(COUNT, spell);
        sc.card(A, Battlefield, "Test Marsh Mark");
        sc.card(A, Library, "Forest");
        let mut s = Script::new(sc.build());
        s.cast("Test Glimpse")
            .pass_all()
            .respond(Response::Pick(vec![]));
        if spell == SCRY {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, if spell == SCRY { 41 } else { 40 });
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn simultaneous_looks_commit_both_orders_before_any_cards_move() {
    let mut sc = scene(
        WATCH,
        &SCRY.replace("ScryNum$ 2", "ScryNum$ 4 | Defined$ Player"),
    );
    sc.card(A, Battlefield, "Test Marsh Reader");
    sc.cards(
        A,
        Library,
        &["Forest", "Island", "Swamp", "Mountain", "Plains"],
    );
    sc.card(B, Library, "Swamp");
    let mut s = Script::new(sc.build());
    let original = s.st.zones.libraries[A.index()].clone();
    s.cast("Test Glimpse").pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ScryBottom, A));
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::OrderBottom);
    assert!(player_view(&s.st, B).revealed.is_empty());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut replay] {
        t.respond(Response::Order(vec![1, 0]));
        assert_eq!(t.kind(), ChoiceKind::ScryOrder);
        t.respond(Response::Order(vec![1, 0]));
        assert_eq!((t.kind(), t.who()), (ChoiceKind::ScryBottom, B));
        assert_eq!(t.st.zones.libraries[A.index()], original);
        assert!(player_view(&t.st, A).revealed.is_empty());
        assert_eq!(player_view(&t.st, B).revealed.len(), 1);
        t.respond(Response::Pick(vec![]));
        let names: Vec<_> = t.st.zones.libraries[A.index()]
            .iter()
            .rev()
            .map(|id| t.name(*id))
            .collect();
        assert_eq!(names, ["Island", "Swamp", "Forest", "Mountain", "Plains"]);
        assert_eq!(t.st.stack.len(), 1);
        t.pass_all();
        assert!(t.find(A, Hand, "Island").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn unsupported_scry_restrictions_and_bindings_block() {
    for bad in [
        WATCH.replace("Scry |", "Scry | ToBottom$ True |"),
        WATCH.replace("Surveil |", "Surveil | FirstTime$ True |"),
        WATCH.replace("You", "Opponent"),
        COUNT.replace("Battlefield", "Graveyard"),
        COUNT.replace("TriggerCount$ScryNum", "TriggerCount$ScryBottom"),
        COUNT.replace("Mode$ Scry", "Mode$ Surveil"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn simultaneous_surveils_wait_for_the_other_choice_and_use_real_moves() {
    let redirect = "Name:Test Lost Pages\nManaCost:2\nTypes:Enchantment\n\
     R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Away | Description$ Text.\n\
     SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
    let spell = SURVEIL.replace("Amount$ 2", "Amount$ 1 | Defined$ Player");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, &spell, redirect], &[]),
        1167,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Glimpse");
    sc.card(A, Battlefield, "Test Marsh Reader");
    sc.card(B, Battlefield, "Test Lost Pages");
    sc.cards(A, Library, &["Swamp", "Island"]);
    sc.card(B, Library, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Glimpse")
        .pass_all()
        .respond(Response::Pick(vec![0]));
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::SurveilGraveyard));
    assert!(s.find(A, Library, "Island").is_some());
    assert!(player_view(&s.st, A).revealed.is_empty());
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Exile, "Island").is_some());
    assert!(s.find(B, Graveyard, "Forest").is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Hand, "Swamp").is_some());
}

// D-1464. CR 701.25b. Choose each optional increase before the look.
const EYES: &str = r#"Name:Test Marsh Eyes
ManaCost:1
Types:Enchantment
S:Mode$ SurveilNum | Num$ 2 | ValidPlayer$ You | Optional$ True | Description$ Text.
Oracle:You may look at an additional two cards each time you surveil."#;

fn bonus_scene(spell: &str, a: usize, b: usize, library: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[EYES, spell, WATCH], &[]),
        1464,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Glimpse");
    sc.card(A, Battlefield, "Test Marsh Reader");
    for (p, n) in [(A, a), (B, b)] {
        sc.library(p, "Forest", library);
        for _ in 0..n {
            sc.card(p, Battlefield, "Test Marsh Eyes");
        }
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Glimpse").pass_all();
    s
}

fn offer(s: &mut Script, p: PlayerId, accept: bool) {
    use engine_core::OptionDesc;
    assert_eq!(s.who(), p);
    assert_eq!(s.kind(), ChoiceKind::SurveilExtra { additional: 2 });
    for viewer in [A, B] {
        assert!(player_view(&s.st, viewer).revealed.is_empty());
    }
    assert_eq!(s.count(|e| matches!(e, Event::LookedAtLibrary { .. })), 0);
    let answer = if accept {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("choose extra", |_, o| *o == answer);
}

#[test]
fn two_optional_surveillance_effects_still_make_one_look_and_one_trigger() {
    for choices in [[false, false], [false, true], [true, false], [true, true]] {
        let mut s = bonus_scene(SURVEIL, 2, 1, 8);
        let eyes = s.find(A, Battlefield, "Test Marsh Eyes").unwrap();
        assert!(
            rules_text(s.st.card_def(eyes))
                .join(" ")
                .contains("additional two cards")
        );
        offer(&mut s, A, choices[0]);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let n = 2 + 2 * choices.into_iter().filter(|x| *x).count();
        for g in [&mut s, &mut saved] {
            offer(g, A, choices[1]);
            assert_eq!(g.kind(), ChoiceKind::SurveilGraveyard);
            assert_eq!(g.options().len(), n);
            assert!(player_view(&g.st, B).revealed.is_empty());
            g.respond(Response::Pick((1..n).collect()))
                .keep_graveyard_order();
            assert_eq!(g.count(|e|matches!(e,Event::Surveilled{player:A,count,graveyard} if *count==n as u32 && *graveyard==n as u32-1)),1);
            assert_eq!(
                g.count(|e| matches!(e, Event::LookedAtLibrary { player: A, .. })),
                1
            );
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            assert_eq!(g.st.zones.hands[A.index()].len(), 1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn each_player_chooses_before_the_first_split_and_uses_only_their_own_bonus() {
    let mut s = bonus_scene(
        &SURVEIL.replace("Amount$ 2", "Amount$ 1 | Defined$ Player"),
        1,
        1,
        5,
    );
    offer(&mut s, A, false);
    offer(&mut s, B, true);
    assert_eq!(
        (s.who(), s.kind(), s.options().len()),
        (A, ChoiceKind::SurveilGraveyard, 1)
    );
    s.respond(Response::Pick(vec![0]));
    assert_eq!(
        (s.who(), s.kind(), s.options().len()),
        (B, ChoiceKind::SurveilGraveyard, 3)
    );
    assert!(s.st.zones.graveyards[A.index()].is_empty());
    s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
    // The resolving instant also goes to A's graveyard.
    assert!(s.find(A, Graveyard, "Test Glimpse").is_some());
    for (p, n) in [(A, 1), (B, 2)] {
        assert_eq!(
            s.st.zones.graveyards[p.index()]
                .iter()
                .filter(|&&id| s.name(id) == "Forest")
                .count(),
            n
        );
    }
}

#[test]
fn scry_and_zero_surveil_do_not_offer_extra_cards_and_short_libraries_stay_short() {
    let s = bonus_scene(SCRY, 1, 0, 5);
    assert_eq!(s.kind(), ChoiceKind::ScryBottom);
    assert_eq!(s.options().len(), 2);
    let s = bonus_scene(&SURVEIL.replace("Amount$ 2", "Amount$ 0"), 1, 0, 5);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    let mut s = bonus_scene(SURVEIL, 1, 0, 3);
    offer(&mut s, A, true);
    assert_eq!(s.options().len(), 3);
}
#[test]
fn other_valid_players_durations_and_amounts_are_not_silently_ignored() {
    for bad in [
        EYES.replace("Num$ 2", "Num$ 0"),
        EYES.replace("Num$ 2", "Num$ X"),
        EYES.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        EYES.replace("Optional$ True", "Optional$ False"),
        EYES.replace("Num$ 2", "Num$ 2 | EffectZone$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const MIST: &str = "Name:Test Marsh Lantern\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ Scry | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ PutCounter | CounterNum$ 1 | CounterType$ P1P1 | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ Seen\n\
 SVar:Seen:TriggerCount$ScryNum\nOracle:Text.";
const MOTH: &str = "Name:Test Marsh Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
fn tap_instead() -> String {
    MIST.replace(
        "PutCounter | CounterNum$ 1 | CounterType$ P1P1 | ValidTgts$ Creature",
        "Tap | ValidTgts$ Permanent.nonLand",
    )
}
fn bound(watch: &str, n: usize) -> (Script, Vec<engine_core::ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, MOTH, SCRY], &[]),
        1494,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Glimpse");
    sc.library(A, "Plains", n);
    sc.library(B, "Island", 4);
    sc.card(A, Battlefield, "Forest");
    let ids = [A, B, B]
        .map(|p| sc.card(p, Battlefield, "Test Marsh Moth"))
        .to_vec();
    let source = sc.card(A, Battlefield, "Test Marsh Lantern");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("up to X target")
            && text.contains("number of cards you looked at while scrying this way"),
        "{text}"
    );
    s.cast("Test Glimpse").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ScryBottom);
    assert!(player_view(&s.st, B).revealed.is_empty());
    s.respond(Response::Pick(vec![0]));
    assert_eq!(
        s.decision().prim,
        engine_core::Primitive::PickN {
            min: 0,
            max: n.min(2)
        }
    );
    (s, ids)
}
#[test]
fn choose_distinct_targets_from_the_actual_scry_count_after_private_choices() {
    for tap in [true, false] {
        let watch = if tap { tap_instead() } else { MIST.into() };
        for n in [1, 4] {
            let (mut s, ids) = bound(&watch, n);
            assert_eq!(s.options().len(), if tap { 4 } else { 3 });
            let before = s.st.state_hash();
            assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1, 2])).is_err());
            assert_eq!(s.st.state_hash(), before);
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut replay] {
                g.respond(Response::Pick((0..n.min(2)).collect()))
                    .pass_all();
                for (i, &id) in ids.iter().enumerate() {
                    let chosen = i < n.min(2);
                    assert_eq!(g.st.object(id).tapped, tap && chosen);
                    assert_eq!(
                        g.st.object(id)
                            .counters_of(card_model::CounterKind::PlusOne),
                        u32::from(!tap && chosen)
                    );
                }
            }
            assert_eq!(s.st.state_hash(), replay.st.state_hash());
        }
    }
}
#[test]
fn choose_none_and_reject_other_triggers_or_amounts() {
    let (mut s, ids) = bound(MIST, 2);
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(ids.iter().all(|&id| {
        s.st.object(id)
            .counters_of(card_model::CounterKind::PlusOne)
            == 0
    }));
    for bad in [
        MIST.replace("Mode$ Scry", "Mode$ Surveil"),
        MIST.replace("ScryNum", "ScryBottom"),
        MIST.replace("TriggerCount$ScryNum", "TriggerCount$Amount"),
        tap_instead().replace("TargetMin$ 0", "TargetMin$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
