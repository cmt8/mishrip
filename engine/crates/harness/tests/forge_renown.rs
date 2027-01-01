//! D-2422. CR 603.4, 702.112.
use card_model::{CounterKind, CounterName};
use engine_core::{
    DecisionVersion, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Cloud Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";

#[test]
fn legacy_object_with_named_counters_preserves_json_and_replay_hash() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX], &[]),
        2422,
    );
    sc.st.config.decision_version = DecisionVersion::V1;
    sc.turn(A, Step::PrecombatMain);
    for player in [A, B] {
        sc.library(player, "Forest", 3);
    }
    let id = sc.card(A, Battlefield, "Test Cloud Fox");
    let counter = CounterKind::Named(CounterName::new("quest").unwrap());
    sc.counters(id, counter, 2);
    let object = sc.st.objects.get_mut(&id).unwrap();
    object.counter_stamps.insert(counter, object.timestamp);
    object.copy_history = Some(Default::default());
    object.monstrosity = Some(2);
    let s = Script::new(sc.build());
    let save = save_json(&s.st);
    assert!(save.contains("merge_copy") && save.contains("Named:quest"));
    assert!(!save.contains("renowned"));
    let state = load_json(&save).unwrap();
    let explicit = save.replacen(
        r#""monstrosity":2"#,
        r#""monstrosity":2,"renowned":false"#,
        1,
    );
    assert_ne!(explicit, save);
    let mut explicit = load_json(&explicit).unwrap();
    assert_eq!(explicit.state_hash(), state.state_hash());
    assert_eq!(save_json(&explicit), save);
    explicit.objects.get_mut(&id).unwrap().renowned = true;
    assert_ne!(explicit.state_hash(), state.state_hash());
    assert_eq!(state.state_hash(), s.st.state_hash());
    let selector = card_model::Selector {
        types: vec![card_model::CardType::Creature],
        controller: card_model::Who::You,
        has_counters: Some(true),
        ..Default::default()
    };
    assert_eq!(
        (
            state.state_hash(),
            engine_core::hash::stable_hash(&selector)
        ),
        (15_189_640_328_453_154_869, 11_704_242_938_431_515_206)
    );
}

use card_model::describe::rules_text;
use engine_core::{ChoiceKind, Event, ObjectId, OptionDesc, Response, player_view};
use harness::forge_test_blockers;
const RUNNER: &str = "Test Cliff Hare";
const HARE: &str =
    "Name:Test Cliff Hare\nManaCost:1\nTypes:Creature Rabbit\nPT:2/2\nK:Renown:2\nOracle:Text.";
const GRANT: &str = "Name:Test Cliff Gift\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Renown:1 | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Cliff Chant\nManaCost:1\nTypes:Enchantment\nT:Mode$ BecomeRenowned | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Cheer | TriggerDescription$ Text.\nSVar:Cheer:DB$ GainLife | LifeAmount$ 4\nOracle:Text.";
const KILL: &str = "Name:Test Cliff Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Cliff Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HARE, GRANT, WATCH, KILL, MIRROR, FOX, LOCK, SHED], &[]),
        2422,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for player in [A, B] {
        sc.library(player, "Forest", 8);
    }
    sc
}
fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all().pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,defender:B} if *attacker==id),
    );
    for _ in 0..10 {
        if s.kind() != ChoiceKind::Priority || !s.st.stack.is_empty() || s.st.player(B).life < 40 {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.player(B).life, 38);
}
fn count(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}
#[test]
fn printed_and_granted_renown_trigger_independently_and_recheck_on_resolution() {
    let mut results = Vec::new();
    for order in [vec![0, 1], vec![1, 0]] {
        let mut sc = scene();
        let hare = sc.card(A, Battlefield, RUNNER);
        sc.cards(A, Battlefield, &["Test Cliff Gift", "Test Cliff Chant"]);
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(hare))
                .join(" ")
                .contains("Renown 2")
        );
        attack(&mut s, hare);
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order(order));
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        assert!(s.st.object(hare).renowned);
        assert!(
            player_view(&s.st, B)
                .battlefield
                .iter()
                .any(|o| o.id == hare && o.renowned)
        );
        assert_eq!(s.st.stack.len(), 2, "renown and the new observer trigger");
        let n = count(&s, hare);
        results.push(n);
        let hash = s.st.state_hash();
        s.st = load_json(&save_json(&s.st)).unwrap();
        assert_eq!(hash, s.st.state_hash());
        s.pass_all().pass_all();
        assert_eq!(n, count(&s, hare));
        assert_eq!(s.st.player(A).life, 44);
        assert_eq!(
            s.events
                .iter()
                .filter(|e| matches!(e,Event::BecameRenowned{object} if *object==hare))
                .count(),
            1
        );
    }
    results.sort();
    assert_eq!(results, [1, 2]);
}
#[test]
fn the_source_must_still_be_present_to_gain_the_designation() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, RUNNER);
    sc.card(A, Battlefield, "Test Cliff Chant");
    sc.card(B, Hand, "Test Cliff Fall");
    let mut s = Script::new(sc.build());
    attack(&mut s, id);
    s.pass()
        .cast("Test Cliff Fall")
        .target(RUNNER)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 40);
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e, Event::BecameRenowned { .. }))
    );
    let card = s.find(A, Graveyard, RUNNER).unwrap();
    assert!(!s.st.object(card).renowned);
}
#[test]
fn no_repeat_renown_without_counters_and_no_copy_of_the_designation() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, RUNNER);
    sc.card(A, Hand, "Test Cliff Echo");
    sc.st.objects.get_mut(&id).unwrap().renowned = true;
    let mut s = Script::new(sc.build());
    attack(&mut s, id);
    assert!(s.st.stack.is_empty());
    assert_eq!(count(&s, id), 0);
    s.cast("Test Cliff Echo").target(RUNNER).pass_all();
    let copy = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).is_token)
        .unwrap();
    assert!(!s.st.object(copy).renowned);
    assert!(s.st.object(id).renowned);
}
#[test]
fn only_positive_renown_values_compile() {
    for arg in ["", "0", "-1", "X", "1:2", "4294967296"] {
        let bad = HARE.replace("Renown:2", &format!("Renown:{arg}"));
        assert!(!forge_test_blockers(&bad).is_empty(), "{arg}");
    }
}

const PROWESS: &str = "Name:Test Cliff Anthem\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Creature.attacking+YouCtrl | AddKeyword$ First Strike & Renown:1 | Description$ Text.\n\
 T:Mode$ DamageDone | ValidSource$ Creature.IsRenowned+YouCtrl | Execute$ Increase | CombatDamage$ True | ValidTarget$ Player | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Increase:DB$ MultiplyCounter | Defined$ TriggeredSourceLKICopy | CounterType$ P1P1\nOracle:Text.";
const FIGHTER: &str =
    "Name:Test Rift Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/1\nK:Double Strike\nOracle:Text.";
const GLORY: &str = "Name:Test Cliff Lynx\nManaCost:1\nTypes:Creature Cat\nPT:2/2\nK:Renown:1\n\
 S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.IsRenowned | AddKeyword$ Menace | Description$ Text.\nOracle:Text.";
const DISPEL: &str = "Name:Test Cliff Squall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn arena() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PROWESS, FIGHTER, GLORY, DISPEL, FOX], &[]),
        1422,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for player in [A, B] {
        sc.library(player, "Forest", 8);
    }
    sc
}
#[test]
fn double_strike_makes_the_second_hit_eligible_for_the_reward() {
    let mut sc = arena();
    let id = sc.card(A, Battlefield, "Test Rift Fox");
    let law = sc.card(A, Battlefield, "Test Cliff Anthem");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(law)).join(" ");
    assert!(
        text.contains("renowned creature") && text.contains("Renown 1"),
        "{text}"
    );
    attack(&mut s, id);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.object(id).renowned);
    assert_eq!(count(&s, id), 1);
    assert!(s.st.stack.is_empty());
    s.pass_all();
    assert_eq!(s.st.player(B).life, 35);
    assert_eq!(s.st.stack.len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(count(&s, id), 2);
}
#[test]
fn losing_the_grant_after_first_strike_preserves_the_trigger_without_a_second_hit() {
    let mut sc = arena();
    let id = sc.card(A, Battlefield, "Test Cloud Fox");
    sc.card(A, Battlefield, "Test Cliff Anthem");
    sc.card(B, Hand, "Test Cliff Squall");
    let mut s = Script::new(sc.build());
    attack(&mut s, id);
    assert_eq!(s.st.stack.len(), 1);
    s.pass()
        .cast("Test Cliff Squall")
        .target("Test Cliff Anthem")
        .pass_all()
        .pass_all();
    assert!(s.st.object(id).renowned);
    assert_eq!(count(&s, id), 1);
    for _ in 0..4 {
        if s.st.turn.step == Step::EndOfCombat {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.step, Step::EndOfCombat);
    assert_eq!(s.st.player(B).life, 38);
}
#[test]
fn counters_alone_do_not_make_a_creature_renowned() {
    use card_model::Keyword;
    use engine_core::layers::chars;
    let mut sc = arena();
    let id = sc.card(A, Battlefield, "Test Cliff Lynx");
    sc.counters(id, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    assert!(!chars(&s.st, id).has(Keyword::Menace));
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    for _ in 0..6 {
        if !s.st.stack.is_empty() {
            break;
        }
        s.pass_all();
    }
    s.pass_all();
    assert!(s.st.object(id).renowned);
    assert!(chars(&s.st, id).has(Keyword::Menace));
    assert_eq!(count(&s, id), 2);
}

const LOCK: &str = "Name:Test Cloud Lock\nManaCost:0\nTypes:Artifact\nS:Mode$ CantPutCounter | ValidCard$ Creature.YouCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const SHED: &str = "Name:Test Cloud Drain\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn renown_survives_both_prohibition_and_removal_of_counters() {
    for locked in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, RUNNER);
        if locked {
            sc.card(A, Battlefield, "Test Cloud Lock");
        }
        sc.card(A, Hand, "Test Cloud Drain");
        let mut s = Script::new(sc.build());
        attack(&mut s, id);
        s.pass_all();
        if !locked {
            assert_eq!(count(&s, id), 2);
            s.cast("Test Cloud Drain").target(RUNNER).pass_all();
        }
        assert_eq!(count(&s, id), 0);
        assert!(s.st.object(id).renowned);
    }
}
