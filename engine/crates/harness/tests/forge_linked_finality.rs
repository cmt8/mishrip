//! D-1848. A static permission binds finality to a particular spell.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ember Lantern";
const HOST: &str = "Name:Test Ember Lantern\nManaCost:2\nTypes:Artifact\n\
A:AB$ ChangeZone | Cost$ 1 | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\n\
S:Mode$ Continuous | MayPlay$ True | Affected$ Fox.ExiledWithSource+YouOwn | AffectedZone$ Exile | Description$ Text.\n\
T:Mode$ SpellCast | ValidCard$ Card.CastSa Spell.MayPlaySource | Static$ True | TriggerZones$ Battlefield | Execute$ Set\n\
SVar:Set:DB$ Effect | RememberObjects$ TriggeredCard | ReplacementEffects$ Arrive\n\
SVar:Arrive:Event$ Moved | Origin$ Stack | Destination$ Battlefield | ValidCard$ Card.IsRemembered | ReplaceWith$ Mark | ReplacementResult$ Updated\n\
SVar:Mark:DB$ PutCounter | CounterType$ FINALITY | CounterNum$ 1 | Defined$ ReplacedCard | ETB$ True | SubAbility$ End\n\
SVar:End:DB$ ChangeZone | Origin$ Command | Destination$ Exile | Defined$ Self\nOracle:You may cast Fox creature spells from cards you own exiled with this permanent. A creature cast this way enters with a finality counter.";
const FOX: &str = "Name:Test Quiet Fox\nManaCost:U\nTypes:Creature Fox\nPT:2/2\nOracle:";
const QUICK: &str =
    "Name:Test Quick Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nK:Flash\nOracle:Flash";
const OTHER: &str = "Name:Test Agile Cub\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const BREAK: &str = "Name:Test Lamp Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Lamp Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";

fn scene(mana: usize) -> (Scenario, ObjectId) {
    assert_eq!(forge_test_blockers(HOST), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, FOX, QUICK, OTHER, BREAK, DENY], &[]),
        1848,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let host = sc.card(A, Battlefield, NAME);
    for _ in 0..mana {
        sc.card(A, Battlefield, "Island");
    }
    sc.cards(A, Hand, &["Test Lamp Break", "Test Lamp Hush"]);
    (sc, host)
}

fn options(g: &Script) -> Vec<ObjectId> {
    g.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ZoneCast { card, .. } => Some(*card),
            _ => None,
        })
        .collect()
}
fn cast(g: &mut Script, id: ObjectId) {
    g.pick(
        "linked cast",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==id),
    )
    .pay();
}
fn exile(g: &mut Script, id: ObjectId) -> ObjectId {
    g.activate(NAME).target_object(id).pay().pass_all();
    *g.st.zones.exile.last().unwrap()
}

#[test]
fn ordinary_cost_and_timing_owned_cards_only_and_no_use_limit() {
    let (mut sc, host) = scene(5);
    let fox = sc.card(A, Graveyard, "Test Quiet Fox");
    let quick = sc.card(A, Graveyard, "Test Quick Fox");
    let foreign = sc.card(B, Graveyard, "Test Quick Fox");
    let bear = sc.card(A, Graveyard, "Test Agile Cub");
    sc.card(A, Exile, "Test Quick Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("Fox creature spells") && text.contains("finality counter"),
        "{text}"
    );
    exile(&mut s, foreign);
    exile(&mut s, bear);
    assert!(options(&s).is_empty());
    let paid = exile(&mut s, fox);
    let free = exile(&mut s, quick);
    assert_eq!(options(&s), [paid, free]);
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        cast(g, paid);
        assert_eq!(options(g), [free]);
        cast(g, free);
        g.pass_all().pass_all();
        for name in ["Test Quiet Fox", "Test Quick Fox"] {
            let id = g.find(A, Battlefield, name).unwrap();
            assert_eq!(g.st.object(id).counters_of(CounterKind::FINALITY), 1);
        }
        let victim = g.find(A, Battlefield, "Test Quiet Fox").unwrap();
        g.cast("Test Lamp Break").target_object(victim).pass_all();
        assert!(g.find(A, Exile, "Test Quiet Fox").is_some());
        assert!(g.find(A, Graveyard, "Test Quiet Fox").is_none());
        assert!(options(g).is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}

#[test]
fn source_departure_removes_future_permission_and_preserves_the_spell_replacement() {
    let (mut sc, host) = scene(3);
    let fox = sc.card(A, Graveyard, "Test Quiet Fox");
    let quick = sc.card(A, Graveyard, "Test Quick Fox");
    let mut s = Script::new(sc.build());
    let paid = exile(&mut s, fox);
    let free = exile(&mut s, quick);
    cast(&mut s, paid);
    assert_eq!(options(&s), [free]);
    s.cast("Test Lamp Break").target_object(host).pass_all();
    assert!(options(&s).is_empty());
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    let entrant = s.find(A, Battlefield, "Test Quiet Fox").unwrap();
    assert_eq!(s.st.object(entrant).counters_of(CounterKind::FINALITY), 1);
}

#[test]
fn cannot_cast_without_mana_or_sorcery_timing_and_other_casts_are_unmarked() {
    let (mut sc, _) = scene(2);
    let fox = sc.card(A, Graveyard, "Test Quiet Fox");
    let quick = sc.card(A, Graveyard, "Test Quick Fox");
    sc.card(A, Hand, "Test Quick Fox");
    let mut s = Script::new(sc.build());
    let paid = exile(&mut s, fox);
    assert_eq!(options(&s), [paid]);
    s.cast("Test Quick Fox");
    assert!(options(&s).is_empty());
    s.pass_all();
    let ordinary = s.find(A, Battlefield, "Test Quick Fox").unwrap();
    assert_eq!(s.st.object(ordinary).counters_of(CounterKind::FINALITY), 0);
    let free = exile(&mut s, quick);
    assert_eq!(options(&s), [free]);
    cast(&mut s, free);
    s.cast("Test Lamp Hush").target("Test Quick Fox").pass_all();
    assert!(s.find(A, Graveyard, "Test Quick Fox").is_some());
    assert_eq!(s.st.object(ordinary).counters_of(CounterKind::FINALITY), 0);
}

#[test]
fn reject_changes_in_permission_link_replacement_or_card_set() {
    for (before, after) in [
        ("Fox.ExiledWithSource+YouOwn", "Fox.ExiledWithSource"),
        ("FINALITY", "P1P1"),
        ("CounterNum$ 1", "CounterNum$ 2"),
        ("MayPlaySource", "Other"),
        ("Origin$ Graveyard", "Origin$ Hand"),
        ("Static$ True", "Static$ False"),
        ("Card.IsRemembered", "Creature"),
    ] {
        assert!(
            !forge_test_blockers(&HOST.replace(before, after)).is_empty(),
            "{after}"
        );
    }
}

#[test]
fn flash_works_on_other_turns_but_only_from_the_exact_source() {
    let (mut sc, host) = scene(2);
    sc.turn(B, Step::PrecombatMain);
    let other = sc.card(A, Battlefield, NAME);
    let quick = sc.card(A, Graveyard, "Test Quick Fox");
    let mut s = Script::new(sc.build());
    s.pass()
        .pick(
            "first lantern",
            |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==host),
        )
        .target_object(quick)
        .pay()
        .pass_all()
        .pass();
    let free = *s.st.zones.exile.last().unwrap();
    assert_eq!(options(&s), [free]);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ZoneCast{source,..} if *source==other)));
    cast(&mut s, free);
    s.pass_all();
    let entrant = s.find(A, Battlefield, "Test Quick Fox").unwrap();
    assert_eq!(s.st.object(entrant).counters_of(CounterKind::FINALITY), 1);
}
