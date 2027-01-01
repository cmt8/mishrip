//! D-2586. The sacrificed permanent supplies the modifier. The cards
//! that reached a graveyard supply a single public pool.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Midnight Bargain";
const SPELL: &str = "Name:Test Midnight Bargain\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Sacrifice | Defined$ Player | SacValid$ Creature.!token | SubAbility$ Toss | RememberSacrificed$ True | SacMessage$ nontoken creature | SpellDescription$ Text.\n\
SVar:Toss:DB$ RollDice | Modifier$ Last | Sides$ 20 | ResultSubAbilities$ 1-14:Take,Else:Pair\n\
SVar:Last:RememberedLKI$Valid Card.YouCtrl$CardToughness\n\
SVar:Take:DB$ ChangeZone | ChangeType$ Creature.IsRemembered | ChangeNum$ 1 | Mandatory$ True | Origin$ Graveyard | Destination$ Battlefield | Hidden$ True | GainControl$ True | SubAbility$ End\n\
SVar:Pair:DB$ ChangeZone | ChangeType$ Creature.IsRemembered | ChangeNum$ 2 | Origin$ Graveyard | Destination$ Battlefield | Hidden$ True | GainControl$ True | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Each player sacrifices a nontoken creature. Roll a d20. Return up to two creature cards put into graveyards this way to the battlefield under your control.";
const FOX: &str = "Name:Test Grave Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:";
const HARE: &str = "Name:Test Grave Hare\nManaCost:2\nTypes:Creature Rabbit\nPT:1/9\nOracle:";
const RELIC: &str = "Name:Test Lantern\nManaCost:0\nTypes:Artifact\nA:AB$ Animate | Cost$ 0 | Defined$ Self | Types$ Creature | Power$ 1 | Toughness$ 14 | SpellDescription$ Text.\nOracle:Text.";
const SPIRIT: &str = "Name:Test Departing Spirit\nManaCost:2\nTypes:Creature Spirit\nPT:1/14\n\
R:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Banish | Description$ Text.\n\
SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";

fn setup(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, FOX, HARE, SPIRIT, RELIC], &[]),
        seed,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn index(s: &Script, card: ObjectId) -> usize {
    s.options()
        .iter()
        .position(|o| o == &OptionDesc::Card { card })
        .unwrap_or_else(|| panic!("missing {card:?} in {:?}", s.options()))
}
fn sacrifice(s: &mut Script, p: PlayerId, card: ObjectId) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, p));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
    s.respond(Response::Pick(vec![index(s, card)]));
}
fn roll(s: &Script, bonus: i64) -> u32 {
    let results = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::DiceRolled {
                player: A,
                sides: 20,
                natural,
                modifier,
            } => {
                assert_eq!(*modifier, bonus);
                assert_eq!(natural.len(), 1);
                Some(natural[0] + bonus as u32)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(results.len(), 1);
    results[0]
}
#[test]
fn all_choices_precede_the_roll_and_only_your_last_toughness_counts() {
    let mut sc = setup(2586);
    let mine = sc.card(C, Battlefield, "Test Grave Fox");
    sc.st.objects.get_mut(&mine).unwrap().controller = A;
    sc.counters(mine, CounterKind::PlusOne, 12);
    let token = sc.card(A, Battlefield, "Test Grave Hare");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    let other = sc.commander(B, Battlefield, "Test Grave Hare");
    let last = sc.card(C, Battlefield, "Test Grave Fox");
    let earlier = sc.card(B, Graveyard, "Test Grave Fox");
    let mut s = Script::new(sc.build());
    let desc = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    for phrase in [
        "nontoken creature",
        "toughness of the creature you sacrificed",
        "15+",
        "up to two creature cards",
        "under your control",
    ] {
        assert!(desc.contains(phrase), "{desc}");
    }
    s.cast(NAME).pass_all();
    assert!(!s.options().contains(&OptionDesc::Card { card: token }));
    sacrifice(&mut s, A, mine);
    sacrifice(&mut s, B, other);
    assert!(s.st.still_there(mine) && s.st.still_there(other));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        sacrifice(g, C, last);
        g.keep_graveyard_order();
        assert_eq!((g.kind(), g.who()), (ChoiceKind::ChooseCards, A));
        assert_eq!(g.decision().prim, Primitive::PickN { min: 0, max: 2 });
        assert_eq!(g.options().len(), 3);
        assert!(!g.options().contains(&OptionDesc::Card { card: earlier }));
        let commander = g.find(B, Graveyard, "Test Grave Hare").unwrap();
        let fox = g.find(C, Graveyard, "Test Grave Fox").unwrap();
        g.respond(Response::Pick(vec![index(g, commander), index(g, fox)]));
        let returned = g.find(B, Battlefield, "Test Grave Hare").unwrap();
        assert_eq!(chars(&g.st, returned).controller, A);
        assert_eq!(g.st.zones.list(Graveyard, C).len(), 1);
        assert!(g.st.still_there(token) && g.st.still_there(earlier));
        assert!(g.st.stack.is_empty());
    }
    assert!(roll(&s, 14) >= 15);
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn redirected_sacrifice_adds_toughness_but_is_not_a_return_candidate() {
    let mut sc = setup(729);
    let own = sc.card(A, Battlefield, "Test Departing Spirit");
    let other = sc.card(B, Battlefield, "Test Grave Fox");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    sacrifice(&mut s, A, own);
    sacrifice(&mut s, B, other);
    assert!(roll(&s, 14) >= 15);
    assert!(s.find(A, Exile, "Test Departing Spirit").is_some());
    assert_eq!(s.options().len(), 1);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.respond(Response::Pick(vec![]));
    assert!(s.find(B, Graveyard, "Test Grave Fox").is_some());
    saved.respond(Response::Pick(vec![0]));
    let fox = saved.find(B, Battlefield, "Test Grave Fox").unwrap();
    assert_eq!(chars(&saved.st, fox).controller, A);
}

#[test]
fn no_own_creature_still_rolls_with_zero_and_requires_one_on_the_low_row() {
    let mut seen = [false; 2];
    for seed in 1..=150 {
        let mut sc = setup(seed);
        let b = sc.card(B, Battlefield, "Test Grave Fox");
        let c = sc.card(C, Battlefield, "Test Grave Hare");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        sacrifice(&mut s, B, b);
        sacrifice(&mut s, C, c);
        let n = roll(&s, 0);
        if n == 14 || n == 15 {
            seen[(n - 14) as usize] = true;
        }
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
        let (min, max) = if n < 15 { (1, 1) } else { (0, 2) };
        assert_eq!(s.decision().prim, Primitive::PickN { min, max });
        s.respond(Response::Pick(vec![0]));
        assert!(s.st.stack.is_empty());
        if seen == [true, true] {
            break;
        }
    }
    assert_eq!(seen, [true, true]);
}
#[test]
fn empty_group_still_rolls_and_does_not_take_a_preexisting_card() {
    let mut sc = setup(22);
    let decoy = sc.card(B, Graveyard, "Test Grave Fox");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    roll(&s, 0);
    assert!(s.st.still_there(decoy) && s.st.stack.is_empty());
}
#[test]
fn reject_unrelated_amounts_restrictions_and_broken_cleanup() {
    assert!(forge_test_blockers(SPELL).is_empty());
    for (from, to) in [
        ("Card.YouCtrl", "Card.OppCtrl"),
        ("CardToughness", "CardPower"),
        ("Creature.!token", "Creature"),
        ("1-14:", "2-14:"),
        ("ChangeNum$ 2", "ChangeNum$ 2 | Mandatory$ True"),
        ("ChangeNum$ 2", "ChangeNum$ 2 | ChangeNum$ 1"),
        ("Creature.IsRemembered", "Creature"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("GainControl$ True", "GainControl$ False"),
        ("Sides$ 20", "Sides$ 20 | Amount$ 2"),
    ] {
        let bad = SPELL.replacen(from, to, 1);
        assert_ne!(bad, SPELL);
        assert!(!forge_test_blockers(&bad).is_empty(), "{from}");
    }
}

#[test]
fn an_animated_artifact_supplies_the_modifier_but_is_not_a_creature_card() {
    let mut sc = setup(861);
    let own = sc.card(A, Battlefield, "Test Lantern");
    let other = sc.card(B, Battlefield, "Test Grave Hare");
    let mut s = Script::new(sc.build());
    s.activate("Test Lantern").pass_all();
    s.cast(NAME).pass_all();
    sacrifice(&mut s, A, own);
    sacrifice(&mut s, B, other);
    assert!(roll(&s, 14) >= 15);
    assert!(s.find(A, Graveyard, "Test Lantern").is_some());
    let hare = s.find(B, Graveyard, "Test Grave Hare").unwrap();
    assert_eq!(s.options(), [OptionDesc::Card { card: hare }]);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(
        chars(&s.st, s.find(B, Battlefield, "Test Grave Hare").unwrap()).controller,
        A
    );
}
