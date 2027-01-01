//! D-976. See docs/rules-notes/d976-command-cast.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Test Cloud Diver";
const LEADER: &str = "Test Crag Guide";
const OTHER: &str = "Test Meadow Guide";
const MODAL: &str = "Test Morning Guide";
const DIVER: &str = "Name:Test Cloud Diver\nManaCost:3\nTypes:Creature Bird\nPT:2/2\n\
 T:Mode$ DamageDone | ValidTarget$ Player | ValidSource$ Card.Self | CombatDamage$ True | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Invite | TriggerDescription$ Text.\n\
 SVar:Invite:DB$ Play | ValidZone$ Command | Valid$ Card.IsCommander+YouOwn | Optional$ True | WithoutManaCost$ True\nOracle:Text.";
const CRAG: &str =
    "Name:Test Crag Guide\nManaCost:6 R R\nTypes:Legendary Creature Human\nPT:4/4\nOracle:";
const MEADOW: &str =
    "Name:Test Meadow Guide\nManaCost:5 G\nTypes:Legendary Creature Elf\nPT:4/3\nOracle:";
const MORNING: &str = "Name:Test Morning Guide\nManaCost:4 W\nTypes:Legendary Creature Fox\nPT:3/2\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\n\
 Name:Test Morning Gift\nManaCost:4 W\nTypes:Sorcery\nA:SP$ GainLife | Cost$ 4 W Discard<1/Card> | LifeAmount$ 3\nOracle:As an additional cost to cast this spell, discard a card.\\nGain 3 life.";
const SHORE: &str = "Name:Test Shore Guide\nManaCost:3 U\nTypes:Legendary Creature Fish\nPT:3/3\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Shore\nManaCost:no cost\nTypes:Land\nOracle:";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DIVER, CRAG, MEADOW, MORNING, SHORE], &[]),
        976,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Battlefield, HOST);
    sc
}
fn damage(mut s: Script) -> Script {
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, HOST).unwrap())).join(" ");
    assert!(
        text.contains(
            "you may cast your commander from the command zone without paying its mana cost"
        ) && !text.contains("may you"),
        "{text}"
    );
    for _ in 0..22 {
        if !s.st.stack.is_empty() {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![0]));
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    s
}
#[test]
fn cr_603_5_and_903_8_either_owned_commander_or_neither() {
    let mut sc = scene();
    let one = sc.commander(A, Command, LEADER);
    let two = sc.commander(A, Command, OTHER);
    sc.commander(B, Command, LEADER);
    sc.card(A, Command, LEADER);
    let mut s = damage(Script::new(sc.build()));
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 2);
    for card in [one, two] {
        assert!(s.has(|_, o| *o == OptionDesc::Card { card }));
    }
    let mut yes = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.respond(Response::Pick(Vec::new()));
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.command.len(), 4);
    assert!(!s.can_cast(OTHER));
    yes.pick("cast one", |_, o| *o == OptionDesc::Card { card: two });
    assert_eq!(yes.st.stack.len(), 1);
    assert_eq!(yes.kind(), ChoiceKind::Priority);
    assert_eq!(yes.st.zones.command.len(), 3);
    yes.pass_all();
    assert!(yes.find(A, Battlefield, OTHER).is_some());
}
#[test]
fn cr_118_9d_and_702_124d_apply_and_increment_independent_taxes() {
    for lands in [1, 2] {
        let mut sc = scene();
        let leader = sc.commander(A, Command, LEADER);
        let other = sc.commander(A, Command, OTHER);
        sc.cards(A, Battlefield, &vec!["Island"; lands]);
        let mut st = sc.build();
        let ci = st.object(leader).card_instance;
        let partner = st.object(other).card_instance;
        st.players[0].commander_casts.insert(ci, 1);
        let mut s = damage(Script::new(st));
        assert!(s.has(|_, o| *o == OptionDesc::Card { card: other }));
        assert_eq!(
            s.has(|_, o| *o == OptionDesc::Card { card: leader }),
            lands == 2
        );
        if lands == 2 {
            s.pick("cast with tax", |_, o| {
                *o == OptionDesc::Card { card: leader }
            });
            assert_eq!(s.kind(), ChoiceKind::PayMana);
            s.pay();
            assert!(s.events.iter().any(|e| matches!(
                e,
                Event::SpellCast {
                    player: A,
                    face: 0,
                    tax: 2,
                    ..
                }
            )));
            assert_eq!(s.st.player(A).commander_casts.get(&ci), Some(&2));
            assert_eq!(s.st.player(A).commander_casts.get(&partner), None);
            s.pass_all();
            assert!(s.find(A, Battlefield, LEADER).is_some());
        }
    }
}
#[test]
fn cr_608_2g_check_additional_costs_and_spell_faces_but_never_play_a_land() {
    for discard in [false, true] {
        let mut sc = scene();
        let other = sc.commander(A, Command, "Test Shore Guide");
        let card = sc.commander(A, Command, MODAL);
        if discard {
            sc.card(A, Hand, "Forest");
        }
        let mut s = damage(Script::new(sc.build()));
        assert_eq!(s.options().len(), 2 + usize::from(discard));
        assert!(s.has(|_, o| *o == OptionDesc::Card { card: other }));
        assert!(s.has(|_, o| *o == OptionDesc::Card { card }));
        assert_eq!(
            s.has(|_, o| *o == OptionDesc::CastFace { card, face: 1 }),
            discard
        );
        assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLandFace { .. })));
        if discard {
            s.pick("back face", |_, o| {
                *o == OptionDesc::CastFace { card, face: 1 }
            });
            s.pay().respond(Response::Pick(vec![0]));
            assert!(s.events.iter().any(|e| matches!(
                e,
                Event::SpellCast {
                    player: A,
                    face: 1,
                    tax: 0,
                    ..
                }
            )));
            assert!(s.find(A, Graveyard, "Forest").is_some());
        }
    }
    let mut sc = scene();
    sc.commander(A, Hand, LEADER);
    sc.commander(B, Command, OTHER);
    let s = damage(Script::new(sc.build()));
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn reject_other_permissions_and_compulsory_or_compound_casts() {
    for (old, new) in [
        ("IsCommander+YouOwn", "IsCommander"),
        ("IsCommander+YouOwn", "IsCommander+OppOwn"),
        ("IsCommander+YouOwn", "YouOwn"),
        ("WithoutManaCost$ True", "WithoutManaCost$ False"),
        ("Optional$ True", "Optional$ False"),
        ("Optional$ True", "Optional$ True | Amount$ All"),
    ] {
        let bad = DIVER.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
