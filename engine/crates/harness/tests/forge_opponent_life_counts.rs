//! D-1618. See docs/rules-notes/d1618-opponent-life-counts.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const READ:&str="Name:Test Wind Seer
ManaCost:2
Types:Legendary Planeswalker Ajani
Loyalty:3
A:AB$ Surveil | Cost$ AddCounter<0/LOYALTY> | Amount$ 1 | Planeswalker$ True | SubAbility$ Books | SpellDescription$ Text.
SVar:Books:DB$ Draw | Defined$ You | NumCards$ PlayerCountRegisteredOpponents$HasPropertyLostLifeThisTurn
Oracle:Text.";
const RING:&str="Name:Test Hawk Bell
ManaCost:2
Types:Enchantment
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Drain | TriggerDescription$ Text.
SVar:Drain:DB$ LoseLife | Defined$ Opponent | LifeAmount$ 2 | SubAbility$ Flock
SVar:Flock:DB$ Token | TokenScript$ test_hawk | TokenAmount$ N | TokenOwner$ You
SVar:N:PlayerCountOpponents$HasPropertylifeLTCount$YourLifeTotal
Oracle:Text.";
const HAWK: &str =
    "Name:Test Cold Hawk\nManaCost:no cost\nColors:white\nTypes:Creature Bird\nPT:1/1\nOracle:";
const COAT:&str="Name:Test Ash Herald
ManaCost:1
Types:Creature Elf
PT:1/1
K:ETBReplacement:Other:Grow:Mandatory:Battlefield:Creature.YouCtrl+Other
SVar:Grow:DB$ PutCounter | ETB$ True | Defined$ ReplacedCard | CounterType$ P1P1 | CounterNum$ PlayerCountRegisteredOpponents$HasPropertyLostLifeThisTurn | SpellDescription$ Text.
Oracle:Text.";
const FOX: &str = "Name:Test Ash Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const LOSS: &str = "Name:Test Ash Rain\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Ash Bloom\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 7 | SpellDescription$ Text.\nOracle:Text.";
const SUM: &str = "Name:Test Ash Echo\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ N | SpellDescription$ Text.\nSVar:N:Count$LifeOppsLostThisTurn\nOracle:Text.";
const DRAW: &str = "Name:Test Ash Count\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ N | SpellDescription$ Text.\nSVar:N:PlayerCountOpponents$HasPropertyLostLifeThisTurn/Twice\nOracle:Text.";
fn scene(extras: &[&str]) -> Scenario {
    let mut cards = vec![FOX, LOSS, GAIN, SUM, DRAW];
    cards.extend(extras);
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&cards, &[("test_hawk", HAWK)]),
        1618,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Island", 12);
    }
    sc.cards(A, Hand, &["Test Ash Rain"; 4]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Ash Bloom",
            "Test Ash Echo",
            "Test Ash Count",
            "Test Ash Fox",
        ],
    );
    sc
}
fn drain(s: &mut Script, p: PlayerId) {
    s.cast("Test Ash Rain").target_player(p).pass_all();
}
#[test]
fn count_distinct_opponents_after_a_gain_and_a_departure() {
    let mut sc = scene(&[READ]);
    let id = sc.card(A, Battlefield, "Test Wind Seer");
    sc.counters(id, CounterKind::LOYALTY, 3);
    sc.life(C, 2);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("opponents who lost life this turn"), "{text}");
    for p in [A, B, B, C] {
        drain(&mut s, p);
    }
    assert!(s.st.player(C).has_lost);
    s.cast("Test Ash Bloom").target_player(B).pass_all();
    assert!(s.st.player(B).life > 40);
    s.activate("Test Wind Seer").pass_all();
    assert_eq!(s.kind(), ChoiceKind::SurveilGraveyard);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Pick(vec![]));
        assert_eq!(g.st.player(A).drawn_this_turn, 2);
        g.cast("Test Ash Count").pass_all();
        assert_eq!(g.st.player(A).drawn_this_turn, 6);
        g.cast("Test Ash Echo").pass_all();
        assert_eq!(g.st.player(A).life, 44);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn current_life_comparison_follows_earlier_loss_and_excludes_ties_and_departures() {
    let mut sc = scene(&[RING]);
    let id = sc.card(A, Battlefield, "Test Hawk Bell");
    sc.life(B, 42);
    sc.life(C, 2);
    sc.life(D, 41);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("opponents who have less life than you"),
        "{text}"
    );
    drain(&mut s, C);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.player(D).life, 39);
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Test Cold Hawk")
            .count(),
        1
    );
}
#[test]
fn replacement_counts_one_counter_per_opponent_on_entry() {
    let mut sc = scene(&[COAT]);
    sc.card(A, Battlefield, "Test Ash Herald");
    let mut s = Script::new(sc.build());
    for p in [A, B, B, C] {
        drain(&mut s, p);
    }
    s.cast("Test Ash Fox").pass_all();
    let id = s.find(A, Battlefield, "Test Ash Fox").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
}
#[test]
fn clear_the_loss_history_for_a_new_turn() {
    let mut s = Script::new(scene(&[]).build());
    drain(&mut s, B);
    s.pass_all().pass_all().pass();
    assert_eq!(s.st.turn.active, B);
    while s.who() != A {
        s.pass();
    }
    s.cast("Test Ash Count").pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
}
#[test]
fn unrecognized_player_groups_and_properties_stay_blocked() {
    for bad in [
        READ.replace("RegisteredOpponents", "RegisteredAllies"),
        READ.replace("LostLifeThisTurn", "LostLifeLastTurn"),
        DRAW.replace("LostLifeThisTurn", "LifeTotal"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn use_the_source_controllers_opponents_when_someone_else_gets_the_mana() {
    let rock="Name:Test Dawn Stone
ManaCost:2
Types:Artifact
T:Mode$ Phase | Phase$ Main2 | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.
SVar:Reward:DB$ Mana | Produced$ C | Amount$ N | Defined$ TriggeredPlayer
SVar:N:PlayerCountOpponents$HasPropertyLostLifeThisTurn/Twice
Oracle:Text.";
    let mut sc = scene(&[rock]);
    sc.turn(A, Step::EndOfCombat);
    sc.card(B, Battlefield, "Test Dawn Stone");
    let mut s = Script::new(sc.build());
    drain(&mut s, A);
    drain(&mut s, C);
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::PostcombatMain);
    assert_eq!(s.st.player(A).mana_pool.total(), 4);
    assert!(s.st.player(B).mana_pool.is_empty());
}
