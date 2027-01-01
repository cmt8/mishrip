//! D-1027. The optional cost changes the allowable number of modes.
use card_model::{CounterKind, OptionalCostKind::Kicker, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Spring Rites";
const RITES:&str="Name:Test Spring Rites
ManaCost:1
Types:Instant
K:Kicker:1
A:SP$ Charm | MinCharmNum$ Low | CharmNum$ High | Choices$ Sprout,Bloom,Harvest | AdditionalDescription$ Kicker opens choices.
SVar:Sprout:DB$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1
SVar:Bloom:DB$ GainLife | ValidTgts$ Player | LifeAmount$ Most
SVar:Harvest:DB$ Draw | NumCards$ 1
SVar:Low:Count$Kicked.0.1
SVar:High:Count$Kicked.3.1
SVar:Most:Count$Valid Creature.TargetedPlayerCtrl$GreatestCardPower
Oracle:Text.";
const NARROW: &str = "Name:Test Spring Rites
ManaCost:1
Types:Instant
K:Kicker:1
A:SP$ Charm | MinCharmNum$ Low | CharmNum$ High | Choices$ Wake,Rest
SVar:Wake:DB$ Untap | ValidTgts$ Creature
SVar:Rest:DB$ Tap | ValidTgts$ Creature
SVar:Low:Count$Kicked.0.1
SVar:High:Count$Kicked.2.1
Oracle:Text.";
const FOX: &str = "Name:Test Dawn Fox\nManaCost:1\nTypes:Creature Fox\nPT:3/2\nOracle:";
const WALL: &str = "Name:Test Thorn Wall\nManaCost:1\nTypes:Creature Wall\nPT:0/4\nS:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<3> | Description$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Spring Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn scene(spell: &str, mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, FOX, WALL, COPY], &[]),
        1027,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    for _ in 0..mana {
        sc.card(A, Battlefield, "Forest");
    }
    sc.card(A, Hand, NAME);
    sc
}
fn kick(s: &mut Script, pay: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Kicker));
    s.pick("kicker", |_, o| {
        if pay {
            matches!(o, OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    });
}
#[test]
fn without_the_optional_payment_choose_one_mode_with_legal_targets() {
    for mana in [1, 2] {
        let mut s = Script::new(scene(RITES, mana).build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("If this spell was kicked, choose any number instead."),
            "{text}"
        );
        assert_eq!(text.matches('•').count(), 3);
        s.cast(NAME);
        if mana == 2 {
            kick(&mut s, false);
        }
        assert_eq!(s.kind(), ChoiceKind::ChooseModes);
        assert_eq!(
            s.options(),
            [OptionDesc::Mode { index: 1 }, OptionDesc::Mode { index: 2 }]
        );
        s.mode(1).target_player(B).pay().pass_all();
        assert_eq!(s.st.player(B).life, 40);
    }
}
#[test]
fn resolve_in_printed_order_and_count_the_targeted_players_current_power() {
    let mut sc = scene(RITES, 2);
    let fox = sc.card(B, Battlefield, "Test Dawn Fox");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    kick(&mut s, true);
    assert!(matches!(
        s.next.as_ref().unwrap().prim,
        Primitive::PickN { min: 0, max: 3 }
    ));
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Pick(vec![1, 0]))
        .target_object(fox)
        .target_player(B)
        .pay();
    assert_eq!(s.st.stack[0].modes, [0, 1]);
    s.pass_all();
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 1);
    assert_eq!(s.st.player(B).life, 44);
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn an_empty_selection_is_legal_even_if_no_mode_has_an_affordable_target() {
    for wall in [false, true] {
        for mana in [1, 2] {
            let mut sc = scene(NARROW, mana);
            if wall {
                sc.card(B, Battlefield, "Test Thorn Wall");
                sc.life(A, 2);
            }
            let mut s = Script::new(sc.build());
            assert_eq!(s.can_cast(NAME), mana == 2);
            if mana == 1 {
                continue;
            }
            s.cast(NAME);
            assert!(!s.options().contains(&OptionDesc::Decline));
            kick(&mut s, true);
            s.pay();
            assert!(s.st.stack[0].modes.is_empty());
            s.pass_all();
            assert!(s.find(A, Graveyard, NAME).is_some());
        }
    }
}
#[test]
fn a_voluntary_zero_modes_still_pays_the_entire_cost() {
    let mut s = Script::new(scene(RITES, 2).build());
    s.cast(NAME);
    kick(&mut s, true);
    assert!(s.options().len() >= 2);
    s.respond(Response::Pick(vec![])).pay();
    assert!(s.st.stack[0].modes.is_empty());
    assert_eq!(s.st.stack[0].optional, Some(Kicker));
    s.pass_all();
    assert!(s.st.zones.hands[A.index()].is_empty());
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .all(|id| s.st.object(*id).tapped)
    );
}
#[test]
fn copies_keep_the_payment_and_the_chosen_subset() {
    let mut sc = scene(RITES, 2);
    sc.card(A, Hand, "Test Spring Echo");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    kick(&mut s, true);
    s.mode(2)
        .pay()
        .cast("Test Spring Echo")
        .target(NAME)
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(
        s.st.stack
            .iter()
            .all(|sp| sp.optional == Some(Kicker) && sp.modes == [2])
    );
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
}
#[test]
fn reject_invalid_branches_ambiguous_counts_and_bad_power_queries() {
    for bad in [
        RITES.replace("K:Kicker:1\n", ""),
        RITES.replace("Kicked.3.1", "Kicked.2.1"),
        RITES.replace("Kicked.0.1", "Kicked.0.0"),
        RITES.replace(
            "Creature.TargetedPlayerCtrl",
            "Creature.TriggeredPlayerCtrl",
        ),
        RITES.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        RITES.replace(
            "MinCharmNum$ Low",
            "CanRepeatModes$ True | MinCharmNum$ Low",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
