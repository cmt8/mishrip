//! D-2251. See docs/rules-notes/d2251-counter-keyword-mode.md.
use card_model::{CounterKind::PlusOne, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Valley Decree";
const SPELL: &str = "Name:Test Valley Decree\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Charm | Choices$ Mark,Clear,Take,Pay | CharmNum$ 2\n\
SVar:Mark:DB$ ChooseCard | SubAbility$ Grow | Choices$ Creature | SpellDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | Defined$ ChosenCard | CounterType$ P1P1 | CounterNum$ 2 | SubAbility$ Gift\n\
SVar:Gift:DB$ Pump | Defined$ ChosenCard | KW$ Lifelink\n\
SVar:Clear:DB$ DestroyAll | ValidCards$ Creature.powerLE2 | SpellDescription$ Text.\n\
SVar:Take:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ChangeNum$ 2 | ChangeType$ Creature.YouOwn | Hidden$ True | SpellDescription$ Text.\n\
SVar:Pay:DB$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ Find | SubAbility$ Lose | SpellDescription$ Text.\n\
SVar:Find:DB$ ChooseCard | Defined$ Player.IsRemembered | Choices$ Creature.greatestPowerControlledByRemembered | Mandatory$ True | Reveal$ True | RememberChosen$ True\n\
SVar:Lose:DB$ SacrificeAll | ValidCards$ Card.IsRemembered | SubAbility$ Reset\n\
SVar:Reset:DB$ Cleanup | ClearRemembered$ True\nOracle:Choose two —\\n• Choose up to one creature.\\n• Text.\\n• Text.\\n• Text.";
const SMALL: &str = "Test Valley Crow";
const LARGE: &str = "Test Valley Bear";
const CROW: &str =
    "Name:Test Valley Crow\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nK:Shroud\nOracle:Shroud";
const BEAR: &str = "Name:Test Valley Bear\nManaCost:2\nTypes:Creature Bear\nPT:3/3\nOracle:";
const LOCK: &str = "Name:Test Valley Rule\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPutCounter | ValidCard$ Creature | Description$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, CROW, BEAR, LOCK], &[]),
        2251,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    sc
}

fn cast(sc: Scenario, pair: [usize; 2]) -> Script {
    let mut s = Script::new(sc.build());
    let spell = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("lifelink until end of turn") && !text.contains("target"),
        "{text}"
    );
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    assert_eq!(s.options().len(), 4);
    assert!(s.decision().validate(&Response::Pick(vec![0, 0])).is_err());
    s.respond(Response::Pick(pair.to_vec())).pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    s
}

fn choose(s: &mut Script, id: ObjectId) {
    s.pick("creature", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn cr_608_2c_choices_on_resolution_recheck_power_in_printed_order_and_the_grant_expires() {
    let mut sc = scene();
    let ours = sc.card(A, Battlefield, SMALL);
    let theirs = sc.card(B, Battlefield, SMALL);
    let mut s = cast(sc, [1, 0]);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        choose(g, theirs);
        assert!(!g.st.still_there(ours));
        assert_eq!(g.st.object(theirs).counters_of(PlusOne), 2);
        assert!(chars(&g.st, theirs).has(Keyword::Lifelink));
        for _ in 0..96 {
            if g.st.turn.active == B && g.st.turn.step == Step::Upkeep {
                break;
            }
            match g.kind() {
                ChoiceKind::Priority => g.pass(),
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                    g.respond(Response::Pick(vec![]))
                }
                other => panic!("{other:?}"),
            };
        }
        assert_eq!(g.st.turn.active, B);
        assert!(!chars(&g.st, theirs).has(Keyword::Lifelink));
        assert_eq!(g.st.object(theirs).counters_of(PlusOne), 2);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn cr_609_3_counters_can_fail_without_losing_the_grant_and_declining_grants_nothing() {
    for pick in [true, false] {
        let mut sc = scene();
        let recipient = sc.card(C, Battlefield, SMALL);
        sc.card(A, Battlefield, "Test Valley Rule");
        sc.cards(A, Graveyard, &[SMALL, LARGE, SMALL, "Forest"]);
        sc.card(B, Graveyard, LARGE);
        let mut s = cast(sc, [0, 2]);
        if pick {
            choose(&mut s, recipient);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.st.object(recipient).counters_of(PlusOne), 0);
        assert_eq!(chars(&s.st, recipient).has(Keyword::Lifelink), pick);
        assert_eq!(s.options().len(), 3);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
        s.respond(Response::Pick(vec![0, 1]));
        assert_eq!(s.st.zones.hands[A.index()].len(), 2);
    }
}

#[test]
fn cr_608_2d_destroyed_creatures_are_available_to_the_later_choice() {
    let mut sc = scene();
    sc.card(A, Battlefield, SMALL);
    sc.card(B, Battlefield, SMALL);
    let mut s = cast(sc, [1, 2]);
    let card = s.find(A, Graveyard, SMALL).unwrap();
    assert_eq!(s.options(), [OptionDesc::Card { card }]);
    choose(&mut s, card);
    assert!(s.find(A, Hand, SMALL).is_some() && s.find(B, Graveyard, SMALL).is_some());
}

#[test]
fn cr_101_4_each_opponent_chooses_among_their_own_current_maxima_before_any_sacrifice() {
    for first in [0, 1, 2] {
        let mut sc = scene();
        let small = sc.card(B, Battlefield, SMALL);
        let large = sc.card(B, Battlefield, LARGE);
        let tied = sc.card(C, Battlefield, LARGE);
        let other = sc.card(C, Battlefield, LARGE);
        sc.card(A, Graveyard, LARGE);
        let mut s = cast(sc, [first, 3]);
        if first == 0 {
            choose(&mut s, small);
        }
        if first == 2 {
            s.respond(Response::Pick(vec![]));
        }
        let cost = if first == 0 { small } else { large };
        assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
        assert_eq!(s.options(), [OptionDesc::Card { card: cost }]);
        choose(&mut s, cost);
        assert!(s.st.still_there(cost));
        assert_eq!((s.who(), s.options().len()), (C, 2));
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            choose(g, tied);
            assert!(!g.st.still_there(cost) && !g.st.still_there(tied));
            assert!(g.st.still_there(other));
            assert_eq!(g.kind(), ChoiceKind::Priority);
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}

#[test]
fn no_targets_are_needed_even_with_no_eligible_objects() {
    for pair in [[0, 1], [2, 3]] {
        let s = cast(scene(), pair);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn reject_unrelated_or_mandatory_recipients_and_misaligned_choices() {
    for (from, to) in [
        (
            "Choices$ Creature |",
            "Choices$ Creature | Mandatory$ True |",
        ),
        ("Defined$ ChosenCard | KW", "Defined$ Targeted | KW"),
        (
            "Defined$ ChosenCard | CounterType",
            "Defined$ Remembered | CounterType",
        ),
        ("CounterNum$ 2", "CounterNum$ 0"),
        ("up to one creature", "one creature"),
        ("Mandatory$ True", "Mandatory$ False"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        let bad = SPELL.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
