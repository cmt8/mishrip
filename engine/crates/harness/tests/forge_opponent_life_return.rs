//! D-1116. The target pays for a card identified by an event.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const GATE:&str="Name:Test Orchard Gate
ManaCost:1 B
Types:Creature Spirit
PT:2/4
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.YouOwn+Other | TriggerZones$ Battlefield | Execute$ Recover | TriggerDescription$ Text.
SVar:Recover:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Hand | UnlessCost$ PayLife<4> | UnlessPayer$ Targeted | ValidTgts$ Opponent | IsCurse$ True | Hidden$ True | DefinedPlayer$ You
Oracle:Text.";
const BAT: &str = "Name:Test Orchard Bat\nManaCost:1\nTypes:Creature Bat\nPT:1/1\nOracle:Text.";
const KILL: &str = "Name:Test Orchard Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Orchard Net\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Orchard Shift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const SAFE: &str = "Name:Test Orchard Mist\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const SPAWN: &str = "Name:Test Orchard Nest\nManaCost:0\nTypes:Sorcery\nA:SP$ Token | TokenScript$ test_orchard_bat | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str =
    "Name:Test Orchard Token\nManaCost:no cost\nTypes:Creature Bat\nPT:1/1\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[GATE, BAT, KILL, TAKE, EXILE, SAFE, SPAWN],
            &[("test_orchard_bat", TOKEN)],
        ),
        1116,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Orchard Gate");
    sc.cards(
        A,
        Hand,
        &[
            "Test Orchard Storm",
            "Test Orchard Shift",
            "Test Orchard Net",
            "Test Orchard Nest",
        ],
    );
    sc.cards(B, Hand, &["Test Orchard Mist", "Test Orchard Net"]);
    sc
}
#[test]
fn a_stolen_creature_triggers_for_its_owner_and_any_legal_opponent_may_be_chosen() {
    for pay in [true, false] {
        let mut sc = scene();
        let bat = sc.card(A, Battlefield, "Test Orchard Bat");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, "Test Orchard Gate").unwrap()))
            .join(" ");
        assert!(
            text.contains("unless target opponent pays 4 life"),
            "{text}"
        );
        s.pass()
            .cast("Test Orchard Net")
            .target_object(bat)
            .pass_all();
        s.cast("Test Orchard Storm").target_object(bat).pass_all();
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), 2);
        assert!(!s.has(|_, o| matches!(
            o,
            OptionDesc::Target {
                target: Target::Player(A)
            }
        )));
        s.target_player(C).pass_all();
        assert_eq!(s.who(), C);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.pick("pay life", |_, o| {
                *o == if pay {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            })
            .pay();
            assert_eq!(game.st.player(C).life, if pay { 36 } else { 40 });
            assert_eq!(game.st.player(B).life, 40);
            assert!(
                game.find(A, if pay { Graveyard } else { Hand }, "Test Orchard Bat")
                    .is_some()
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_token_or_removed_card_never_returns_but_the_target_can_pay() {
    for token in [true, false] {
        let mut sc = scene();
        if !token {
            sc.card(A, Battlefield, "Test Orchard Bat");
        }
        let mut s = Script::new(sc.build());
        if token {
            s.cast("Test Orchard Nest").pass_all();
        }
        let name = if token {
            "Test Orchard Token"
        } else {
            "Test Orchard Bat"
        };
        s.cast("Test Orchard Storm")
            .target(name)
            .pass_all()
            .target_player(B);
        if !token {
            let card = s.find(A, Graveyard, name).unwrap();
            s.cast("Test Orchard Shift").target_object(card).pass_all();
        }
        s.pass_all();
        assert_eq!(s.who(), B);
        s.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
        assert_eq!(s.st.player(B).life, 36);
        assert!(s.find(A, Hand, name).is_none());
    }
}
#[test]
fn the_opponent_can_pay_exactly_their_remaining_life() {
    let mut sc = scene();
    sc.life(B, 4);
    let bat = sc.card(A, Battlefield, "Test Orchard Bat");
    let mut s = Script::new(sc.build());
    s.cast("Test Orchard Storm")
        .target_object(bat)
        .pass_all()
        .target_player(B)
        .pass_all()
        .pick("pay", |_, o| *o == OptionDesc::Accept)
        .pay();
    assert!(!s.st.in_game(B));
    assert!(s.find(A, Graveyard, "Test Orchard Bat").is_some());
}
#[test]
fn losing_the_target_and_being_unable_to_pay_have_different_results() {
    for illegal in [true, false] {
        let mut sc = scene();
        let bat = sc.card(A, Battlefield, "Test Orchard Bat");
        sc.life(B, 3);
        let mut s = Script::new(sc.build());
        s.cast("Test Orchard Storm")
            .target_object(bat)
            .pass_all()
            .target_player(B);
        if illegal {
            s.pass().cast("Test Orchard Mist").pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(B).life, 3);
        assert!(
            s.find(
                A,
                if illegal { Graveyard } else { Hand },
                "Test Orchard Bat"
            )
            .is_some()
        );
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn own_death_borrowed_creature_and_no_legal_opponents_do_not_return_a_card() {
    for mode in 0..3 {
        let mut sc = scene();
        let name = if mode == 0 {
            "Test Orchard Gate"
        } else {
            "Test Orchard Bat"
        };
        if mode == 1 {
            sc.card(B, Battlefield, name);
        }
        if mode == 2 {
            sc.card(A, Battlefield, name);
            for p in [B, C] {
                sc.card(p, Battlefield, "Test Orchard Mist");
            }
        }
        let mut s = Script::new(sc.build());
        if mode == 1 {
            s.cast("Test Orchard Net").target(name).pass_all();
        }
        s.cast("Test Orchard Storm").target(name).pass_all();
        assert!(s.st.stack.is_empty());
        assert!(
            s.find(if mode == 1 { B } else { A }, Graveyard, name)
                .is_some()
        );
    }
}
#[test]
fn incompatible_target_or_payment_fields_remain_blocked() {
    for (old, new) in [
        ("Targeted", "You"),
        ("Opponent", "Player"),
        ("PayLife<4>", "PayLife<X>"),
        ("Hidden$ True", "Hidden$ False"),
        ("YouOwn", "YouCtrl"),
        (
            "DefinedPlayer$ You",
            "DefinedPlayer$ You | UnlessSwitched$ True",
        ),
    ] {
        assert!(
            !forge_test_blockers(&GATE.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
