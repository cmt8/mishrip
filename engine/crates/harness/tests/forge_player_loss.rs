//! D-1726. A loss looks back before either a player or an
//! attachment leaves. Check each player in a simultaneous batch.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Last Bell";
const BELL:&str="Name:Test Last Bell
ManaCost:2
Types:Artifact
T:Mode$ LosesGame | ValidPlayer$ Player.Opponent | TriggerZones$ Battlefield | Execute$ Sound | TriggerDescription$ Text.
SVar:Sound:DB$ GainLife | Defined$ You | LifeAmount$ 3
Oracle:Text.";
const BIND: &str = "Name:Test Bound Bell
ManaCost:1
Types:Enchantment Aura
K:Enchant:Player
T:Mode$ LosesGame | ValidPlayer$ Player.EnchantedBy | Execute$ Sound | TriggerDescription$ Text.
SVar:Sound:DB$ GainLife | Defined$ You | LifeAmount$ N | SubAbility$ Books
SVar:Books:DB$ Draw | NumCards$ N | Defined$ You
SVar:N:Count$CardCounters.CHARGE
Oracle:Text.";
const MANY: &str = "Name:Test Loud Chorus\nManaCost:0\nTypes:Sorcery\nA:SP$ LoseLife | Defined$ Opponent | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Last Note\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 50 | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn setup(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[text, BIND, MANY, LOSS, STEAL], &[]),
        1726,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        A,
        Hand,
        &["Test Loud Chorus", "Test Last Note", "Test Loan"],
    );
    sc
}
#[test]
fn every_losing_opponent_triggers_except_for_a_departing_controller() {
    for text in [
        BELL.to_owned(),
        BELL.replace("ValidPlayer$ Player.Opponent | ", ""),
    ] {
        let mut sc = setup(&text);
        sc.life(B, 3);
        sc.life(C, 5);
        let bell = sc.card(A, Battlefield, NAME);
        let gone = sc.card(B, Battlefield, NAME);
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(bell))
                .join(" ")
                .contains("loses the game")
        );
        s.cast("Test Loud Chorus").pay().pass_all();
        assert!(s.st.player(B).has_lost && s.st.player(C).has_lost);
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        assert_eq!(s.options().len(), 2);
        assert!(
            s.options()
                .iter()
                .all(|o| matches!(o,OptionDesc::Trigger{source,..}if *source==bell))
        );
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..}if *source==gone)),
            0
        );
        s.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
        assert_eq!(s.st.player(A).life, 46);
    }
}
#[test]
fn a_survivor_keeps_the_trigger_when_its_owner_departs() {
    let mut sc = setup(BELL);
    let bell = sc.card(B, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Loan").target_object(bell).pay().pass_all();
    s.cast("Test Last Note").target_player(B).pay().pass_all();
    assert!(s.st.player(B).has_lost);
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source,..}if *source==bell)),
        1
    );
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
}
#[test]
fn the_aura_tracks_its_player_and_uses_its_last_counters_after_departure() {
    for player in [B, C] {
        let mut sc = setup(BELL);
        let aura = sc.card(A, Battlefield, "Test Bound Bell");
        sc.attach_to_player(aura, B);
        sc.counters(aura, CounterKind::CHARGE, 3);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(aura)).join(" ");
        assert!(text.contains("enchanted player loses the game"), "{text}");
        s.cast("Test Last Note")
            .target_player(player)
            .pay()
            .pass_all();
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..}if *source==aura)),
            usize::from(player == B)
        );
        if player == C {
            continue;
        }
        assert!(s.find(A, Graveyard, "Test Bound Bell").is_some());
        let hand = s.st.zones.hands[A.index()].len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, 43);
            assert_eq!(g.st.zones.hands[A.index()].len(), hand + 3);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn reject_unknown_conditions_and_a_player_link_on_a_non_aura() {
    for bad in [
        BELL.replace("Player.Opponent", "Player.EnchantedBy"),
        BELL.replace("Player.Opponent", "Player.Opponent+Active"),
        BELL.replace("Battlefield", "Graveyard"),
        BELL.replace("TriggerZones$ Battlefield | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
