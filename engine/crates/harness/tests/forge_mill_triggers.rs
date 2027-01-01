//! D-679. One card, one player or one simultaneous group.
//! See docs/rules-notes/d679-mill-triggers.md.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FLOCK: &str = "Name:Test Marsh Flock\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nOracle:";
const TIDE: &str = "Name:Test Marsh Tide\nManaCost:0\nTypes:Instant\nA:SP$ Mill | Defined$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Each player mills two cards.";
const COUNT: &str = "Name:Test Marsh Light\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ MilledAll | ValidPlayer$ Player | ValidCard$ Card.nonLand | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
SVar:Mark:DB$ PutCounter | CounterNum$ 1 | CounterType$ P1P1 | TargetMin$ 0 | TargetMax$ TriggerCount$Amount | ValidTgts$ Creature\nOracle:Whenever one or more nonland cards are milled, mark up to that many target creatures.";
const SINGLE: &str = "Name:Test Marsh Light\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ Milled | ValidPlayer$ Player | ValidCard$ Card.nonLand | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "test_marsh_bug",
    "Name:Test Marsh Bug\nManaCost:no cost\nTypes:Creature Insect\nPT:1/1\nColors:black\nOracle:",
);
const HATCH: &str = "Name:Test Marsh Light\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ MilledAll | ValidPlayer$ Player | ValidCard$ Card.nonLand | TriggerZones$ Battlefield | Execute$ Hatch | ResolvedLimit$ 1 | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Hatch:DB$ Token | TokenAmount$ TriggerCount$Amount | TokenScript$ test_marsh_bug | TokenOwner$ You\nOracle:Whenever one or more nonland cards are milled, you may create that many 1/1 black Insect creature tokens. Do this only once each turn.";
const ASH: &str = "Name:Test Marsh Ash\nManaCost:1\nTypes:Artifact\nR:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Instead | Description$ Text.\nSVar:Instead:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:If this artifact would be put into a graveyard from anywhere, exile it instead.";
fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, FLOCK, TIDE, ASH], &[TOKEN]),
        679,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Marsh Light");
    sc.cards(A, Hand, &["Test Marsh Tide"; 3]);
    for p in [A, B, C] {
        sc.library(p, "Forest", 4);
        sc.card(p, Battlefield, "Test Marsh Flock");
    }
    sc.card(A, Battlefield, "Test Marsh Flock");
    sc.cards(A, Library, &["Test Marsh Flock", "Test Marsh Flock"]);
    sc.cards(B, Library, &["Test Marsh Flock", "Island"]);
    sc
}
fn resolve_orders(s: &mut Script) {
    while matches!(
        s.kind(),
        ChoiceKind::OrderGraveyard | ChoiceKind::OrderTriggers
    ) {
        s.respond(Response::Order((0..s.options().len()).rev().collect()));
    }
}
fn mill(s: &mut Script) {
    s.cast("Test Marsh Tide").pay().pass_all();
    resolve_orders(s);
}
#[test]
fn a_simultaneous_mill_across_players_sets_one_target_limit() {
    for take in [0, 3] {
        let mut s = Script::new(scene(COUNT).build());
        let text = card_model::describe::rules_text(
            s.st.card_def(s.find(A, Battlefield, "Test Marsh Light").unwrap()),
        )
        .join(" ");
        assert!(
            text.contains(
                "up to X target creatures, where X is the number of nonland cards milled this way"
            ),
            "{text}"
        );
        mill(&mut s);
        assert_eq!(s.options().len(), 4);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick((0..take).collect()));
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.st.stack[0].facts.amount, 3);
            g.pass_all();
            assert_eq!(
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| g.st.object(id).counters_of(CounterKind::PlusOne) == 1)
                    .count(),
                take
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        mill(&mut s);
        assert!(s.st.stack.is_empty(), "only lands were milled");
    }
}
#[test]
fn once_per_player_and_once_per_card_have_distinct_counts() {
    let player = SINGLE
        .replace("Milled |", "MilledOnce |")
        .replace("Card.nonLand", "Creature");
    for (watch, expected) in [(SINGLE, 3), (player.as_str(), 2)] {
        let mut s = Script::new(scene(watch).build());
        mill(&mut s);
        assert_eq!(s.st.stack.len(), expected);
        for _ in 0..expected {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, 40 + expected as i32);
    }
}
#[test]
fn optional_reward_uses_the_original_count_and_is_limited_by_acceptance() {
    let mut sc = scene(HATCH);
    sc.library(C, "Test Marsh Ash", 6);
    let mut s = Script::new(sc.build());
    for accept in [false, true] {
        mill(&mut s);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].facts.amount, if accept { 2 } else { 5 });
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("optional reward", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
    }
    assert_eq!(
        s.count(|e| matches!(e, Event::TokenCreated { controller: A, .. })),
        2
    );
    mill(&mut s);
    assert!(s.st.stack.is_empty());
}
#[test]
fn source_power_in_a_death_trigger_uses_its_last_known_counters() {
    const DUST: &str = "Name:Test Bright Dust\nManaCost:2\nTypes:Creature Elemental\nPT:1/2\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Scatter | TriggerDescription$ Text.\n\
SVar:Scatter:DB$ Radiation | Defined$ Opponent | Num$ TriggeredCard$CardPower\nOracle:Text.";
    const KILL: &str = "Name:Test Marsh Bolt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[DUST, KILL], &[]),
        679,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 4);
    }
    let id = sc.card(A, Battlefield, "Test Bright Dust");
    sc.counters(id, CounterKind::PlusOne, 3);
    sc.card(A, Hand, "Test Marsh Bolt");
    let mut s = Script::new(sc.build());
    s.cast("Test Marsh Bolt")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).counters_of(CounterKind::RAD), 0);
    for p in [B, C] {
        assert_eq!(s.st.player(p).counters_of(CounterKind::RAD), 4);
    }
}
#[test]
fn other_filters_and_other_target_limits_remain_blocked() {
    for bad in [
        COUNT.replace("Card.nonLand", "Card.Green"),
        COUNT.replace("Player$ Player", "Player$ Opponent"),
        COUNT.replace("TriggerCount$Amount", "TriggerCount$Amount/Twice"),
        COUNT.replace("MilledAll", "MilledOnce"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
