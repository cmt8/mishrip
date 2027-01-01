//! D-1191. See docs/rules-notes/d1191-chosen-tap-groups.md.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SHIFT:&str="Name:Test Breakwater
ManaCost:0
Types:Instant
A:SP$ ChooseType | Type$ Card | ValidTypes$ Artifact,Creature,Land | SubAbility$ Tide | SpellDescription$ Text.
SVar:Tide:DB$ TapOrUntapAll | ValidTgts$ Player | ValidCards$ Card.ChosenType | ValidMessage$ group
Oracle:Choose artifact, creature, or land. Tap or untap permanents of the chosen type target player controls.";
const BODY: &str = "Name:Test Iron Fish\nManaCost:0\nTypes:Artifact Creature Fish\nPT:1/1\nK:Shroud\nOracle:Shroud";
const WARD: &str = "Name:Test Tide Screen\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SHIFT, BODY, WARD], &[]),
        1191,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Breakwater");
    sc
}
#[test]
fn resolve_one_direction_for_the_whole_type_and_only_the_targeted_player() {
    for kind in [CardType::Artifact, CardType::Creature, CardType::Land] {
        for tap in [true, false] {
            let mut sc = setup();
            let own = sc.card(A, Battlefield, "Test Iron Fish");
            let bodies = sc.cards(B, Battlefield, &["Test Iron Fish"; 3]);
            let lands = sc.cards(B, Battlefield, &["Island"; 2]);
            for id in [bodies[1], bodies[2], lands[1]] {
                sc.tapped(id);
            }
            sc.counters(bodies[2], CounterKind::STUN, 1);
            let mut s = Script::new(sc.build());
            s.cast("Test Breakwater").target_player(B);
            let spell = s.st.stack[0].id;
            let text = rules_text(s.st.card_def(spell)).join(" ");
            assert!(
                text.contains("artifact, creature or land")
                    && text.contains("of the chosen type target player controls"),
                "{text}"
            );
            s.pass_all();
            assert_eq!(s.who(), A);
            assert_eq!(s.options().len(), 3);
            s.pick("type", |_, o| *o == OptionDesc::CardType { kind });
            assert_eq!(s.who(), A);
            assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
            assert_eq!(s.options().len(), 2);
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut replay] {
                g.pick("direction",|_,o|matches!(o,OptionDesc::Instruction{text,..} if text.starts_with(if tap{"Tap all untapped"}else{"Untap all tapped"})));
                assert_eq!(g.kind(), ChoiceKind::Priority);
                assert!(!g.st.object(own).tapped);
                let land = kind == CardType::Land;
                assert_eq!(g.st.object(bodies[0]).tapped, !land && tap);
                assert_eq!(g.st.object(bodies[1]).tapped, land || tap);
                assert!(g.st.object(bodies[2]).tapped);
                assert_eq!(
                    g.st.object(bodies[2]).counters_of(CounterKind::STUN),
                    u32::from(land || tap)
                );
                assert_eq!(g.st.object(lands[0]).tapped, land && tap);
                assert_eq!(g.st.object(lands[1]).tapped, !land || tap);
            }
            assert_eq!(s.st.state_hash(), replay.st.state_hash());
        }
    }
}
#[test]
fn empty_group_still_offers_both_but_an_illegal_target_stops_both_choices() {
    for shield in [false, true] {
        let mut sc = setup();
        sc.card(B, Hand, "Test Tide Screen");
        let mut s = Script::new(sc.build());
        s.cast("Test Breakwater").target_player(B);
        if shield {
            s.pass().cast("Test Tide Screen").pass_all();
        }
        s.pass_all();
        if !shield {
            s.pick("land", |_, o| {
                *o == OptionDesc::CardType {
                    kind: CardType::Land,
                }
            });
            assert_eq!(s.options().len(), 2);
            s.pick("untap", |_, o| {
                matches!(o, OptionDesc::Instruction { index: 1, .. })
            });
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn reject_malformed_type_and_player_choices() {
    for bad in [
        SHIFT.replace("Card.ChosenType", "Creature"),
        SHIFT.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        SHIFT.replace("ValidTgts$ Player", "ValidTgts$ Player | TargetMax$ 2"),
        SHIFT.replace(
            "Type$ Card | ValidTypes$ Artifact,Creature,Land",
            "Type$ Creature",
        ),
        SHIFT.replace("Artifact,Creature,Land", "Artifact,Instant"),
        SHIFT.replace("ValidMessage$ group", "Defined$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1514. The remembered set includes creatures already tapped.
const RIVER: &str = "Name:Test River Giant\nManaCost:0\nTypes:Creature Giant\nPT:3/4\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ Tide | TriggerDescription$ Text.\n\
SVar:Tide:AB$ TapAll | Cost$ 2 | ValidCards$ Creature.OppCtrl | RememberTapped$ True | SubAbility$ Stun\n\
SVar:Stun:DB$ PutCounter | CounterType$ STUN | CounterNum$ 1 | Defined$ Remembered | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";

#[test]
fn pay_on_entry_to_stun_the_entire_group_including_tapped_creatures() {
    let c = PlayerId(2);
    for pay in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[BODY, RIVER], &[]),
            1514,
        );
        for p in [A, B, c] {
            sc.library(p, "Island", 8);
        }
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, "Test River Giant");
        sc.cards(A, Battlefield, &["Forest"; 2]);
        let own = sc.card(A, Battlefield, "Test Iron Fish");
        let ready = sc.card(B, Battlefield, "Test Iron Fish");
        let resting = sc.card(c, Battlefield, "Test Iron Fish");
        let land = sc.card(c, Battlefield, "Island");
        sc.tapped(resting);
        sc.counters(resting, CounterKind::STUN, 1);
        let mut s = Script::new(sc.build());
        s.cast("Test River Giant").pay().pass_all().pass_all();
        let source = s.find(A, Battlefield, "Test River Giant").unwrap();
        let text = rules_text(s.st.card_def(source)).join(" ").to_lowercase();
        assert!(
            text.contains("stun") && text.contains("tap all") && text.contains("{2}"),
            "{text}"
        );
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::PayUnlessCost));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick("pay", |_, o| {
                *o == if pay {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            })
            .pay();
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.object(ready).tapped, pay);
            assert_eq!(
                g.st.object(ready).counters_of(CounterKind::STUN),
                u32::from(pay)
            );
            assert!(g.st.object(resting).tapped);
            assert_eq!(
                g.st.object(resting).counters_of(CounterKind::STUN),
                1 + u32::from(pay)
            );
            for unaffected in [own, source, land] {
                assert!(!g.st.object(unaffected).tapped);
                assert_eq!(g.st.object(unaffected).counters_of(CounterKind::STUN), 0);
            }
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}

#[test]
fn reject_other_stun_groups_or_memory_operations() {
    for (from, to) in [
        ("RememberTapped$ True", "RememberTapped$ False"),
        ("Defined$ Remembered", "Defined$ Self"),
        ("CounterNum$ 1", "CounterNum$ 2"),
        ("CounterType$ STUN", "CounterType$ P1P1"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("Creature.OppCtrl", "Creature.YouCtrl"),
    ] {
        assert!(
            !forge_test_blockers(&RIVER.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
