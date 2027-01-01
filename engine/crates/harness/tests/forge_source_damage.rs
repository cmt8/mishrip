//! D-830. CR 120.4, 614.1a, 616.1, 608.2h. Invented scripts.
use card_model::{Color, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Stone Giant\nManaCost:1 R\nTypes:Creature Giant\nPT:3/4\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | DamageAmount$ LTP | ValidSource$ Card.RedSource+YouCtrl | IsCombat$ False | ValidTarget$ Opponent | ReplaceWith$ Raise | Description$ Text.\n\
SVar:Raise:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ P\nSVar:P:Count$CardPower\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Back | TriggerDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Defined$ TriggeredCard | Origin$ Graveyard | Destination$ Battlefield | Transformed$ True | Tapped$ True\nAlternateMode:DoubleFaced\nOracle:If a red source you control would deal less noncombat damage to an opponent than this creature's power, that source deals damage equal to this creature's power instead.\\nWhen this creature dies, return it to the battlefield tapped and transformed under its owner's control.\n\nALTERNATE\n\n\
Name:Test Ember Field\nManaCost:no cost\nTypes:Land\n\
A:AB$ SetState | Cost$ 0 | CheckSVar$ M | SVarCompare$ GE4 | Defined$ Self | Mode$ Transform | SorcerySpeed$ True | SpellDescription$ Text.\n\
SVar:M:Count$NonCombatDamageThisTurn Card.Red+YouCtrl Any\nOracle:Transform this land. Activate only if red sources you controlled dealt 4 or more noncombat damage this turn and only as a sorcery.";
const FUSE: &str = "Name:Test Fuse\nManaCost:R G\nTypes:Creature Elemental\nPT:1/4\n\
A:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Reflection\nManaCost:3\nTypes:Enchantment\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N\nSVar:N:ReplaceCount$DamageAmount/Twice\nOracle:Text.";
const PING: &str = "Name:Test Hot Coal\nManaCost:R\nTypes:Instant\n\
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Fracture\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Frost\nManaCost:0\nTypes:Instant\n\
A:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene(ping: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WATCH, FUSE, DOUBLE, BREAK, WARD, ping], &[]),
        830,
    );
    for p in [A, B] {
        sc.library(p, "Mountain", 10);
        sc.cards(p, Battlefield, &["Mountain"; 4]);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_614_1a_compare_to_current_power_and_preserve_the_actual_damage_source() {
    for (power, dealt) in [(0u32, 2), (2, 2), (3, 3), (5, 5)] {
        let mut sc = scene(PING);
        let giant = sc.card(A, Battlefield, "Test Stone Giant");
        if power != 3 {
            let counter = if power < 3 {
                CounterKind::MinusOne
            } else {
                CounterKind::PlusOne
            };
            sc.counters(giant, counter, power.abs_diff(3u32));
        }
        let fuse = sc.card(A, Battlefield, "Test Fuse");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(giant)).join(" ");
        assert!(
            text.contains("noncombat damage less than")
                && text.contains("it deals damage equal to"),
            "{text}"
        );
        s.activate("Test Fuse").target_player(B).pay().pass_all();
        assert!(s.events.iter().any(|e| {
            matches!(e, Event::DamageDealt { source, amount, .. } if *source == fuse && *amount == dealt)
        }));
        assert_eq!(s.st.player(B).damage_received_this_turn, dealt);
        let view = player_view(&s.st, B);
        for color in [Color::Red, Color::Green] {
            assert_eq!(view.players[0].noncombat_damage_by_color[&color], dealt);
        }
        assert!(view.players[1].noncombat_damage_by_color.is_empty());
    }
}
#[test]
fn cr_616_1_the_recipient_chooses_and_the_second_comparison_uses_modified_damage() {
    let mut sc = scene(PING);
    let giant = sc.card(A, Battlefield, "Test Stone Giant");
    let double = sc.card(A, Battlefield, "Test Reflection");
    sc.card(A, Hand, "Test Hot Coal");
    let mut s = Script::new(sc.build());
    s.cast("Test Hot Coal").target_player(B).pay().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, B));
    let saved = save_json(&s.st);
    for (first, total) in [(giant, 6), (double, 4)] {
        let mut replay = Script::new(load_json(&saved).unwrap());
        replay.pick(
            "first",
            |_, o| matches!(o, OptionDesc::Replacement { source, .. } if *source == first),
        );
        assert_eq!(replay.st.player(B).damage_received_this_turn, total);
        assert_eq!(
            replay.st.player(A).noncombat_damage_by_color[&Color::Red],
            total
        );
    }
}
#[test]
fn cr_614_1a_equal_damage_offers_no_replacement_choice() {
    let mut sc = scene(PING);
    let giant = sc.card(A, Battlefield, "Test Stone Giant");
    sc.counters(giant, CounterKind::MinusOne, 1);
    sc.card(A, Battlefield, "Test Reflection");
    sc.card(A, Hand, "Test Hot Coal");
    let mut s = Script::new(sc.build());
    s.cast("Test Hot Coal").target_player(B).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(B).damage_received_this_turn, 4);
}
#[test]
fn cr_120_4_combat_damage_neither_increases_nor_counts() {
    let mut sc = scene(PING);
    let giant = sc.card(A, Battlefield, "Test Stone Giant");
    sc.tapped(giant);
    sc.card(A, Battlefield, "Test Fuse");
    let mut s = Script::new(sc.build());
    for _ in 0..30 {
        if s.st.turn.step == Step::EndOfCombat {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(s.st.player(B).damage_received_this_turn, 1);
    assert!(s.st.player(A).noncombat_damage_by_color.is_empty());
}
#[test]
fn cr_120_4_only_qualified_sources_and_opponents() {
    for (controller, recipient, mana) in [(A, A, "R"), (A, B, "0"), (B, B, "R")] {
        let mut sc = scene(&PING.replace("ManaCost:R", &format!("ManaCost:{mana}")));
        sc.card(A, Battlefield, "Test Stone Giant");
        sc.card(controller, Hand, "Test Hot Coal");
        let mut s = Script::new(sc.build());
        if controller == B {
            s.pass();
        }
        s.cast("Test Hot Coal")
            .target_player(recipient)
            .pay()
            .pass_all();
        assert_eq!(s.st.player(recipient).damage_received_this_turn, 2);
        assert_eq!(
            s.st.player(controller)
                .noncombat_damage_by_color
                .contains_key(&Color::Red),
            mana == "R"
        );
    }
}
#[test]
fn cr_615_6_only_actual_damage_counts_including_damage_to_permanents_before_entry() {
    for prevent in [true, false] {
        let mut sc = scene(PING);
        sc.card(A, Battlefield, "Test Stone Giant");
        sc.card(B, Battlefield, "Test Fuse");
        sc.cards(
            A,
            Hand,
            &[
                "Test Hot Coal",
                "Test Hot Coal",
                "Test Fracture",
                "Test Frost",
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Hot Coal").target("Test Fuse").pay().pass_all();
        s.cast("Test Fracture")
            .target("Test Stone Giant")
            .pass_all()
            .pass_all();
        let id = s.find(A, Battlefield, "Test Ember Field").unwrap();
        assert_eq!(chars(&s.st, id).name, "Test Ember Field");
        let can_flip = |s: &Script| {
            s.has(|_, o| matches!(o, OptionDesc::ActivateAbility{source,..} if *source==id))
        };
        assert!(!can_flip(&s));
        if prevent {
            s.cast("Test Frost").target_player(B).pass_all();
        }
        s.cast("Test Hot Coal").target_player(B).pay().pass_all();
        assert_eq!(can_flip(&s), !prevent);
        if !prevent {
            s.activate("Test Ember Field").pay().pass_all();
            assert_eq!(chars(&s.st, id).name, "Test Stone Giant");
        }
        while s.st.turn.active == A {
            s.pass_all();
        }
        assert!(s.st.player(A).noncombat_damage_by_color.is_empty());
    }
}
#[test]
fn reject_mismatched_amounts_and_unsupported_count_filters() {
    for bad in [
        WATCH.replace("LTP", "LEP"),
        WATCH.replace("LTP", "LTX"),
        WATCH.replace("Count$CardPower", "Count$CardToughness"),
        WATCH.replace("YouCtrl Any", "YouCtrl Player"),
        WATCH.replace("YouCtrl Any", "OppCtrl Any"),
        WATCH.replace("Red+YouCtrl", "Blue+Red+YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
