//! D-345. See docs/rules-notes/d345-player-amounts.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HALF: &str = "Name:Test Dusk Blade\nManaCost:2\nTypes:Creature Scout\nPT:2/3\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Cut | TriggerDescription$ Text.\n\
 SVar:Cut:DB$ LoseLife | Defined$ TriggeredTarget | LifeAmount$ Loss\nSVar:Loss:TriggeredTarget$LifeTotal/HalfUp\nOracle:Text.";
const DRAW: &str = "Name:Test Dusk Tide\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Draw | ValidTgts$ Player | NumCards$ Pages | SubAbility$ Cost | SpellDescription$ Text.\n\
 SVar:Cost:DB$ LoseLife | LifeAmount$ Loss | Defined$ Targeted\nSVar:Pages:TargetedPlayer$CardsInLibrary/HalfUp\nSVar:Loss:TargetedPlayer$LifeTotal/HalfUp\nOracle:Text.";
const MILL: &str = "Name:Test Dusk Wind\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Mill | ValidTgts$ Opponent | NumCards$ Pages | SpellDescription$ Text.\n\
 SVar:Pages:TargetedPlayer$CardsInLibrary/HalfDown\nOracle:Text.";
const GAIN: &str = "Name:Test Dusk Shelter\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const PICK: &str = "Name:Test Dusk Read\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn setup(half: &str, n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[half, DRAW, MILL, GAIN, PICK], &[]),
        345,
    );
    sc.library(A, "Island", 10);
    sc.library(B, "Forest", n);
    sc.library(C, "Plains", 11);
    sc.life(B, 19);
    sc
}

#[test]
fn a_damage_trigger_uses_current_life_of_the_damaged_player() {
    for (round, life) in [("HalfUp", 8), ("HalfDown", 9), ("respond", 10)] {
        let text = if round == "respond" {
            HALF.into()
        } else {
            HALF.replace("HalfUp", round)
        };
        let mut sc = setup(&text, 8);
        sc.turn(A, Step::BeginningOfCombat);
        sc.card(A, Battlefield, "Test Dusk Blade");
        sc.card(B, Hand, "Test Dusk Shelter");
        let mut s = Script::new(sc.build());
        s.pass_all().pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
        for _ in 0..8 {
            if !s.st.stack.is_empty() {
                break;
            }
            match s.kind() {
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                ChoiceKind::Priority => s.pass_all(),
                k => panic!("{k:?}"),
            };
        }
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.player(B).life, 17);
        if round == "respond" {
            s.pass().cast("Test Dusk Shelter").pay().pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let first = s.events.len();
        s.pass_all();
        saved.pass_all();
        assert_eq!(s.events[first..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(s.st.player(B).life, life);
        assert_eq!(s.st.player(A).life, 40);
        assert_eq!(s.st.player(C).life, 40);
    }
}

#[test]
fn each_half_reads_its_own_operand() {
    for n in [0, 1, 6, 7] {
        let mut sc = setup(HALF, n);
        sc.card(A, Hand, "Test Dusk Tide");
        let mut s = Script::new(sc.build());
        s.cast("Test Dusk Tide").target_player(B).pay().pass_all();
        assert_eq!(s.st.zones.libraries[B.index()].len(), n / 2);
        assert_eq!(s.st.zones.hands[B.index()].len(), n.div_ceil(2));
        assert_eq!(s.st.player(B).life, 9);
        let view = player_view(&s.st, A);
        assert!(view.players[B.index()].hand.is_none());
        assert!(view.revealed.is_empty());
    }
}

#[test]
fn the_library_count_is_taken_after_a_response_and_rounded_down() {
    let mut sc = setup(HALF, 6);
    sc.card(A, Hand, "Test Dusk Wind");
    sc.card(B, Hand, "Test Dusk Read");
    let mut s = Script::new(sc.build());
    s.cast("Test Dusk Wind")
        .target_player(B)
        .pay()
        .pass()
        .cast("Test Dusk Read")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.libraries[B.index()].len(), 3);
    assert_eq!(s.st.zones.graveyards[B.index()].len(), 3);
    assert_eq!(s.st.zones.libraries[C.index()].len(), 11);
}

#[test]
fn player_counts_require_one_identifiable_player() {
    for bad in [
        MILL.replace("ValidTgts$ Opponent", "Defined$ You"),
        MILL.replace("TargetedPlayer", "TriggeredTarget"),
        MILL.replace("CardsInLibrary", "CardsInOtherZone"),
        HALF.replace("TriggeredTarget$LifeTotal", "TargetedPlayer$LifeTotal"),
        HALF.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
