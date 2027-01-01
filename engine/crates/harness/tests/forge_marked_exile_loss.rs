//! D-2467. CR 104.3e, 111.6, 400.7j, 603.3d, 608.2b,c,h, 701.24c, 903.9a–b.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SCOUT: &str = "Name:Test Night Scout\nManaCost:0\nTypes:Legendary Creature Bird\nPT:2/2\n\
S:Mode$ CantBlockBy | ValidAttacker$ Creature.Self | Description$ Text.\n\
T:Mode$ DamageDone | CombatDamage$ True | ValidTarget$ Player | ValidSource$ Card.Self | Execute$ Mark\n\
SVar:Mark:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | WithCountersType$ TRACE | ValidTgts$ Creature.ControlledBy TriggeredTarget | SubAbility$ Count\n\
SVar:Count:DB$ LosesGame | ConditionSVarCompare$ GE3 | ConditionCheckSVar$ Total | Defined$ TriggeredTarget | SubAbility$ Finish\n\
SVar:Total:Count$ValidExile Card.counters_GE1_TRACE+ControlledBy TriggeredTarget\n\
SVar:Finish:DB$ ChangeZone | ConditionPresent$ Card.Self | Origin$ Battlefield | Destination$ Library | Shuffle$ True\n\
Oracle:That player loses if they own three or more marked cards. This creature's owner shuffles it away.";
const HERON: &str = "Name:Test Night Heron\nManaCost:0\nTypes:Creature Bird\nPT:2/3\nOracle:Text.";
const KILL: &str = "Name:Test Night Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const TAKE: &str = "Name:Test Night Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature\nOracle:Text.";
fn trace() -> CounterKind {
    CounterKind::Named(CounterName::new("trace").unwrap())
}
fn scene(commander: bool) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCOUT, HERON, KILL, TAKE], &[]),
        2467,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let id = if commander {
        sc.commander(B, Battlefield, "Test Night Scout")
    } else {
        sc.card(B, Battlefield, "Test Night Scout")
    };
    sc.st.objects.get_mut(&id).unwrap().controller = A;
    sc.st.objects.get_mut(&id).unwrap().last_controller = A;
    sc.cards(A, Hand, &["Test Night Fall", "Test Night Borrow"]);
    sc.card(B, Battlefield, "Test Night Heron");
    (sc, id)
}
fn hit(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: C, .. })
        })
        .pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert_eq!(s.st.player(C).life, 38);
    s
}
fn marker(sc: &mut Scenario, who: PlayerId, n: u32) {
    let id = sc.card(who, Exile, "Forest");
    sc.counters(id, trace(), n);
}
fn shuffled_by_owner(s: &Script) {
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
}
#[test]
fn one_counter_per_card_counts_after_exile_and_by_owner() {
    for (owner, token, second, loss) in [
        (C, false, false, false),
        (C, false, true, true),
        (C, true, true, false),
        (B, false, true, false),
    ] {
        let (mut sc, id) = scene(false);
        marker(&mut sc, C, 3);
        if second {
            marker(&mut sc, C, 1);
        }
        marker(&mut sc, A, 1);
        let victim = sc.card(owner, Battlefield, "Test Night Heron");
        let o = sc.st.objects.get_mut(&victim).unwrap();
        o.controller = C;
        o.is_token = token;
        let mut s = hit(sc);
        let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
        assert!(
            text.contains("trace counter")
                && text.contains("owner shuffles")
                && text.contains("three or more"),
            "{text}"
        );
        assert_eq!(s.who(), A);
        assert!(
            matches!(s.options(), [OptionDesc::Target{target:Target::Object(v)}] if *v==victim)
        );
        s.target_object(victim).pass_all();
        assert_eq!(s.st.player(C).has_lost, loss);
        assert!(!s.st.still_there(victim));
        if !loss {
            let exiled = s.find(owner, Exile, "Test Night Heron");
            assert_eq!(exiled.is_some(), !token);
            if let Some(card) = exiled {
                assert_eq!(s.st.object(card).counters_of(trace()), 1);
            }
        }
        assert!(s.find(B, Library, "Test Night Scout").is_some());
        shuffled_by_owner(&s);
    }
}
#[test]
fn missing_or_illegal_target_stops_the_entire_trigger() {
    for change in [None, Some("Test Night Borrow"), Some("Test Night Fall")] {
        let (mut sc, id) = scene(false);
        for _ in 0..3 {
            marker(&mut sc, C, 1);
        }
        let v = change.map(|_| sc.card(C, Battlefield, "Test Night Heron"));
        let mut s = hit(sc);
        if let (Some(name), Some(v)) = (change, v) {
            s.target_object(v)
                .cast(name)
                .target_object(v)
                .pass_all()
                .pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert!(s.st.still_there(id));
        assert!(!s.st.player(C).has_lost);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    }
}
#[test]
fn departed_source_stays_in_its_new_zone_and_the_owner_still_shuffles() {
    let (mut sc, id) = scene(false);
    let v = sc.card(C, Battlefield, "Test Night Heron");
    let mut s = hit(sc);
    s.target_object(v)
        .cast("Test Night Fall")
        .target_object(id)
        .pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pass_all();
        assert!(g.find(B, Graveyard, "Test Night Scout").is_some());
        let card = g.find(C, Exile, "Test Night Heron").unwrap();
        assert_eq!(g.st.object(card).counters_of(trace()), 1);
        shuffled_by_owner(g);
    }
    assert_eq!(save_json(&s.st), save_json(&restored.st));
}
#[test]
fn commander_may_replace_library_move_but_owner_still_shuffles() {
    let (mut sc, _) = scene(true);
    let v = sc.card(C, Battlefield, "Test Night Heron");
    let mut s = hit(sc);
    s.target_object(v).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::CommanderToCommandZone, B));
    s.pick("command", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(B, Command, "Test Night Scout").is_some());
    shuffled_by_owner(&s);
}
#[test]
fn mismatched_count_or_target_or_shuffle_is_rejected() {
    for bad in [
        SCOUT.replace("GE1_TRACE", "GE1_VOID"),
        SCOUT.replace("GE3", "GT3"),
        SCOUT.replace("GE3", "GE0"),
        SCOUT.replace("Shuffle$ True", "Shuffle$ False"),
        SCOUT.replace("Card.Self", "Creature.YouCtrl"),
        SCOUT.replace("owner shuffles", "controller shuffles"),
        SCOUT.replace("if they own", "if you own"),
        SCOUT.replace("Defined$ TriggeredTarget", "Defined$ You"),
        SCOUT.replace("CombatDamage$ True", "CombatDamage$ False"),
        SCOUT.replace("Destination$ Exile", "Destination$ Exile | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn damaged_players_commander_counts_before_its_next_zone_choice() {
    let (mut sc, _) = scene(false);
    marker(&mut sc, C, 1);
    marker(&mut sc, C, 1);
    let v = sc.commander(C, Battlefield, "Test Night Heron");
    let mut s = hit(sc);
    s.target_object(v).pass_all();
    assert!(s.st.player(C).has_lost);
    shuffled_by_owner(&s);
}
#[test]
fn gaining_control_of_the_source_does_not_change_the_shuffle_or_the_victim() {
    let (mut sc, id) = scene(false);
    let v = sc.card(C, Battlefield, "Test Night Heron");
    sc.card(C, Hand, "Test Night Borrow");
    let mut s = hit(sc);
    s.target_object(v)
        .pass()
        .pass()
        .cast("Test Night Borrow")
        .target_object(id)
        .pass_all();
    assert_eq!(engine_core::layers::controller_of(&s.st, id), C);
    s.pass_all();
    assert!(s.find(B, Library, "Test Night Scout").is_some());
    assert_eq!(
        s.st.object(s.find(C, Exile, "Test Night Heron").unwrap())
            .counters_of(trace()),
        1
    );
    shuffled_by_owner(&s);
}
