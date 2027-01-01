//! D-1073. CR 603.3b requires two APNAP passes for triggers watching triggers.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, mana::ManaType::Red,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::option_line,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SCHOOL: &str = "Name:Test Mirror School\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ AbilityTriggered | TriggerZones$ Battlefield | ValidMode$ Attacks,AttackersDeclared,AttackersDeclaredOneTarget | Execute$ Mark | ValidSource$ Creature.YouCtrl | TriggeredOwnAbility$ True | TriggerDescription$ Text.\n\
SVar:Mark:DB$ PutCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Mirror\n\
SVar:Mirror:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Optional$ True | MayChooseTarget$ True | ConditionPresent$ Card.Self+counters_GE2_CHARGE\n\
Oracle:Whenever a creature you control attacking causes a triggered ability of that creature to trigger, put a charge counter on this enchantment. Then if it has two or more charge counters on it, you may copy that ability. You may choose new targets for the copy.";
const FISH: &str = "Name:Test Mirror Fish\nManaCost:2\nTypes:Creature Fish\nPT:2/3\n\
T:Mode$ AbilityTriggered | TriggerZones$ Battlefield | ValidDestination$ Battlefield | ValidMode$ ChangesZone,ChangesZoneAll | Execute$ Mirror | ValidSource$ Creature.OppCtrl | TriggeredOwnAbility$ True | TriggerDescription$ Text.\n\
SVar:Mirror:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Optional$ True | MayChooseTarget$ True\n\
Oracle:Whenever a creature entering under an opponent's control causes a triggered ability of that creature to trigger, you may copy that ability. You may choose new targets for the copy.";
const HARE: &str = "Name:Test Mirror Hare\nManaCost:0\nTypes:Creature Rabbit\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Harm | TriggerDescription$ Text.\n\
SVar:Harm:DB$ LoseLife | ValidTgts$ Player | LifeAmount$ 3\nOracle:Text.";
const GUEST: &str = "Name:Test Mirror Guest\nManaCost:0\nTypes:Creature Cleric\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ Welcome | TriggerDescription$ Text.\n\
SVar:Welcome:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const STOP: &str = "Name:Test Mirror Fog\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const SCOUT: &str = "Name:Test Mirror Scout\nManaCost:1\nTypes:Creature Scout\nPT:2/3\nK:Firebending:2\nOracle:Firebending 2";
const TWICE: &str = "Name:Test Mirror Echo\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ Panharmonicon | ValidMode$ Attacks,AttackersDeclared,AttackersDeclaredOneTarget | ValidCard$ Permanent.YouCtrl | ValidCause$ Creature | Description$ Text.\nOracle:Text.";
const HUNTER: &str = "Name:Test Mirror Hunter\nManaCost:1\nTypes:Creature Scout\nPT:2/3\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Hunt | TriggerDescription$ Text.\n\
SVar:Hunt:DB$ Destroy | ValidTgts$ Artifact\nOracle:Text.";
const THIEF: &str = "Name:Test Mirror Ranger\nManaCost:1\nTypes:Creature Scout\nPT:2/3\n\
T:Mode$ Attacks | ValidCard$ Creature.YouCtrl+Other | TriggerZones$ Battlefield | Execute$ Offer | TriggerDescription$ Text.\n\
SVar:Offer:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const QUIET: &str = "Name:Test Quiet Stage\nManaCost:1\nTypes:Artifact\n\
S:Mode$ DisableTriggers | ValidCause$ Creature | ValidMode$ ChangesZone,ChangesZoneAll | Destination$ Battlefield | Description$ Text.\n\
Oracle:Creatures entering don't cause abilities to trigger.";
const ERASE: &str = "Name:Test Mirror Tear\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                SCHOOL, FISH, HARE, GUEST, STOP, SCOUT, TWICE, HUNTER, THIEF, QUIET, ERASE,
            ],
            &[],
        ),
        1073,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Plains", 8);
    }
    sc
}
fn attack(s: &mut Script) {
    s.pass_all().pick("attack B", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
}
fn resume(s: &Script) -> Script {
    let g = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(g.st.state_hash(), s.st.state_hash());
    g
}
#[test]
fn entry_listeners_follow_every_ordinary_trigger_and_can_retarget_the_copy() {
    for counter in [false, true] {
        let mut sc = board();
        sc.cards(A, Hand, &["Test Mirror Hare", "Test Mirror Fog"]);
        let fish = sc.card(B, Battlefield, "Test Mirror Fish");
        sc.card(C, Battlefield, "Test Mirror Guest");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(fish)).join(" ");
        assert!(
            text.contains("entering under an opponent's control")
                && text.contains("copy that ability"),
            "{text}"
        );
        s.cast("Test Mirror Hare").pass_all().target_player(B);
        assert_eq!(
            s.st.stack
                .iter()
                .map(|so| so.controller)
                .collect::<Vec<_>>(),
            [A, C, B]
        );
        let original = s.st.stack[0].id;
        assert_eq!(s.st.stack[2].subject, Some(original));
        if counter {
            s.cast("Test Mirror Fog").target_object(original).pass_all();
        }
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, B));
        assert!(player_view(&s.st, A).decision.is_none());
        let mut g = resume(&s);
        g.pick("accept", |_, o| *o == OptionDesc::Accept)
            .target_player(C)
            .pass_all();
        assert_eq!(g.st.player(C).life, 37);
        assert_eq!(g.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
        g.pass_all();
        assert_eq!(g.st.player(C).life, 38);
        if !counter {
            g.pass_all();
        }
        assert_eq!(g.st.player(B).life, if counter { 40 } else { 37 });
        assert!(g.st.stack.is_empty());
    }
}
#[test]
fn the_threshold_counts_the_counter_just_placed_and_the_copy_does_not_trigger_again() {
    for initial in [0, 1] {
        let mut sc = board();
        sc.turn(A, Step::BeginningOfCombat);
        let school = sc.card(A, Battlefield, "Test Mirror School");
        sc.card(A, Battlefield, "Test Mirror Scout");
        if initial > 0 {
            sc.counters(school, CounterKind::CHARGE, initial);
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(school)).join(" ");
        assert!(
            text.contains("two or more charge counters") && text.contains("copy that ability"),
            "{text}"
        );
        attack(&mut s);
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(s.st.stack[1].subject, Some(s.st.stack[0].id));
        s.pass_all();
        assert_eq!(
            s.st.object(school).counters_of(CounterKind::CHARGE),
            initial + 1
        );
        if initial == 1 {
            assert_eq!(s.kind(), ChoiceKind::MayAbility);
            s.pick("copy", |_, o| *o == OptionDesc::Accept).pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.st.player(A).mana_pool.amounts[Red.index()],
            2 * (initial + 1)
        );
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn additional_occurrences_are_bound_individually_across_the_two_ordering_passes() {
    let mut sc = board();
    sc.turn(A, Step::BeginningOfCombat);
    let school = sc.card(A, Battlefield, "Test Mirror School");
    let scout = sc.card(A, Battlefield, "Test Mirror Scout");
    sc.card(A, Battlefield, "Test Mirror Echo");
    let mut s = Script::new(sc.build());
    attack(&mut s);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o,OptionDesc::Trigger{source,observed:None,..}if *source==scout))
    );
    let mut g = resume(&s);
    g.respond(Response::Order(vec![1, 0]));
    assert_eq!(g.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(g.st.stack.len(), 2);
    let ids = [g.st.stack[1].id, g.st.stack[0].id];
    assert_eq!(g.options().len(), 2);
    for (opt, id) in g.options().iter().zip(ids) {
        assert!(
            matches!(opt,OptionDesc::Trigger{source,observed:Some(observed),..}if *source==school && *observed==id)
        );
        assert!(option_line(&player_view(&g.st, A), opt).contains(&format!("#{}", id.0)));
    }
    let mut g = resume(&g);
    g.respond(Response::Order(vec![0, 1]));
    assert_eq!(g.st.stack.len(), 4);
    assert_eq!(g.st.stack[2].subject, Some(ids[0]));
    assert_eq!(g.st.stack[3].subject, Some(ids[1]));
    g.pass_all().pass_all();
    assert_eq!(g.st.object(school).counters_of(CounterKind::CHARGE), 2);
    g.pick("decline", |_, o| *o == OptionDesc::Decline)
        .pass_all()
        .pass_all();
    assert_eq!(g.st.player(A).mana_pool.amounts[Red.index()], 4);
}
#[test]
fn missing_targets_do_not_undo_the_trigger_or_let_it_copy_a_different_ability() {
    let mut sc = board();
    sc.turn(A, Step::BeginningOfCombat);
    let school = sc.card(A, Battlefield, "Test Mirror School");
    sc.counters(school, CounterKind::CHARGE, 1);
    sc.card(A, Battlefield, "Test Mirror Hunter");
    let mut s = Script::new(sc.build());
    attack(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].subject, None);
    s.pass_all();
    assert_eq!(s.st.object(school).counters_of(CounterKind::CHARGE), 2);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn abilities_of_a_different_creature_and_your_own_entry_are_excluded() {
    let mut sc = board();
    sc.card(A, Battlefield, "Test Mirror Fish");
    sc.card(A, Hand, "Test Mirror Hare");
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror Hare").pass_all().target_player(B);
    assert_eq!(s.st.stack.len(), 1);
    let mut sc = board();
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Mirror School");
    sc.card(A, Battlefield, "Test Mirror Hare");
    sc.card(A, Battlefield, "Test Mirror Ranger");
    let mut s = Script::new(sc.build());
    attack(&mut s);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}
#[test]
fn the_next_player_sees_prior_targets_before_ordering_then_both_listeners_go_last() {
    let mut sc = board();
    sc.card(A, Hand, "Test Mirror Hare");
    for p in [B, C] {
        sc.card(p, Battlefield, "Test Mirror Fish");
    }
    sc.cards(B, Battlefield, &["Test Mirror Guest"; 2]);
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror Hare").pass_all().target_player(C);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderTriggers, B));
    let view = player_view(&s.st, B);
    assert_eq!(view.stack.len(), 1);
    assert_eq!(
        view.stack[0].targets,
        [engine_core::stack::Target::Player(C)]
    );
    let mut g = resume(&s);
    g.respond(Response::Order(vec![0, 1]));
    assert_eq!(
        g.st.stack.iter().map(|o| o.controller).collect::<Vec<_>>(),
        [A, B, B, B, C]
    );
    for i in [3, 4] {
        assert_eq!(g.st.stack[i].subject, Some(g.st.stack[0].id));
    }
}
#[test]
fn suppressed_triggers_never_create_listeners() {
    let mut sc = board();
    sc.card(A, Hand, "Test Mirror Hare");
    sc.cards(B, Battlefield, &["Test Mirror Fish", "Test Quiet Stage"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror Hare").pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 0);
}
#[test]
fn removing_the_source_stops_placement_but_preserves_the_last_known_counter_count() {
    for n in [1, 2] {
        let mut sc = board();
        sc.turn(A, Step::BeginningOfCombat);
        let school = sc.card(A, Battlefield, "Test Mirror School");
        sc.counters(school, CounterKind::CHARGE, n);
        sc.card(A, Battlefield, "Test Mirror Scout");
        sc.card(A, Hand, "Test Mirror Tear");
        let mut s = Script::new(sc.build());
        attack(&mut s);
        s.cast("Test Mirror Tear")
            .target_object(school)
            .pass_all()
            .pass_all();
        assert_eq!(s.kind() == ChoiceKind::MayAbility, n == 2);
        if n == 2 {
            s.pick("copy", |_, o| *o == OptionDesc::Accept).pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], n * 2);
    }
}
#[test]
fn reject_partial_events_mismatched_counters_and_changed_copy_rules() {
    for bad in [
        SCHOOL.replace("GE2_CHARGE", "GE2_QUEST"),
        SCHOOL.replace(
            "Attacks,AttackersDeclared,AttackersDeclaredOneTarget",
            "Attacks",
        ),
        SCHOOL.replace("TriggeredOwnAbility$ True", "TriggeredOwnAbility$ False"),
        FISH.replace(
            "ValidDestination$ Battlefield",
            "ValidDestination$ Graveyard",
        ),
        FISH.replace("MayChooseTarget$ True", "MayChooseTarget$ False"),
        FISH.replace("Optional$ True", "Optional$ True | Amount$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
