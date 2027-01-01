//! D-888. Casting based on prior losses, actual draws and a life deficit.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Command, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LIMIT: &str = "Name:Test Night Gate\nManaCost:0\nTypes:Legendary Creature Cat\nPT:1/1\n\
S:Mode$ CantBeCast | EffectZone$ All | ValidCard$ Card.Self | CheckSVar$ Missing | SVarCompare$ EQ0 | Description$ Text.\n\
SVar:Missing:Count$LifeOppsLostThisTurn\nOracle:Text.";
const GUIDE: &str = "Name:Test Long Shadow\nManaCost:3\nTypes:Artifact\n\
S:Mode$ ReduceCost | Type$ Spell | Amount$ Lost | Activator$ You | ValidCard$ Creature | Description$ Text.\n\
SVar:Lost:Count$LifeOppsLostThisTurn\nOracle:Text.";
const LIBRARY: &str = "Name:Test Open Books\nManaCost:3\nTypes:Enchantment\n\
S:Mode$ ReduceCost | Type$ Spell | Amount$ Pages | Activator$ You | Description$ Text.\n\
SVar:Pages:PlayerCountOpponents$CardsDrawn\nOracle:Text.";
const GIANT: &str = "Name:Test Ash Giant\nManaCost:5 G\nTypes:Creature Giant\nPT:4/3\n\
S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | CheckSVar$ Now | SVarCompare$ LTInitial | Amount$ Difference | EffectZone$ All | Description$ Text.\n\
SVar:Difference:SVar$Initial/Minus.Now\nSVar:Initial:Count$YourStartingLife\nSVar:Now:Count$YourLifeTotal\nOracle:Text.";
const CAT: &str = "Name:Test Book Cat\nManaCost:4 G\nTypes:Creature Cat\nPT:2/2\nOracle:";
const NOTE: &str = "Name:Test Summons\nManaCost:4 G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Drain\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Restore\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Browse\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
fn scene(commander: bool) -> Scenario {
    let config = if commander {
        GameConfig::commander(3)
    } else {
        GameConfig::constructed_1v1()
    };
    let mut sc = Scenario::new(
        config,
        forge_test_catalog(
            &[LIMIT, GUIDE, LIBRARY, GIANT, CAT, NOTE, LOSE, GAIN, DRAW],
            &[],
        ),
        888,
    );
    for p in [A, B, C].into_iter().take(if commander { 3 } else { 2 }) {
        sc.library(p, "Island", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn costless_spells_still_require_a_loss_by_an_opponent() {
    for zone in [Command, Hand] {
        let mut sc = scene(true);
        let name = "Test Night Gate";
        let id = sc.commander(A, zone, name);
        sc.cards(A, Hand, &["Test Drain", "Test Drain", "Test Restore"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("unless an opponent lost life this turn"),
            "{text}"
        );
        assert!(!s.can_cast(name));
        s.cast("Test Drain").target_player(A).pass_all();
        assert!(!s.can_cast(name));
        s.cast("Test Drain")
            .target_player(C)
            .pass_all()
            .cast("Test Restore")
            .target_player(C)
            .pass_all();
        assert_eq!(s.st.player(C).life, 40);
        s.cast(name).pass_all();
        assert!(s.find(A, Battlefield, name).is_some());
    }
}
#[test]
fn losses_by_different_opponents_add_together_on_matching_spells() {
    let mut sc = scene(true);
    let id = sc.card(A, Battlefield, "Test Long Shadow");
    sc.card(A, Battlefield, "Forest");
    sc.cards(
        A,
        Hand,
        &[
            "Test Drain",
            "Test Drain",
            "Test Restore",
            "Test Book Cat",
            "Test Summons",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Creature spells you cast cost {1} less to cast for each 1 life"),
        "{text}"
    );
    s.cast("Test Drain")
        .target_player(B)
        .pass_all()
        .cast("Test Restore")
        .target_player(B)
        .pass_all();
    assert!(!s.can_cast("Test Book Cat"));
    s.cast("Test Drain").target_player(C).pass_all();
    assert!(s.can_cast("Test Book Cat"));
    assert!(!s.can_cast("Test Summons"));
    s.cast("Test Book Cat").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Book Cat").is_some());
}
#[test]
fn count_all_opposing_draws_and_preserve_colored_symbols() {
    for land in ["Forest", "Island"] {
        let mut sc = scene(true);
        let id = sc.card(A, Battlefield, "Test Open Books");
        sc.card(A, Battlefield, land);
        sc.cards(
            A,
            Hand,
            &["Test Browse", "Test Browse", "Test Browse", "Test Summons"],
        );
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("less to cast for each card your opponents have drawn this turn"),
            "{text}"
        );
        for p in [A, B, C] {
            assert!(!s.can_cast("Test Summons"));
            s.cast("Test Browse").target_player(p).pass_all();
        }
        assert_eq!(s.can_cast("Test Summons"), land == "Forest");
        if land == "Forest" {
            s.cast("Test Summons");
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.pay().pass_all();
                assert_eq!(g.st.player(A).life, 41);
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}
#[test]
fn only_a_positive_difference_from_this_games_starting_life_reduces_the_price() {
    for (commander, life, lands, ok) in [
        (true, 35, 1, true),
        (true, 36, 1, false),
        (true, 36, 2, true),
        (true, 20, 0, false),
        (false, 15, 1, true),
        (false, 20, 5, false),
        (false, 24, 6, true),
    ] {
        let mut sc = scene(commander);
        sc.life(A, life);
        sc.cards(A, Battlefield, &vec!["Forest"; lands]);
        sc.card(A, Hand, "Test Ash Giant");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Ash Giant"), ok, "{life}, {lands}");
        if ok {
            s.cast("Test Ash Giant").pay().pass_all();
            assert!(s.find(A, Battlefield, "Test Ash Giant").is_some());
        }
    }
}
#[test]
fn unsupported_counts_and_unlinked_life_conditions_are_rejected() {
    for bad in [
        LIMIT.replace("EQ0", "EQ2"),
        LIMIT.replace("EffectZone$ All", "EffectZone$ Hand"),
        LIMIT.replace("Card.Self", "Card.Self | Caster$ Player.Active"),
        GUIDE.replace("LifeOppsLostThisTurn", "LifeOppsLostLastTurn"),
        LIBRARY.replace("CardsDrawn", "CardsDrawnThisRound"),
        GIANT.replace("Initial/Minus.Now", "Now/Minus.Initial"),
        GIANT.replace("LTInitial", "GTInitial"),
        GIANT.replace("Initial/Minus.Now", "Initial/Plus.Now"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
