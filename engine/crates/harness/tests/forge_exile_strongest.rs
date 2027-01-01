//! D-1664. Exile greatest power in APNAP order, then damage from LKI.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, client::Seat, seat_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test High Tide";
const WAVE: &str = "Name:Test High Tide\nManaCost:0\nTypes:Instant\n\
 A:SP$ RepeatEach | RepeatSubAbility$ Pick | RepeatPlayers$ Player.Opponent | SubAbility$ Away | SpellDescription$ Text.\n\
 SVar:Pick:DB$ ChooseCard | Choices$ Creature.greatestPowerControlledByRemembered | Defined$ Player.IsRemembered | ChoiceTitle$ Choose strongest | Mandatory$ True | RememberChosen$ True\n\
 SVar:Away:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered | Origin$ Battlefield | Destination$ Exile | SubAbility$ Now\n\
 SVar:Now:DB$ RepeatEach | RepeatSubAbility$ Hit | RepeatPlayers$ Player.Opponent | DamageMap$ True | ConditionZone$ Graveyard | ConditionPresent$ Instant.YouOwn,Sorcery.YouOwn | ConditionCompare$ GE2 | SubAbility$ Clear\n\
 SVar:Hit:DB$ DealDamage | Defined$ Player.IsRemembered | NumDmg$ Size\n\
 SVar:Size:RememberedLKI$Valid Card.RememberedPlayerCtrl$CardPower\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const FOX: &str = "Name:Test Tide Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/3\nOracle:";
const BOAR: &str = "Name:Test Tide Boar\nManaCost:3\nTypes:Creature Boar\nPT:4/3\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
const STONE: &str = "Name:Test Tide Stone\nManaCost:1\nTypes:Creature Golem\nPT:-2/3\nOracle:";
const DAWN: &str =
    "Name:Test Tide Dawn\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const TAKE: &str = "Name:Test Tide Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(mastery: bool) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WAVE, FOX, STONE, BOAR, DAWN, TAKE], &[]),
        1664,
    );
    sc.turn(B, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Hand, NAME);
    sc.cards(A, Graveyard, &["Test Tide Dawn", "Test Tide Boar"]);
    sc.cards(B, Graveyard, &[NAME, NAME]);
    if mastery {
        sc.card(A, Graveyard, NAME);
    }
    sc
}
fn cast(s: &mut Script) {
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("greatest power")
            && words.contains("power of the creature they exiled")
            && words.contains("graveyard"),
        "{words}"
    );
    s.pass().pass().cast(NAME).pass_all();
}
#[test]
fn tie_signed_power_and_sacrifice_restrictions_do_not_change_the_exile() {
    for mastery in [false, true] {
        let mut sc = scene(mastery);
        let mine = sc.card(A, Battlefield, "Test Tide Boar");
        let high = sc.card(B, Battlefield, "Test Tide Boar");
        let low = sc.card(B, Battlefield, "Test Tide Fox");
        let other = sc.card(C, Battlefield, "Test Tide Fox");
        sc.counters(other, CounterKind::PlusOne, 2);
        let tied = sc.card(C, Battlefield, "Test Tide Boar");
        let mut s = Script::new(sc.build());
        cast(&mut s);
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, B));
        assert_eq!(s.options(), [OptionDesc::Card { card: high }]);
        s.respond(Response::Pick(vec![0]));
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, C));
        assert_eq!(
            seat_view(&s.st, Seat::Spectator).public_choices,
            [(B, vec![high])]
        );
        assert!(s.st.still_there(high));
        assert_eq!(s.options().len(), 2);
        let hash = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
        assert_eq!(s.st.state_hash(), hash);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("fox", |_, o| *o == OptionDesc::Card { card: other });
            assert_eq!(g.st.zones.exile.len(), 2);
            assert!([mine, low, tied].iter().all(|&id| g.st.still_there(id)));
            assert_eq!(g.st.player(A).life, 40);
            for p in [B, C] {
                assert_eq!(g.st.player(p).life, if mastery { 36 } else { 40 });
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn an_empty_player_and_a_negative_maximum_create_no_damage_events() {
    let mut sc = scene(true);
    let lower = sc.card(C, Battlefield, "Test Tide Stone");
    let higher = sc.card(C, Battlefield, "Test Tide Stone");
    sc.counters(higher, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    cast(&mut s);
    assert_eq!(s.who(), C);
    assert_eq!(s.options(), [OptionDesc::Card { card: higher }]);
    s.respond(Response::Pick(vec![0]));
    assert!(s.st.still_there(lower));
    assert_eq!(s.st.zones.exile.len(), 1);
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
}

#[test]
fn the_player_who_controlled_a_stolen_creature_takes_its_last_power() {
    let mut sc = scene(true);
    let fox = sc.card(A, Battlefield, "Test Tide Fox");
    sc.counters(fox, CounterKind::PlusOne, 3);
    sc.card(B, Hand, "Test Tide Theft");
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Theft").target_object(fox).pass_all();
    cast(&mut s);
    assert_eq!(s.who(), B);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.player(B).life, 35);
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn reject_wrong_memory_scope_destination_optional_or_ungrouped_damage() {
    for bad in [
        WAVE.replace("Mandatory$ True", "Mandatory$ False"),
        WAVE.replace("Card.RememberedPlayerCtrl", "Card.YouCtrl"),
        WAVE.replace("CardPower", "CardToughness"),
        WAVE.replace("DamageMap$ True", "DamageMap$ False"),
        WAVE.replace("Destination$ Exile", "Destination$ Graveyard"),
        WAVE.replace("ConditionZone$ Graveyard", "ConditionZone$ Hand"),
        WAVE.replace(
            "ConditionPresent$",
            "ConditionDefined$ Targeted | ConditionPresent$",
        ),
        WAVE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
