//! D-1783. CR 115.10, 202.3e, 608.2d,h. A random opponent, then a choice.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, events::DamageTarget,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SOURCE:&str="Name:Test Shard Flier
ManaCost:3
Types:Creature Bird
PT:2/4
K:Lifelink
T:Mode$ SpellCast | ValidActivatingPlayer$ You | ActivatorThisTurnCast$ EQ1 | ValidCard$ Card | Execute$ Roll | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Roll:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | Random$ True | SubAbility$ Hit
SVar:Hit:DB$ DealDamage | PlayerChoices$ ChosenPlayer | CardChoices$ Planeswalker.ControlledBy ChosenPlayer | NumDmg$ Value | SubAbility$ End
SVar:End:DB$ Cleanup | ClearChosenPlayer$ True
SVar:Value:TriggeredSpellAbility$CardManaCostLKI
Oracle:Text.";
const WALKER: &str = "Name:Test Hill Singer\nManaCost:2\nTypes:Planeswalker Scout\nLoyalty:6\nK:Hexproof\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Cloud Feast\nManaCost:X G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const STOP: &str = "Name:Test Cloud Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Cloud Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn scene(players: u8, seed: u64) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[SOURCE, WALKER, SPELL, STOP, LIFT], &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in 0..players {
        sc.library(PlayerId(p), "Island", 12);
    }
    sc.cards(A, Battlefield, &["Forest"; 7]);
    let id = sc.card(A, Battlefield, "Test Shard Flier");
    sc.cards(A, Hand, &["Test Cloud Feast", "Test Cloud Feast"]);
    sc.cards(B, Hand, &["Test Cloud Stop", "Test Cloud Lift"]);
    (sc, id)
}
fn walker(sc: &mut Scenario, who: PlayerId) -> ObjectId {
    let id = sc.card(who, Battlefield, "Test Hill Singer");
    sc.counters(id, CounterKind::LOYALTY, 6);
    id
}
#[test]
fn only_the_random_opponents_walkers_are_offered_and_choice_replays() {
    let mut seats = [false; 3];
    for seed in 0..10 {
        let (mut sc, source) = scene(3, seed);
        walker(&mut sc, A);
        let left = [walker(&mut sc, B), walker(&mut sc, B)];
        let right = [walker(&mut sc, C)];
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("first spell")
                && text.contains("at random")
                && text.contains("mana value")
                && text.contains("or a planeswalker"),
            "{text}"
        );
        s.cast("Test Cloud Feast").x(2).pay();
        assert_eq!(s.st.stack.len(), 2);
        assert!(s.st.stack[1].targets.iter().all(|t| t.is_empty()));
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseDamageRecipient { amount: 3 });
        assert_eq!(s.who(), A);
        let OptionDesc::Player { player } = s.options()[0] else {
            panic!("missing player")
        };
        seats[player.index()] = true;
        let options = if player == B {
            left.as_slice()
        } else {
            right.as_slice()
        };
        assert_eq!(s.options().len(), 1 + options.len());
        for &card in options {
            assert!(s.options().contains(&OptionDesc::Card { card }));
        }
        let saved = save_json(&s.st);
        let mut replay = Script::new(load_json(&saved).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick("hexproof walker", |_, o| {
                *o == OptionDesc::Card { card: options[0] }
            });
            assert_eq!(g.st.object(options[0]).counters_of(CounterKind::LOYALTY), 3);
            assert_eq!(g.st.player(A).life, 43);
            for seat in [B, C] {
                assert_eq!(g.st.player(seat).life, 40);
            }
            g.st.check_invariants().unwrap();
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        let mut hit_player = Script::new(load_json(&saved).unwrap());
        hit_player.pick("player", |_, o| *o == OptionDesc::Player { player });
        assert_eq!(hit_player.st.player(player).life, 37);
        assert_eq!(
            hit_player
                .st
                .object(options[0])
                .counters_of(CounterKind::LOYALTY),
            6
        );
    }
    assert_eq!(seats, [false, true, true]);
}
#[test]
fn countered_spell_and_departed_dealer_keep_x_and_lifelink() {
    let (sc, source) = scene(2, 1783);
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Feast")
        .x(3)
        .pay()
        .pass()
        .cast("Test Cloud Stop")
        .target("Test Cloud Feast")
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Cloud Feast").is_some());
    s.pass()
        .cast("Test Cloud Lift")
        .target_object(source)
        .pass_all();
    assert!(!s.st.still_there(source));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.count(|e|matches!(e,Event::DamageDealt{source:id,target:DamageTarget::Player(B),amount:4,combat:false} if *id==source)),1);
    assert_eq!(s.st.player(B).life, 36);
    assert_eq!(s.st.player(A).life, 44);
    assert!(s.st.stack.is_empty());
}
#[test]
fn the_first_spell_is_per_turn_even_on_the_opponents_turn() {
    let (mut sc, _) = scene(2, 1783);
    sc.turn(B, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Cloud Feast")
        .x(1)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 38);
    s.pass().cast("Test Cloud Feast").x(1).pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 38);
}
#[test]
fn ordinary_scripts_must_supply_both_choices_and_clear_the_binding() {
    assert!(forge_test_blockers(SOURCE).is_empty());
    for bad in [
        SOURCE.replace(
            "PlayerChoices$ ChosenPlayer | CardChoices$ Planeswalker.ControlledBy ChosenPlayer",
            "Defined$ ChosenPlayer",
        ),
        SOURCE.replace("Random$ True", "Random$ False"),
        SOURCE.replace("Planeswalker.ControlledBy ChosenPlayer", "Planeswalker"),
        SOURCE.replace("ChosenPlayer | CardChoices", "You | CardChoices"),
        SOURCE.replace("NumDmg$ Value", "NumDmg$ Value | Random$ True"),
        SOURCE.replace("ClearChosenPlayer$ True", "ClearChosenPlayer$ False"),
        SOURCE.replace(
            "TriggeredSpellAbility$CardManaCostLKI",
            "Count$CardsInYourHand",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
