//! D-2340. See docs/rules-notes/d2340-life-exchange.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const TOKEN: (&str, &str) = (
    "test_spark",
    "Name:Test Spark\nManaCost:no cost\nTypes:Artifact Creature Construct\nPT:*/*\nOracle:",
);
const GAP: &str = "Name:Test Life Gap\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ExchangeLife | TargetMin$ 2 | TargetMax$ 2 | ValidTgts$ Player | RememberDifference$ True | SubAbility$ Make | SpellDescription$ Text.\n\
 SVar:Make:DB$ Token | TokenScript$ test_spark | TokenOwner$ You | TokenPower$ N | TokenToughness$ N | SubAbility$ Reset\n\
 SVar:Reset:DB$ Cleanup | ClearRemembered$ True\nSVar:N:Count$RememberedNumber/Abs\nOracle:Text.";
const SWAP: &str = "Name:Test Life Reader\nManaCost:0\nTypes:Creature Wizard\nPT:2/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Exchange | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Exchange:DB$ ExchangeLife | ValidTgts$ Opponent | RememberOwnLoss$ True | SubAbility$ Read\n\
 SVar:Read:DB$ Draw | Defined$ You | NumCards$ N | SubAbility$ Reset\n\
 SVar:Reset:DB$ Cleanup | ClearRemembered$ True\nSVar:N:Count$RememberedNumber\nOracle:Text.";
const PAIR: &str = "Name:Test Life Relay\nManaCost:1\nTypes:Artifact\n\
 A:AB$ ExchangeLife | Cost$ T | ValidTgts$ Player | TargetMin$ 2 | TargetMax$ 2 | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Life Scale\nManaCost:1\nTypes:Artifact\n\
 A:AB$ ExchangeLife | Cost$ T Sac<1/CARDNAME> | ValidTgts$ Opponent | ActivationPhases$ Upkeep | PlayerTurn$ True | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Still Life\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Life Echo\nManaCost:2\nTypes:Artifact\n\
 R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Double | Description$ Text.\n\
 SVar:Double:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ More\nSVar:More:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const SHIELD: &str = "Name:Test Dim Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
 S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GAP, SWAP, PAIR, OTHER, LOCK, GAIN, SHIELD], &[TOKEN]),
        2340,
    );
    sc.turn(A, Step::PrecombatMain);
    for (p, n) in [(A, 10), (B, 7), (C, 11)] {
        sc.life(p, n);
        sc.library(p, "Island", 12);
    }
    sc
}
fn cast_gap(mut sc: Scenario) -> Script {
    let id = sc.card(A, Hand, "Test Life Gap");
    let mut g = Script::new(sc.build());
    let text = rules_text(g.st.card_def(id)).join(" ");
    assert!(text.contains("difference"), "{text}");
    g.cast("Test Life Gap").target_player(B);
    assert!(!g.has(|_, o| matches!(
        o,
        OptionDesc::Target {
            target: Target::Player(B)
        }
    )));
    g.target_player(C).pay();
    g
}
fn spark(g: &Script) -> (i32, i32) {
    let id = g.find(A, Battlefield, "Test Spark").unwrap();
    let c = chars(&g.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}
fn life(g: &Script) -> [i32; 3] {
    [A, B, C].map(|p| g.st.player(p).life)
}

#[test]
fn exchange_in_one_batch_then_size_after_replacement_choice() {
    let mut sc = scene();
    sc.cards(B, Battlefield, &["Test Life Echo"; 2]);
    let mut g = cast_gap(sc);
    g.pass_all();
    assert_eq!((g.who(), g.kind()), (B, ChoiceKind::ChooseReplacement));
    assert_eq!(life(&g), [10, 7, 11]);
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    for game in [&mut g, &mut saved] {
        game.respond(Response::Pick(vec![0]));
        assert_eq!(life(game), [10, 23, 7]);
        assert_eq!(game.st.player(C).life_lost_this_turn, 4);
        assert_eq!(game.st.player(B).life_gained_this_turn, 16);
        assert_eq!(spark(game), (16, 16));
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
}

#[test]
fn prohibited_gain_or_loss_prevents_both_but_still_measures_the_pair() {
    for p in [B, C] {
        let mut sc = scene();
        sc.card(p, Battlefield, "Test Still Life");
        let mut g = cast_gap(sc);
        g.pass_all();
        assert_eq!(life(&g), [10, 7, 11]);
        assert_eq!(g.count(|e| matches!(e, Event::LifeChanged { .. })), 0);
        assert_eq!(spark(&g), (4, 4));
    }
}

#[test]
fn equal_life_creates_a_zero_token_before_state_based_actions() {
    let mut sc = scene();
    sc.life(C, 7);
    let mut g = cast_gap(sc);
    g.pass_all();
    assert_eq!(life(&g), [10, 7, 7]);
    assert_eq!(g.count(|e| matches!(e, Event::TokenCreated { .. })), 1);
    assert!(g.find(A, Battlefield, "Test Spark").is_none());
}

#[test]
fn an_illegal_player_supplies_neither_a_life_total_nor_a_difference() {
    let mut sc = scene();
    sc.card(B, Hand, "Test Dim Veil");
    let mut g = cast_gap(sc);
    g.pass().cast("Test Dim Veil").pass_all().pass_all();
    assert_eq!(life(&g), [10, 7, 11]);
    assert_eq!(g.count(|e| matches!(e, Event::TokenCreated { .. })), 0);
    assert!(g.st.stack.is_empty());
}

#[test]
fn target_the_opponent_on_entry_then_decide_on_resolution_and_draw_for_own_loss() {
    for (opponent, accept, totals, drawn) in [
        (B, true, [7, 13, 11], 3),
        (C, true, [11, 7, 10], 0),
        (B, false, [10, 7, 11], 0),
    ] {
        let mut sc = scene();
        sc.card(B, Battlefield, "Test Life Echo");
        sc.card(A, Hand, "Test Life Reader");
        let mut g = Script::new(sc.build());
        g.cast("Test Life Reader").pass_all();
        assert!(!g.has(|_, o| matches!(
            o,
            OptionDesc::Target {
                target: Target::Player(A)
            }
        )));
        g.target_player(opponent).pass_all();
        assert_eq!((g.who(), g.kind()), (A, ChoiceKind::MayAbility));
        assert_eq!(life(&g), [10, 7, 11]);
        g.pick("exchange", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(life(&g), totals);
        assert_eq!(g.st.zones.hands[A.index()].len(), drawn);
        assert!(g.st.stack.is_empty());
    }
}

#[test]
fn prohibited_optional_exchange_offers_no_choice_and_draws_nothing() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Still Life");
    sc.card(A, Hand, "Test Life Reader");
    let mut g = Script::new(sc.build());
    g.cast("Test Life Reader")
        .pass_all()
        .target_player(B)
        .pass_all();
    assert!(g.st.stack.is_empty());
    assert_eq!(life(&g), [10, 7, 11]);
    assert!(g.st.zones.hands[A.index()].is_empty());
}

#[test]
fn plain_activations_use_grouped_or_single_targets_and_preserve_timing() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Life Relay");
    let mut g = Script::new(sc.build());
    g.activate("Test Life Relay")
        .target_player(C)
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(life(&g), [10, 11, 7]);
    let mut sc = scene();
    sc.turn(A, Step::Upkeep);
    sc.card(A, Battlefield, "Test Life Scale");
    let mut g = Script::new(sc.build());
    g.activate("Test Life Scale")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(life(&g), [7, 10, 11]);
    assert!(g.find(A, Graveyard, "Test Life Scale").is_some());
}

#[test]
fn unsupported_counts_targets_and_memory_consumers_stay_blocked() {
    for bad in [
        PAIR.replace("TargetMin$ 2", "TargetMin$ 1"),
        PAIR.replace("ValidTgts$ Player", "ValidTgts$ Opponent"),
        SWAP.replace("Defined$ You", "Defined$ Targeted"),
        SWAP.replace("Count$RememberedNumber", "Count$RememberedNumber/Plus.1"),
        SWAP.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SWAP.replace("RememberOwnLoss", "RememberDifference"),
        SWAP.replace("OptionalDecider$ You | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
