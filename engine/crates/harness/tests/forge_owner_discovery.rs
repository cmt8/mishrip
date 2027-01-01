//! D-1754. See docs/rules-notes/d1754-owner-discovery.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sail Away";
const SAIL:&str="Name:Test Sail Away
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Creature.cmcGE1,Artifact.cmcGE1 | Origin$ Battlefield | Destination$ Library | Shuffle$ True | SubAbility$ Dive | SpellDescription$ Text.
SVar:Dive:DB$ Discover | Num$ Depth | Defined$ TargetedOwner
SVar:Depth:Targeted$CardManaCost
Oracle:Text.";
const TAKE: &str = "Name:Test Steal\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CAPTAIN: &str =
    "Name:Test Skipper\nManaCost:X 2\nTypes:Legendary Creature Otter\nPT:1/3\nOracle:";
const BIRD: &str = "Name:Test Tern\nManaCost:3\nTypes:Creature Bird\nPT:1/3\nOracle:";
const FREE: &str = "Name:Test Moth\nManaCost:0\nTypes:Creature Insect\nPT:1/1\nOracle:";
const ADVENTURE: &str = "Name:Test Cabin Rat\nManaCost:2\nTypes:Creature Rat\nPT:1/1\nAlternateMode:Adventure\nOracle:\n\nALTERNATE\n\nName:Test Rodent Rush\nManaCost:3\nTypes:Sorcery Adventure\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SHAPE:&str="Name:Test Mirage
ManaCost:0
Types:Instant
A:SP$ Clone | Defined$ Targeted | ValidTgts$ Creature.YouCtrl | CloneTarget$ Valid Creature.NotDefinedTargeted | Duration$ UntilEndOfTurn | NonLegendary$ True | SpellDescription$ Text.
Oracle:Each other creature becomes a copy of target creature you control until end of turn, except it isn't legendary.";
const MAKE: &str = "Name:Test Hatch\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SAIL, TAKE, CAPTAIN, BIRD, FREE, ADVENTURE, SHAPE, MAKE],
            &[],
        ),
        1754,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.library(A, "Forest", 5);
    sc
}
#[test]
fn stolen_commander_owner_shuffles_then_discovers_with_the_original_face_limit() {
    for cast in [false, true] {
        let mut sc = scene();
        let boat = sc.commander(B, Battlefield, "Test Skipper");
        sc.card(A, Hand, "Test Steal");
        sc.card(B, Library, "Test Cabin Rat");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            words.contains("owner discovers") && words.contains("mana value"),
            "{words}"
        );
        s.cast("Test Steal").target_object(boat).pass_all();
        assert_eq!(chars(&s.st, boat).controller, A);
        s.cast(NAME).target_object(boat).pass_all();
        assert_eq!(s.who(), B);
        s.pick("command", |_, o| *o == OptionDesc::Accept);
        assert!(s.find(B, Command, "Test Skipper").is_some());
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
        assert_eq!(s.who(), B);
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.options().len(), 1);
        assert_eq!(s.st.zones.list(Library, A).len(), 5);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(if cast { vec![0] } else { vec![] }));
            if cast {
                assert_eq!(g.st.stack[0].controller, B);
                g.pass_all();
            }
            assert!(
                g.find(B, if cast { Battlefield } else { Hand }, "Test Cabin Rat")
                    .is_some()
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::Discovered {
                    player: B,
                    amount: 2
                }
            )),
            1
        );
    }
}
#[test]
fn use_changed_battlefield_value_and_skip_the_whole_spell_if_it_falls_below_one() {
    for model in ["Test Moth", "Test Tern"] {
        let mut sc = scene();
        let target = sc.card(B, Battlefield, "Test Skipper");
        let other = sc.card(A, Battlefield, model);
        sc.card(A, Hand, "Test Mirage");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        if model == "Test Moth" {
            assert!(!s.has(|_,o|matches!(o,OptionDesc::Target{target:engine_core::stack::Target::Object(id)} if *id==other)));
        }
        s.target_object(target)
            .cast("Test Mirage")
            .target_object(other)
            .pass_all()
            .pass_all();
        if model == "Test Moth" {
            assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
            assert_eq!(
                s.count(|e| matches!(e, Event::Shuffled { .. } | Event::Discovered { .. })),
                0
            );
            assert!(s.st.still_there(target));
        } else {
            // The physical card has mana value two, but the copy had three.
            assert_eq!(s.who(), B);
            assert!(s.find(B, Exile, "Test Skipper").is_some());
            s.respond(Response::Pick(vec![]));
            assert_eq!(
                s.count(|e| matches!(
                    e,
                    Event::Discovered {
                        player: B,
                        amount: 3
                    }
                )),
                1
            );
            assert!(s.find(B, Hand, "Test Skipper").is_some());
        }
    }
}
#[test]
fn shuffled_token_copy_is_not_a_discoverable_card() {
    let mut sc = scene();
    let tern = sc.card(B, Battlefield, "Test Tern");
    sc.card(A, Hand, "Test Hatch");
    let mut s = Script::new(sc.build());
    s.cast("Test Hatch").target_object(tern).pass_all();
    let token = *s.st.zones.battlefield.last().unwrap();
    assert!(s.st.object(token).is_token);
    s.cast(NAME).target_object(token).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.list(Library, A).len(), 5);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Discovered {
                player: A,
                amount: 3
            }
        )),
        1
    );
    assert!(!s.st.objects.values().any(|o| o.is_token));
}
#[test]
fn reject_other_players_limits_or_a_missing_shuffle() {
    for bad in [
        SAIL.replace("TargetedOwner", "TargetedController"),
        SAIL.replace("Targeted$CardManaCost", "Targeted$CardPower"),
        SAIL.replace("Shuffle$ True | ", ""),
        SAIL.replace("Destination$ Library", "Destination$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_owner_can_decline_the_replacement_even_under_another_players_control() {
    let mut sc = scene();
    let boat = sc.commander(B, Battlefield, "Test Skipper");
    sc.card(A, Hand, "Test Steal");
    let mut s = Script::new(sc.build());
    s.cast("Test Steal").target_object(boat).pass_all();
    s.cast(NAME).target_object(boat).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::CommanderToCommandZone, B));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("shuffle", |_, o| *o == OptionDesc::Decline);
        assert_eq!(g.who(), B);
        assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert!(g.find(B, Exile, "Test Skipper").is_some());
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
