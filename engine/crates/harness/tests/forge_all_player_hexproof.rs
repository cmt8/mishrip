//! D-808. CR 119.8, 611.2c, 702.11c (2026-11-06).
use card_model::{Keyword, TargetFilter, describe::rules_text};
use engine_core::{
    Event, GameConfig, PlayerId, layers::chars, players, stack::Target, targeting::is_legal,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const STAY: &str = "Name:Test Wide Shelter\nManaCost:0\nTypes:Instant\n\
 A:SP$ PumpAll | ValidCards$ Creature | KW$ Hexproof & Indestructible | SubAbility$ Cover | SpellDescription$ Text.\n\
 SVar:Cover:DB$ Pump | Defined$ Player | KW$ Hexproof | SubAbility$ Save\n\
 SVar:Save:DB$ Effect | ReplacementEffects$ Protect,Stop | StaticAbilities$ Keep\n\
 SVar:Protect:Event$ GameLoss | ValidPlayer$ Player | Layer$ CantHappen | Description$ Text.\n\
 SVar:Stop:Event$ GameWin | ValidPlayer$ Player | Layer$ CantHappen | Secondary$ True | Description$ Text.\n\
 SVar:Keep:Mode$ CantLoseLife | ValidPlayer$ Player | Description$ Text.\nOracle:Text.";
const FOX: &str =
    "Name:Test Shelter Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nK:Flash\nOracle:Flash";
const HIT: &str = "Name:Test Shelter Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const WIN: &str = "Name:Test Shelter Medal\nManaCost:0\nTypes:Instant\nA:SP$ WinsGame | Defined$ You | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Shelter Fall\nManaCost:0\nTypes:Instant\nA:SP$ LosesGame | Defined$ Player | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[STAY, FOX, HIT, WIN, LOSS], &[]),
        808,
    );
    sc.turn(A, Step::End);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.card(p, Battlefield, "Test Shelter Fox");
        sc.card(p, Hand, "Test Shelter Spark");
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Wide Shelter",
            "Test Shelter Fox",
            "Test Shelter Medal",
            "Test Shelter Fall",
        ],
    );
    sc
}
#[test]
fn each_player_keeps_their_own_targets_and_only_existing_creatures_gain_keywords() {
    let mut s = Script::new(setup().build());
    let before = s.st.zones.battlefield.clone();
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Wide Shelter").unwrap())).join(" ");
    assert!(
        text.to_lowercase().contains("each player has hexproof"),
        "{text}"
    );
    s.cast("Test Wide Shelter").pass_all();
    for p in [A, B, C] {
        let from = s.find(p, Hand, "Test Shelter Spark").unwrap();
        for q in [A, B, C] {
            assert_eq!(
                is_legal(
                    &s.st,
                    &TargetFilter::AnyTarget,
                    Target::Player(q),
                    p,
                    Some(from),
                    None
                ),
                p == q
            );
        }
    }
    for &id in &before {
        assert!(chars(&s.st, id).has(Keyword::Hexproof));
        assert!(chars(&s.st, id).has(Keyword::Indestructible));
    }
    s.cast("Test Shelter Fox").pass_all();
    let new = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|id| !before.contains(id))
        .unwrap();
    assert!(!chars(&s.st, new).has(Keyword::Hexproof));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.cast("Test Shelter Medal")
            .pass_all()
            .cast("Test Shelter Fall")
            .pass_all();
        assert!(game.st.result.is_none());
        game.cast("Test Shelter Spark").target_player(A).pass_all();
        assert_eq!(
            game.count(|e| matches!(e, Event::DamageDealt { amount: 3, .. })),
            1
        );
        assert_eq!(game.st.player(A).life, 40);
        game.pass_all();
        assert_eq!(game.st.turn.step, Step::Upkeep);
        for p in [A, B, C] {
            assert!(!players::has_hexproof(&game.st, p));
            assert!(players::can_lose_life(&game.st, p));
            assert!(players::can_win_by_effect(&game.st, p));
        }
        game.cast("Test Shelter Spark").target_player(A).pass_all();
        assert_eq!(game.st.player(A).life, 37);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_opposing_players_hexproof_invalidates_the_existing_target() {
    let mut s = Script::new(setup().build());
    s.cast("Test Shelter Spark")
        .target_player(B)
        .cast("Test Wide Shelter")
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
}
#[test]
fn an_unrelated_keyword_or_duration_stays_blocked() {
    for bad in [
        STAY.replace("Player | KW$ Hexproof", "Player | KW$ Flying"),
        STAY.replace(
            "Player | KW$ Hexproof",
            "Player | KW$ Hexproof | Duration$ Permanent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
