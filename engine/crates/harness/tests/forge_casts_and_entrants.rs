//! D-2278. See docs/rules-notes/d2278-casts-and-entrants.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tide Caller";
const CALLER:&str="Name:Test Tide Caller
ManaCost:0
Types:Creature Otter
PT:1/3
T:Mode$ SpellCast | ValidCard$ Card.YouCtrl | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | PlayerTurn$ True | ActivatorThisTurnCast$ GT1 | Execute$ School | TriggerDescription$ Text.
SVar:School:DB$ Token | TokenScript$ test_glass_fish | TokenOwner$ You
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | ValidCard$ Fish.YouCtrl | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounter | Defined$ TriggeredCard | CounterNum$ X | CounterType$ P1P1
SVar:X:Count$ThisTurnEntered_Battlefield_Fish.YouCtrl+!TriggeredCard
Oracle:Text.";
const WATCH:&str="Name:Test Tide Mark
ManaCost:0
Types:Enchantment
T:Mode$ SpellCast | ValidCard$ Instant | ValidActivatingPlayer$ Player.Opponent | ActivatorThisTurnCast$ GT1 | TriggerZones$ Battlefield | Execute$ Sting | TriggerDescription$ Text.
SVar:Sting:DB$ DealDamage | Defined$ TriggeredActivator | NumDmg$ 4
Oracle:Text.";
const FISH: &str =
    "Name:Test Glass Fish\nManaCost:no cost\nTypes:Creature Fish\nPT:1/1\nOracle:Text.";
const PAIR: &str = "Name:Test Tide Pair\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenAmount$ 2 | TokenScript$ test_glass_fish | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Tide Net\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Tide Gift\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Tide Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const FROG: &str = "Name:Test Tide Frog\nManaCost:0\nTypes:Creature Frog\nPT:2/3\nOracle:";

fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[CALLER, WATCH, PAIR, KILL, GIFT, COPY, FROG],
            &[("test_glass_fish", FISH)],
        ),
        2278,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn fish(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == "Test Glass Fish")
        .collect()
}
fn count(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}

#[test]
fn the_first_spell_can_be_the_watcher_itself_and_each_later_cast_triggers() {
    let mut sc = scene(A);
    let caller = sc.card(A, Hand, NAME);
    sc.cards(A, Hand, &["Test Tide Gift"; 2]);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(caller)).join(" ");
    assert!(
        words.contains("other than your first spell during your turn")
            && words.contains("each other Fish"),
        "{words}"
    );
    s.cast(NAME).pass_all();
    assert!(fish(&s).is_empty());
    for n in 0..2 {
        s.cast("Test Tide Gift");
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all().pass_all();
        let school = fish(&s);
        assert_eq!(school.len(), n + 1);
        assert_eq!(count(&s, school[n]), n as u32);
        assert_eq!(s.st.player(A).life, 20 + n as i32);
        s.pass_all();
    }
}

#[test]
fn only_the_casters_own_turn_qualifies_for_the_restricted_trigger() {
    let mut sc = scene(B);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Tide Gift"; 2]);
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.pass().cast("Test Tide Gift");
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
    }
    assert!(fish(&s).is_empty());
}

#[test]
fn count_matching_spells_only_and_ignore_uncast_copies() {
    let mut sc = scene(B);
    sc.card(A, Battlefield, "Test Tide Mark");
    sc.cards(
        B,
        Hand,
        &[
            "Test Tide Frog",
            "Test Tide Gift",
            "Test Tide Mirror",
            "Test Tide Gift",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Frog").pass_all().cast("Test Tide Gift");
    assert_eq!(s.st.stack.len(), 1);
    let original = s.st.stack[0].id;
    s.cast("Test Tide Mirror").target_object(original);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 16);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 18);
    s.cast("Test Tide Gift").pass_all();
    assert_eq!(s.st.player(B).life, 14);
}

#[test]
fn simultaneous_fish_count_each_other_and_later_arrivals_even_after_departures() {
    let mut sc = scene(B);
    sc.card(A, Battlefield, NAME);
    sc.cards(
        A,
        Hand,
        &["Test Tide Pair", "Test Tide Pair", "Test Tide Net"],
    );
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Tide Pair").pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]));
    let first = fish(&s);
    assert_eq!(first.len(), 2);
    s.pass_all();
    assert_eq!(first.iter().map(|&id| count(&s, id)).sum::<u32>(), 1);
    let early = *first.iter().find(|&&id| count(&s, id) == 1).unwrap();
    s.pass()
        .cast("Test Tide Net")
        .target_object(early)
        .pass_all();
    s.pass()
        .cast("Test Tide Pair")
        .pass_all()
        .respond(Response::Order(vec![1, 0]));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        assert_eq!(g.st.stack.len(), 3);
        g.pass_all().pass_all().pass_all();
        let school = fish(g);
        assert_eq!(school.len(), 3);
        for id in school {
            assert_eq!(count(g, id), 3);
        }
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn unsupported_counts_and_crossed_entry_filters_remain_blocked() {
    let check = |card: &str| forge_test_blockers_with_tokens(card, &[("test_glass_fish", FISH)]);
    assert_eq!(check(CALLER), Vec::<String>::new());
    assert_eq!(check(WATCH), Vec::<String>::new());
    for bad in [
        WATCH.replace("GT1", "GT2"),
        WATCH.replace("SpellCast", "SpellCastOrCopy"),
        WATCH.replace("Instant", "Instant,Sorcery"),
        CALLER.replace("Battlefield_Fish", "Battlefield_Frog"),
        CALLER.replace("Defined$ TriggeredCard", "Defined$ Self"),
    ] {
        assert!(!check(&bad).is_empty(), "{bad}");
    }
}
