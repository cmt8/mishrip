//! Mana that carries what it was made with (D-110): "that spell can't be countered", "when
//! that mana is spent to cast …, …", which floating mana pays; "activate only if" on mana
//! abilities (metalcraft); "for each color among permanents you control, add one mana of
//! that color". Invented cards in Forge's format. Rules text:
//! docs/rules-notes/d110-mana-riders.md (CR 106.6, 106.6a, 601.2h, 603.7, 707.10, 903.3e).

use card_model::Chosen;
use card_model::chosen::CreatureType;
use engine_core::client::{EventView, Seat};
use engine_core::mana::ManaType;
use engine_core::testing::Scenario;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Primitive, Response,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 71);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc
}

fn creature(name: &str, cost: &str, types: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:Creature {types}\nPT:1/1\nOracle:")
}

const CAVE: &str = "Name:Test Soul Cave\nManaCost:no cost\nTypes:Land\n\
    K:ETBReplacement:Other:ChooseCT\n\
    SVar:ChooseCT:DB$ ChooseType | Defined$ You | Type$ Creature | SpellDescription$ As CARDNAME enters, choose a creature type.\n\
    A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Add {C}.\n\
    A:AB$ Mana | Cost$ T | Produced$ Any | RestrictValid$ Spell.Creature+ChosenType | AddsNoCounter$ True | SpellDescription$ Add one mana of any color. Spend this mana only to cast a creature spell of the chosen type, and that spell can't be countered.\n\
    Oracle:As this land enters, choose a creature type.\\n{T}: Add {C}.\\n{T}: Add one mana of any color. Spend this mana only to cast a creature spell of the chosen type, and that spell can't be countered.";

/// The Cave without its plain {C}: all it makes is restricted.
const FONT: &str = "Name:Test Elf Font\nManaCost:no cost\nTypes:Land\n\
    K:ETBReplacement:Other:ChooseCT\n\
    SVar:ChooseCT:DB$ ChooseType | Defined$ You | Type$ Creature | SpellDescription$ As CARDNAME enters, choose a creature type.\n\
    A:AB$ Mana | Cost$ T | Produced$ Any | RestrictValid$ Spell.Creature+ChosenType | AddsNoCounter$ True | SpellDescription$ Add one mana of any color. Spend this mana only to cast a creature spell of the chosen type, and that spell can't be countered.\n\
    Oracle:As this land enters, choose a creature type.\\n{T}: Add one mana of any color. Spend this mana only to cast a creature spell of the chosen type, and that spell can't be countered.";

const GROVE: &str = "Name:Test Shelter Grove\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Mana | Cost$ T | Produced$ C | AddsNoCounter$ !Permanent | SpellDescription$ Add {C}. If that mana is spent on an instant or sorcery spell, that spell can't be countered.\n\
    Oracle:{T}: Add {C}. If that mana is spent on an instant or sorcery spell, that spell can't be countered.";

const PATH: &str = "Name:Test Ancestral Path\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Mana | Cost$ T | Produced$ Combo ColorIdentity | TriggersWhenSpent$ TrigScry | SpellDescription$ Add one mana of any color in your commander's color identity. When that mana is spent to cast a creature spell that shares a creature type with your commander, scry 1.\n\
    SVar:TrigScry:Mode$ SpellCast | ValidCard$ Creature.sharesCreatureTypeWith Commander | Execute$ DBScry | TriggerDescription$ When mana produced by CARDNAME is spent to cast a creature spell that shares a creature type with your commander, scry 1.\n\
    SVar:DBScry:DB$ Scry | ScryNum$ 1\n\
    Oracle:{T}: Add one mana of any color in your commander's color identity. When that mana is spent to cast a creature spell that shares a creature type with your commander, scry 1.";

const DENIAL: &str = "Name:Test Denial\nManaCost:U\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Counter target spell.\n\
    Oracle:Counter target spell.";

const INSIGHT: &str = "Name:Test Insight\nManaCost:1\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ You gain 3 life.\nOracle:You gain 3 life.";

const ECHO: &str = "Name:Test Echoing\nManaCost:U\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Copy target instant or sorcery spell.\n\
    Oracle:Copy target instant or sorcery spell.";

const LORD: &str =
    "Name:Test Elf Lord\nManaCost:G\nTypes:Legendary Creature Elf Noble\nPT:2/2\nOracle:";

fn elf() -> String {
    creature("Test Elf Scout", "G", "Elf Scout")
}

fn human() -> String {
    creature("Test Human Squire", "G", "Human")
}

fn chose_type(mut st: GameState, id: ObjectId, t: &str) -> GameState {
    st.objects.get_mut(&id).unwrap().chosen = vec![Chosen::CreatureType(
        CreatureType::named(t).expect("a type"),
    )];
    st
}

/// Pass priority, and answer anything else with the least it allows, until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("never got there");
}

/// Until the stack is empty and someone has priority.
fn settle(s: &mut Script) {
    drive_until(s, |s| {
        s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority
    });
}

fn countered(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Countered { .. }))
}

fn text_of(s: &Script, id: ObjectId) -> String {
    card_model::describe::rules_text(s.st.card_def(id)).join(" / ")
}

/// P0's Cave (the chosen type Elf) and a Forest, P1's Island and Denial.
fn cave_game(extra: &[&str], hand: &[&str]) -> (Script, ObjectId) {
    let (e, h) = (elf(), human());
    let mut cards = vec![CAVE, DENIAL, &e, &h];
    cards.extend_from_slice(extra);
    let mut sc = scenario(&cards);
    let cave = sc.card(P0, Zone::Battlefield, "Test Soul Cave");
    sc.card(P0, Zone::Battlefield, "Forest");
    sc.cards(P0, Zone::Hand, hand);
    sc.card(P1, Zone::Battlefield, "Island");
    sc.card(P1, Zone::Hand, "Test Denial");
    (Script::new(chose_type(sc.build(), cave, "Elf")), cave)
}

// CR 106.6 (2026-11-06): mana can "have an additional effect that affects the spell … that
// mana is spent on": "Spend this mana only to cast a creature spell of the chosen type, and
// that spell can't be countered" (CR 101.2: the "can't" wins). Counter target spell resolves
// and does nothing to it; a client sees the flag on the stack and which mana was spent.
#[test]
fn cr_106_6_mana_that_says_the_spell_cant_be_countered() {
    let (mut s, cave) = cave_game(&[], &["Test Elf Scout"]);
    let text = text_of(&s, cave);
    assert!(
        text.contains(
            "Spend this mana only to cast a creature spell of the chosen type, and that spell \
             can't be countered."
        ),
        "{text}"
    );
    s.tap("Test Soul Cave", ManaType::Green);
    assert_eq!(s.st.player(P0).restricted_mana.len(), 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::ManaCarries { player, mana: ManaType::Green, .. } if *player == P0)),
        1
    );
    // The opponent sees what the floating mana carries.
    let view = engine_core::view::player_view(&s.st, P1);
    let carried = &view.players[0].carried_mana;
    assert_eq!(carried.len(), 1);
    assert!(carried[0].restricted && carried[0].amount == 1);
    s.cast("Test Elf Scout").pay();
    let spell = s.st.stack[0].id;
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::CarriedManaSpent { mana: ManaType::Green, amount: 1, on, .. } if *on == Some(spell)
        )),
        1
    );
    let view = engine_core::view::player_view(&s.st, P1);
    assert!(
        view.stack[0].uncounterable,
        "a client sees it can't be countered"
    );
    s.pass();
    s.cast("Test Denial").target("Test Elf Scout").pay();
    settle(&mut s);
    assert_eq!(countered(&s), 0);
    assert!(s.find(P0, Zone::Battlefield, "Test Elf Scout").is_some());
    // Paid with the Forest, the same spell can be countered.
    let (mut s, _) = cave_game(&[], &["Test Elf Scout"]);
    s.tap("Forest", ManaType::Green);
    s.cast("Test Elf Scout").pass();
    s.cast("Test Denial").target("Test Elf Scout").pay();
    settle(&mut s);
    assert_eq!(countered(&s), 1);
    assert!(s.find(P0, Zone::Graveyard, "Test Elf Scout").is_some());
}

// CR 601.2h, 118.3a: the player pays by removing mana from their pool — which mana of one type
// is theirs to choose. Asked when what some of it carries would apply here: the Cave's
// restricted green or the Forest's plain green for the Elf's {G}.
#[test]
fn cr_601_2h_which_floating_mana_pays_is_the_players_choice() {
    for plain in [true, false] {
        let (mut s, cave) = cave_game(&[], &["Test Elf Scout"]);
        s.tap("Test Soul Cave", ManaType::Green);
        s.tap("Forest", ManaType::Green);
        s.cast("Test Elf Scout");
        assert_eq!(
            s.kind(),
            ChoiceKind::SpendMana {
                mana: ManaType::Green
            }
        );
        let options = s.options().to_vec();
        assert_eq!(options.len(), 2);
        assert!(matches!(
            options[0],
            OptionDesc::PoolMana { mana: ManaType::Green, ability: Some(a), restricted: true, .. }
                if a.card == s.st.object(cave).card
        ));
        assert!(matches!(
            options[1],
            OptionDesc::PoolMana {
                ability: None,
                restricted: false,
                ..
            }
        ));
        assert!(matches!(
            s.decision().prim,
            Primitive::Allocate { total: 1, ref per_max, .. } if *per_max == [1, 1]
        ));
        s.respond(Response::Allocate(if plain {
            vec![0, 1]
        } else {
            vec![1, 0]
        }));
        let spell = s.st.stack[0].id;
        assert_eq!(s.st.stack[0].uncounterable, !plain);
        // What wasn't spent still floats.
        assert_eq!(s.st.player(P0).restricted_mana.len(), usize::from(plain));
        assert_eq!(
            s.st.player(P0).mana_pool.amounts[ManaType::Green.index()],
            u32::from(!plain)
        );
        s.pass();
        s.cast("Test Denial").target_object(spell).pay();
        settle(&mut s);
        assert_eq!(countered(&s), usize::from(plain), "plain: {plain}");
    }
    // No question when it can't matter: the Human can't be paid with the Cave's mana.
    let (mut s, _) = cave_game(&[], &["Test Human Squire"]);
    s.tap("Test Soul Cave", ManaType::Green);
    s.tap("Forest", ManaType::Green);
    s.cast("Test Human Squire");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(P0).restricted_mana.len(), 1);
}

// "If that mana is spent on an instant or sorcery spell, that spell can't be countered"
// (Forge `AddsNoCounter$ !Permanent`): an instant paid with it can't be countered; a creature
// spell paid with it can.
#[test]
fn cr_106_6_the_spell_cant_be_countered_only_if_it_matches() {
    let goblin = creature("Test Grove Goblin", "1", "Goblin");
    for (spell, safe) in [("Test Insight", true), ("Test Grove Goblin", false)] {
        let mut sc = scenario(&[GROVE, DENIAL, INSIGHT, &goblin]);
        let grove = sc.card(P0, Zone::Battlefield, "Test Shelter Grove");
        sc.card(P0, Zone::Hand, spell);
        sc.card(P1, Zone::Battlefield, "Island");
        sc.card(P1, Zone::Hand, "Test Denial");
        let mut s = Script::new(sc.build());
        if safe {
            let text = text_of(&s, grove);
            assert!(
                text.contains(
                    "If that mana is spent on an instant or sorcery spell, that spell can't be \
                     countered."
                ),
                "{text}"
            );
        }
        s.cast(spell).pay().pass();
        s.cast("Test Denial").target(spell).pay();
        settle(&mut s);
        assert_eq!(countered(&s), usize::from(!safe), "{spell}");
    }
}

// CR 707.10: a copy copies the spell's characteristics and the decisions made for it — not an
// effect of the mana spent on the original (no mana is spent on a copy): the copy can be
// countered, the original can't.
#[test]
fn cr_707_10_a_copy_of_an_uncounterable_spell_can_be_countered() {
    let mut sc = scenario(&[GROVE, DENIAL, INSIGHT, ECHO]);
    sc.card(P0, Zone::Battlefield, "Test Shelter Grove");
    sc.card(P0, Zone::Battlefield, "Island");
    sc.cards(P0, Zone::Hand, &["Test Insight", "Test Echoing"]);
    sc.cards(P1, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(P1, Zone::Hand, &["Test Denial", "Test Denial"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Insight").pay();
    let orig = s.st.stack[0].id;
    s.cast("Test Echoing").target_object(orig).pay().pass_all();
    let copy = s.st.stack.last().unwrap().id;
    assert_ne!(copy, orig);
    assert!(s.st.stack[0].uncounterable && !s.st.stack.last().unwrap().uncounterable);
    s.pass();
    s.cast("Test Denial").target_object(copy).pay();
    s.pass_all();
    assert_eq!(
        s.count(|e| matches!(e, Event::Countered { object } if *object == copy)),
        1
    );
    drive_until(&mut s, |s| s.who() == P1 && s.can_cast("Test Denial"));
    s.cast("Test Denial").target_object(orig).pay();
    settle(&mut s);
    assert_eq!(
        s.count(|e| matches!(e, Event::Countered { object } if *object == orig)),
        0
    );
    assert_eq!(s.st.player(P0).life, 43, "the original resolved");
}

/// P0's commander (an Elf) in the command zone, `paths` Paths, `forests` Forests.
fn path_game(paths: usize, forests: usize, hand: &[&str], commander: bool) -> Script {
    let (e, h) = (elf(), human());
    let twin = creature("Test Elf Twins", "G G", "Elf");
    let mut sc = scenario(&[PATH, LORD, &e, &h, &twin]);
    if commander {
        sc.commander(P0, Zone::Command, "Test Elf Lord");
    }
    for _ in 0..paths {
        sc.card(P0, Zone::Battlefield, "Test Ancestral Path");
    }
    for _ in 0..forests {
        sc.card(P0, Zone::Battlefield, "Forest");
    }
    sc.cards(P0, Zone::Hand, hand);
    Script::new(sc.build())
}

fn scried(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Scried { .. }))
}

fn mana_spent_triggers(s: &Script) -> usize {
    s.count(|e| {
        matches!(e, Event::Triggered { ability, .. } if ability.granted
            && s.st.catalog.get(ability.card).name == "Test Ancestral Path")
    })
}

// CR 106.6, 603.7a, 603.7e (2026-11-06): "When that mana is spent to cast a creature spell
// that shares a creature type with your commander, scry 1" — a delayed triggered ability the
// mana carries. It triggers as the mana is spent, goes on the stack above the spell (603.3)
// and resolves first; spent on a spell that doesn't match, it does nothing.
#[test]
fn cr_106_6_a_delayed_ability_triggers_when_the_mana_is_spent() {
    let mut s = path_game(1, 0, &["Test Elf Scout"], true);
    let path = s
        .find(P0, Zone::Battlefield, "Test Ancestral Path")
        .unwrap();
    let text = text_of(&s, path);
    assert!(
        text.contains(
            "When that mana is spent to cast a creature spell that shares a creature type with \
             your commander, scry 1."
        ),
        "{text}"
    );
    s.cast("Test Elf Scout").pay();
    assert_eq!(mana_spent_triggers(&s), 1);
    // The ability is above the spell.
    let view = engine_core::view::player_view(&s.st, P0);
    assert_eq!(view.stack.len(), 2);
    assert_eq!(view.stack[1].ability_of, Some(path));
    let elf = view.stack[0].id;
    assert_eq!(view.stack[1].about, Some(elf), "about the spell");
    drive_until(&mut s, |s| s.st.stack.len() == 1);
    assert_eq!(scried(&s), 1);
    assert!(
        s.st.objects
            .get(&elf)
            .is_some_and(|o| o.zone == Zone::Stack)
    );
    settle(&mut s);
    assert!(s.find(P0, Zone::Battlefield, "Test Elf Scout").is_some());
    // A Human doesn't share a type with the Elf commander.
    let mut s = path_game(1, 0, &["Test Human Squire"], true);
    s.cast("Test Human Squire").pay();
    settle(&mut s);
    assert_eq!((mana_spent_triggers(&s), scried(&s)), (0, 0));
    // Two commanders: sharing a type with either is sharing one with "your commander" (no
    // rule asks for both). (Without a commander the Path makes no mana at all, CR 903.4f.)
    let (h, knight) = (
        human(),
        "Name:Test Human Lord\nManaCost:G\nTypes:Legendary Creature Human Knight\nPT:2/2\nOracle:",
    );
    let mut sc = scenario(&[PATH, LORD, knight, &h]);
    sc.commander(P0, Zone::Command, "Test Elf Lord");
    sc.commander(P0, Zone::Command, "Test Human Lord");
    sc.card(P0, Zone::Battlefield, "Test Ancestral Path");
    sc.card(P0, Zone::Hand, "Test Human Squire");
    let mut s = Script::new(sc.build());
    s.cast("Test Human Squire").pay();
    assert_eq!(
        mana_spent_triggers(&s),
        1,
        "shares a type with the second commander"
    );
}

// CR 106.6a: "a separate delayed triggered ability is created for each mana produced": two
// such mana spent on one spell trigger twice.
#[test]
fn cr_106_6a_one_delayed_ability_for_each_mana() {
    let mut s = path_game(2, 0, &["Test Elf Twins"], true);
    s.cast("Test Elf Twins").pay();
    assert_eq!(mana_spent_triggers(&s), 2);
    settle(&mut s);
    assert_eq!(scried(&s), 2);
}

// The trigger's spell as a filter ("When you spend this mana to cast a Dragon creature spell,
// you gain 2 life"; Forge `ValidCard$ Creature.Dragon`, `ValidActivatingPlayer$ You`): a
// Dragon triggers it, a Human doesn't.
#[test]
fn a_mana_spent_trigger_with_a_filter() {
    let tender = "Name:Test Dragon Tender\nManaCost:G\nTypes:Creature Human Druid\nPT:0/2\n\
        A:AB$ Mana | Cost$ T | Produced$ G | TriggersWhenSpent$ TrigSpent | SpellDescription$ Add {G}. When you spend this mana to cast a Dragon creature spell, you gain 2 life.\n\
        SVar:TrigSpent:Mode$ SpellCast | ValidCard$ Creature.Dragon | ValidActivatingPlayer$ You | Execute$ TrigGainLife | TriggerDescription$ When you spend this mana to cast a Dragon creature spell, you gain 2 life.\n\
        SVar:TrigGainLife:DB$ GainLife | LifeAmount$ 2\n\
        Oracle:{T}: Add {G}. When you spend this mana to cast a Dragon creature spell, you gain 2 life.";
    let (drake, h) = (creature("Test Green Drake", "G", "Dragon"), human());
    for (spell, gain) in [("Test Green Drake", 2), ("Test Human Squire", 0)] {
        let mut sc = scenario(&[tender, &drake, &h]);
        let t = sc.card(P0, Zone::Battlefield, "Test Dragon Tender");
        sc.card(P0, Zone::Hand, spell);
        let mut s = Script::new(sc.build());
        if gain > 0 {
            let text = text_of(&s, t);
            assert!(
                text.contains(
                    "When that mana is spent to cast a Dragon creature spell, you gain 2 life."
                ),
                "{text}"
            );
        }
        s.cast(spell).pay();
        settle(&mut s);
        assert_eq!(s.st.player(P0).life, 40 + gain, "{spell}");
    }
}

// Two kinds of carried mana, neither of whose riders applies here: which one is kept matters
// for the next spell, so it is asked (CR 601.2h) — the Path's green for an Elf, the
// Tender's for a Dragon.
#[test]
fn cr_601_2h_two_kinds_of_carried_mana_are_a_choice() {
    let tender = "Name:Test Dragon Tender\nManaCost:G\nTypes:Creature Human Druid\nPT:0/2\n\
        A:AB$ Mana | Cost$ T | Produced$ G | TriggersWhenSpent$ TrigSpent | SpellDescription$ Text.\n\
        SVar:TrigSpent:Mode$ SpellCast | ValidCard$ Creature.Dragon | Execute$ TrigGainLife | TriggerDescription$ Text.\n\
        SVar:TrigGainLife:DB$ GainLife | LifeAmount$ 2\n\
        Oracle:{T}: Add {G}. When that mana is spent to cast a Dragon creature spell, you gain 2 life.";
    let h = human();
    let mut sc = scenario(&[PATH, LORD, tender, &h]);
    sc.commander(P0, Zone::Command, "Test Elf Lord");
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Ancestral Path", "Test Dragon Tender"],
    );
    sc.card(P0, Zone::Hand, "Test Human Squire");
    let mut s = Script::new(sc.build());
    s.tap("Test Ancestral Path", ManaType::Green);
    s.tap("Test Dragon Tender", ManaType::Green);
    s.cast("Test Human Squire");
    assert_eq!(
        s.kind(),
        ChoiceKind::SpendMana {
            mana: ManaType::Green
        }
    );
    assert_eq!(s.options().len(), 2);
    // Keep the Path's.
    let tender_first = matches!(
        s.options()[1],
        OptionDesc::PoolMana { ability: Some(a), .. }
            if s.st.catalog.get(a.card).name == "Test Dragon Tender"
    );
    s.respond(Response::Allocate(if tender_first {
        vec![0, 1]
    } else {
        vec![1, 0]
    }));
    let kept = &s.st.player(P0).rider_mana;
    assert_eq!(kept.len(), 1);
    assert_eq!(
        s.st.catalog.get(kept[0].ability.card).name,
        "Test Ancestral Path"
    );
}

// Accepted forms of the trigger's spell: `ValidCard$ Card` (any spell) and a list of types
// (`Instant,Sorcery`); and rider mana made by an ability with more to its cost than {T} (a
// `ManaFrame`: "{T}, Pay 1 life").
#[test]
fn mana_spent_trigger_forms() {
    let rock = |name: &str, valid: &str, cost: &str| {
        format!(
            "Name:{name}\nManaCost:2\nTypes:Artifact\n\
             A:AB$ Mana | Cost$ {cost} | Produced$ G | TriggersWhenSpent$ TrigSpent | SpellDescription$ Text.\n\
             SVar:TrigSpent:Mode$ SpellCast | ValidCard$ {valid} | Execute$ TrigGainLife | TriggerDescription$ Text.\n\
             SVar:TrigGainLife:DB$ GainLife | LifeAmount$ 2\n\
             Oracle:Text."
        )
    };
    let any = rock("Test Any Rock", "Card", "T PayLife<1>");
    let instants = rock("Test Quick Rock", "Instant,Sorcery", "T");
    let gift = "Name:Test Gift\nManaCost:G\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ You gain 3 life.\nOracle:You gain 3 life.";
    let h = human();
    for (rock_name, spell, life) in [
        ("Test Any Rock", "Test Human Squire", 41),
        ("Test Any Rock", "Test Gift", 44),
        ("Test Quick Rock", "Test Gift", 45),
        ("Test Quick Rock", "Test Human Squire", 40),
    ] {
        let mut sc = scenario(&[&any, &instants, gift, &h]);
        sc.card(P0, Zone::Battlefield, rock_name);
        sc.card(P0, Zone::Hand, spell);
        let mut s = Script::new(sc.build());
        s.cast(spell).pay();
        settle(&mut s);
        assert_eq!(s.st.player(P0).life, life, "{rock_name}, {spell}");
    }
}

// Alternatives (Forge `ValidCard$ Instant.Red,Sorcery.Red`) and "that spell" of the delayed
// ability: "When that mana is spent to cast a red instant or sorcery spell, copy that spell"
// (CR 707.10). A red instant is copied; a green one isn't.
#[test]
fn a_mana_spent_trigger_copies_that_spell() {
    let goggles = "Name:Test Fire Goggles\nManaCost:5 R\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T | Produced$ R | TriggersWhenSpent$ TrigCopy | SpellDescription$ Add {R}. When that mana is spent to cast a red instant or sorcery spell, copy that spell and you may choose new targets for the copy.\n\
        SVar:TrigCopy:Mode$ SpellCast | ValidCard$ Instant.Red,Sorcery.Red | Execute$ TrigCopyMain | TriggerDescription$ When that mana is spent to cast a red instant or sorcery spell, copy that spell and you may choose new targets for the copy.\n\
        SVar:TrigCopyMain:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\n\
        Oracle:{T}: Add {R}. When that mana is spent to cast a red instant or sorcery spell, copy that spell and you may choose new targets for the copy.";
    let spark = "Name:Test Red Gift\nManaCost:R\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ You gain 3 life.\nOracle:You gain 3 life.";
    let green = "Name:Test Green Gift\nManaCost:1\nTypes:Instant\nColors:green\n\
        A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ You gain 3 life.\nOracle:You gain 3 life.";
    for (spell, life) in [("Test Red Gift", 46), ("Test Green Gift", 43)] {
        let mut sc = scenario(&[goggles, spark, green]);
        let g = sc.card(P0, Zone::Battlefield, "Test Fire Goggles");
        sc.card(P0, Zone::Hand, spell);
        let mut s = Script::new(sc.build());
        if life == 46 {
            let text = text_of(&s, g);
            assert!(
                text.contains("When that mana is spent to cast a red "),
                "{text}"
            );
        }
        s.cast(spell).pay();
        settle(&mut s);
        assert_eq!(s.st.player(P0).life, life, "{spell}");
    }
}

// CR 601.2h: with the Path's green and a Forest's floating, which pays for an Elf is asked; for
// a Human (the trigger wouldn't apply) the Forest's is spent and the Path's kept — it can still
// do everything the Forest's could, and more.
#[test]
fn cr_601_2h_rider_mana_is_spent_by_choice_or_last() {
    for scry in [true, false] {
        let mut s = path_game(1, 1, &["Test Elf Scout"], true);
        s.tap("Test Ancestral Path", ManaType::Green);
        s.tap("Forest", ManaType::Green);
        assert_eq!(s.st.player(P0).rider_mana.len(), 1);
        s.cast("Test Elf Scout");
        assert_eq!(
            s.kind(),
            ChoiceKind::SpendMana {
                mana: ManaType::Green
            }
        );
        // Plain first, then the Path's (noted pool units, not restricted).
        assert!(matches!(
            s.options(),
            [
                OptionDesc::PoolMana { ability: None, .. },
                OptionDesc::PoolMana {
                    ability: Some(_),
                    restricted: false,
                    source: Some(_),
                    ..
                }
            ]
        ));
        s.respond(Response::Allocate(if scry {
            vec![0, 1]
        } else {
            vec![1, 0]
        }));
        assert_eq!(mana_spent_triggers(&s), usize::from(scry));
        assert_eq!(s.st.player(P0).rider_mana.len(), usize::from(!scry));
    }
    let mut s = path_game(1, 1, &["Test Human Squire"], true);
    s.tap("Test Ancestral Path", ManaType::Green);
    s.tap("Forest", ManaType::Green);
    s.cast("Test Human Squire");
    assert_eq!(s.kind(), ChoiceKind::Priority, "no question");
    assert_eq!(
        s.st.player(P0).rider_mana.len(),
        1,
        "the Path's mana is kept"
    );
    // CR 106.4: it empties with the pool.
    drive_until(&mut s, |s| s.st.player(P0).mana_pool.is_empty());
    assert!(s.st.player(P0).rider_mana.is_empty());
}

// Mana with riders and no restriction pays for anything plain mana pays for, a mana ability's
// own cost included (the Signet's {1}); spent on that, its rider does nothing.
#[test]
fn rider_mana_without_a_restriction_pays_like_plain_mana() {
    let signet = "Name:Test Signet\nManaCost:2\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ 1 T | Produced$ W G | SpellDescription$ Add {W}{G}.\nOracle:{1}, {T}: Add {W}{G}.";
    let big = creature("Test Big Elf", "1 W G", "Elf");
    let mut sc = scenario(&[PATH, LORD, signet, &big]);
    sc.commander(P0, Zone::Command, "Test Elf Lord");
    sc.card(P0, Zone::Battlefield, "Test Ancestral Path");
    sc.card(P0, Zone::Battlefield, "Test Signet");
    sc.card(P0, Zone::Battlefield, "Forest");
    sc.card(P0, Zone::Hand, "Test Big Elf");
    let mut s = Script::new(sc.build());
    s.tap("Test Ancestral Path", ManaType::Green);
    // The Signet's {1} from the Path's green: offered and done.
    s.tap("Test Signet", ManaType::White);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::Priority);
    assert!(s.st.player(P0).rider_mana.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::CarriedManaSpent { on: None, .. })),
        1
    );
    assert!(s.can_cast("Test Big Elf"));
    s.cast("Test Big Elf").pay();
    settle(&mut s);
    assert_eq!(mana_spent_triggers(&s), 0);
    assert!(s.find(P0, Zone::Battlefield, "Test Big Elf").is_some());
}

// D-019/D-066 for restricted mana in mixed payments: mana that may only be spent on creature
// spells of the chosen type is never counted toward anything else — a spell of another kind,
// an activation cost, an attack tax (D-099), a ward cost (D-089).
#[test]
fn restricted_mana_is_never_counted_toward_a_cost_it_cant_pay() {
    let big_human = creature("Test Big Human", "G G", "Human");
    let big_elf = creature("Test Big Elf", "1 G", "Elf");
    let pumper = "Name:Test Pumped Elf\nManaCost:G\nTypes:Creature Elf\nPT:1/1\n\
        A:AB$ Pump | Cost$ G G | Defined$ Self | NumAtt$ +1 | NumDef$ +1 | SpellDescription$ CARDNAME gets +1/+1 until end of turn.\n\
        Oracle:{G}{G}: This creature gets +1/+1 until end of turn.";
    let (s, _) = cave_game(
        &[&big_human, &big_elf, pumper],
        &["Test Big Human", "Test Big Elf"],
    );
    assert!(
        !s.can_cast("Test Big Human"),
        "{{G}}{{G}}: only the Forest counts"
    );
    assert!(
        s.can_cast("Test Big Elf"),
        "{{1}}{{G}} for an Elf: both count"
    );
    let mut sc = scenario(&[CAVE, pumper]);
    let cave = sc.card(P0, Zone::Battlefield, "Test Soul Cave");
    sc.card(P0, Zone::Battlefield, "Forest");
    sc.card(P0, Zone::Battlefield, "Test Pumped Elf");
    let s = Script::new(chose_type(sc.build(), cave, "Elf"));
    assert!(
        !s.has(
            |s, o| matches!(o, OptionDesc::ActivateAbility { source, .. }
            if s.name(*source) == "Test Pumped Elf")
        ),
        "an ability of an Elf is no creature spell"
    );
    // Ward {1} on P1's creature: P0's spell is paid by the Forest; the Cave's mana can't pay
    // the ward cost, so paying isn't offered.
    let warded = "Name:Test Warded Bear\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nK:Ward:1\n\
        Oracle:Ward {1}";
    let jolt = "Name:Test Jolt\nManaCost:G\nTypes:Instant\n\
        A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[CAVE, warded, jolt]);
    let cave = sc.card(P0, Zone::Battlefield, "Test Soul Cave");
    sc.card(P0, Zone::Battlefield, "Forest");
    sc.card(P0, Zone::Hand, "Test Jolt");
    let bear = sc.card(P1, Zone::Battlefield, "Test Warded Bear");
    let mut s = Script::new(chose_type(sc.build(), cave, "Elf"));
    s.tap("Test Soul Cave", ManaType::Green);
    s.cast("Test Jolt").target_object(bear).pay();
    drive_until(&mut s, |s| {
        matches!(s.kind(), ChoiceKind::PayToSave { .. }) || s.st.stack.is_empty()
    });
    if matches!(s.kind(), ChoiceKind::PayToSave { .. }) {
        assert!(
            !s.has(|_, o| matches!(o, OptionDesc::PayCost { .. })),
            "restricted mana can't pay ward"
        );
    }
    settle(&mut s);
    assert!(s.st.objects.contains_key(&bear), "the Jolt was countered");
}

// D-099: an attack tax of {2} with the Cave's restricted mana and one Forest: not payable, so
// the attack isn't offered.
#[test]
fn restricted_mana_doesnt_pay_an_attack_tax() {
    let tax = "Name:Test Tax Wall\nManaCost:2 W\nTypes:Enchantment\n\
        S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 2 | Description$ Creatures can't attack you unless their controller pays {2} for each creature they control that's attacking you.\n\
        Oracle:Creatures can't attack you unless their controller pays {2} for each creature they control that's attacking you.";
    let e = elf();
    for forests in [1, 2] {
        let mut sc = scenario(&[FONT, tax, &e]);
        let cave = sc.card(P0, Zone::Battlefield, "Test Elf Font");
        sc.cards(P0, Zone::Battlefield, &vec!["Forest"; forests]);
        let scout = sc.card(P0, Zone::Battlefield, "Test Elf Scout");
        sc.card(P1, Zone::Battlefield, "Test Tax Wall");
        sc.turn(P0, engine_core::turn::Step::PrecombatMain);
        let mut s = Script::new(chose_type(sc.build(), cave, "Elf"));
        drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
        let offered =
            s.has(|_, o| matches!(o, OptionDesc::Attack { attacker, .. } if *attacker == scout));
        assert_eq!(offered, forests == 2, "{forests} Forests");
    }
}

// CR 106.4b, D-090: pools are public — another seat's event view passes the new events on.
#[test]
fn what_mana_carries_is_public() {
    let (mut s, _) = cave_game(&[], &["Test Elf Scout"]);
    let st0 = s.st.clone();
    s.tap("Test Soul Cave", ManaType::Green);
    s.cast("Test Elf Scout").pay();
    let mut view = EventView::new(&st0, Seat::Player(P1));
    let seen = view.redact(&s.events);
    assert!(
        seen.iter()
            .any(|e| matches!(e, Event::ManaCarries { player, .. } if *player == P0))
    );
    let spell = s.st.stack[0].id;
    assert!(
        seen.iter()
            .any(|e| matches!(e, Event::CarriedManaSpent { on, .. } if *on == Some(spell)))
    );
}

// ---------------------------------------------------------------------------------------
// "Activate only if …" on mana abilities (CR 602.5, 605.3): metalcraft.

const MOX: &str = "Name:Test Opal Mox\nManaCost:0\nTypes:Legendary Artifact\n\
    A:AB$ Mana | Cost$ T | Produced$ Any | Activation$ Metalcraft | PrecostDesc$ Metalcraft — | SpellDescription$ Add one mana of any color. Activate only if you control three or more artifacts.\n\
    Oracle:Metalcraft — {T}: Add one mana of any color. Activate only if you control three or more artifacts.";
const CHIP: &str = "Name:Test Gold Chip\nManaCost:0\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ Any | SpellDescription$ Add one mana of any color.\n\
    Oracle:{T}, Sacrifice this artifact: Add one mana of any color.";
const BAUBLE: &str = "Name:Test Bauble\nManaCost:0\nTypes:Artifact\nOracle:";

fn offers_mana(s: &Script, name: &str) -> bool {
    s.has(|s, o| matches!(o, OptionDesc::TapForMana { source, .. } if s.name(*source) == name))
}

// "Activate only if you control three or more artifacts" (Forge `Activation$ Metalcraft`): with
// two artifacts it isn't offered; with three it is.
#[test]
fn cr_602_5_metalcraft_on_a_mana_ability() {
    for (baubles, offered) in [(1, false), (2, true)] {
        let mut sc = scenario(&[MOX, BAUBLE]);
        let mox = sc.card(P0, Zone::Battlefield, "Test Opal Mox");
        sc.cards(P0, Zone::Battlefield, &vec!["Test Bauble"; baubles]);
        let s = Script::new(sc.build());
        if offered {
            let text = text_of(&s, mox);
            assert!(
                text.contains("Activate only if you control three or more artifacts."),
                "{text}"
            );
        }
        assert_eq!(offers_mana(&s, "Test Opal Mox"), offered, "{baubles}");
    }
}

// CR 602.5, 605.3. D-144. Delirium uses the different card types
// in your graveyard. The mana planner must agree with activation.
#[test]
fn cr_602_5_delirium_on_a_mana_ability() {
    let rock = "Name:Test Odd Mox\nManaCost:0\nTypes:Artifact\n\
         A:AB$ Mana | Cost$ T | Produced$ Any | Activation$ Delirium | SpellDescription$ Text.\n\
         Oracle:Text.";
    let scout = elf();
    for ready in [true, false] {
        let mut sc = scenario(&[rock, &scout, BAUBLE, INSIGHT]);
        sc.card(P0, Zone::Battlefield, "Test Odd Mox");
        sc.cards(
            P0,
            Zone::Graveyard,
            &["Forest", "Test Bauble", "Test Elf Scout"],
        );
        sc.card(if ready { P0 } else { P1 }, Zone::Graveyard, "Test Insight");
        sc.card(P0, Zone::Hand, "Test Elf Scout");
        let mut s = Script::new(sc.build());
        assert_eq!(offers_mana(&s, "Test Odd Mox"), ready);
        assert_eq!(s.can_cast("Test Elf Scout"), ready);
        if ready {
            s.cast("Test Elf Scout").pay().pass_all();
            assert!(s.find(P0, Zone::Battlefield, "Test Elf Scout").is_some());
        }
    }
}

// The planner sees the condition fail when paying would remove an artifact first: with the
// Mox, a Gold Chip and a Bauble (three artifacts) a {2} spell is payable — tap the Mox, then
// sacrifice the Chip — but sacrificing the Chip first would leave two artifacts and one mana,
// so the Chip isn't offered until the Mox has been tapped (D-019).
#[test]
fn metalcraft_and_a_self_sacrificing_artifact_in_one_payment() {
    let two = creature("Test Two Drop", "2", "Golem");
    let mut sc = scenario(&[MOX, CHIP, BAUBLE, &two]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Opal Mox", "Test Gold Chip", "Test Bauble"],
    );
    sc.card(P0, Zone::Hand, "Test Two Drop");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Two Drop"));
    s.cast("Test Two Drop");
    assert!(offers_mana(&s, "Test Opal Mox"));
    assert!(!offers_mana(&s, "Test Gold Chip"), "it would be a dead end");
    s.tap("Test Opal Mox", ManaType::Red);
    assert!(offers_mana(&s, "Test Gold Chip"));
    s.pay();
    settle(&mut s);
    assert!(s.find(P0, Zone::Battlefield, "Test Two Drop").is_some());
}

// `Activation$ Threshold` on an ordinary activated ability: "Activate only if seven or more
// cards are in your graveyard."
#[test]
fn threshold_on_an_activated_ability() {
    let well = "Name:Test Deep Well\nManaCost:no cost\nTypes:Land\n\
        A:AB$ Draw | Cost$ T | NumCards$ 1 | Activation$ Threshold | PrecostDesc$ Threshold — | SpellDescription$ Draw a card. Activate only if seven or more cards are in your graveyard.\n\
        Oracle:Threshold — {T}: Draw a card. Activate only if seven or more cards are in your graveyard.";
    for (cards, offered) in [(6, false), (7, true)] {
        let mut sc = scenario(&[well]);
        sc.card(P0, Zone::Battlefield, "Test Deep Well");
        sc.cards(P0, Zone::Graveyard, &vec!["Forest"; cards]);
        let s = Script::new(sc.build());
        assert_eq!(
            s.has(
                |s, o| matches!(o, OptionDesc::ActivateAbility { source, .. }
                if s.name(*source) == "Test Deep Well")
            ),
            offered,
            "{cards} cards"
        );
    }
}

// `Activation$ Hellbent`: "Activate only if you have no cards in hand."
#[test]
fn hellbent_on_an_activated_ability() {
    let pit = "Name:Test Empty Pit\nManaCost:no cost\nTypes:Land\n\
        A:AB$ Mana | Cost$ T | Produced$ B | Amount$ 2 | Activation$ Hellbent | SpellDescription$ Add {B}{B}. Activate only if you have no cards in hand.\n\
        Oracle:Hellbent — {T}: Add {B}{B}. Activate only if you have no cards in hand.";
    for (hand, offered) in [(1, false), (0, true)] {
        let mut sc = scenario(&[pit]);
        sc.card(P0, Zone::Battlefield, "Test Empty Pit");
        sc.cards(P0, Zone::Hand, &vec!["Forest"; hand]);
        let s = Script::new(sc.build());
        assert_eq!(offers_mana(&s, "Test Empty Pit"), offered, "{hand} cards");
    }
}

// ---------------------------------------------------------------------------------------
// "For each color among permanents you control, add one mana of that color."

const BLOOM: &str = "Name:Test Bloom Keeper\nManaCost:1 G\nTypes:Creature Elf Druid\nPT:1/1\n\
    A:AB$ Mana | Cost$ T | Produced$ Special EachColorAmong_Valid Permanent.YouCtrl | SpellDescription$ For each color among permanents you control, add one mana of that color.\n\
    Oracle:{T}: For each color among permanents you control, add one mana of that color.";
const ALTAR: &str = "Name:Test Bone Altar\nManaCost:3\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ Sac<1/Creature> | Produced$ C | Amount$ 2 | SpellDescription$ Add {C}{C}.\n\
    Oracle:Sacrifice a creature: Add {C}{C}.";

fn bear(name: &str, cost: &str) -> String {
    creature(name, cost, "Bear")
}

// CR 605.3b: counted as it resolves — one mana of each color among the permanents: green
// (itself) and white (a white creature); nothing for colorless ones.
#[test]
fn each_color_among_permanents_you_control() {
    let white = bear("Test White Bear", "W");
    let mut sc = scenario(&[BLOOM, &white, BAUBLE]);
    let bloom = sc.card(P0, Zone::Battlefield, "Test Bloom Keeper");
    sc.cards(P0, Zone::Battlefield, &["Test White Bear", "Test Bauble"]);
    let mut s = Script::new(sc.build());
    let text = text_of(&s, bloom);
    assert!(
        text.contains("Add one mana of each color among permanents you control."),
        "{text}"
    );
    s.tap("Test Bloom Keeper", ManaType::White);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::Priority);
    let pool = s.st.player(P0).mana_pool;
    assert_eq!(
        (
            pool.amounts[ManaType::White.index()],
            pool.amounts[ManaType::Green.index()],
            pool.total()
        ),
        (1, 1, 2)
    );
}

// The planner (D-019): {2}{W}{G} with the Keeper, a white Bear and an altar is payable — tap
// the Keeper for {W}{G}, then sacrifice the Bear for {C}{C} — but the altar is not offered
// first: sacrificing the Bear (the only white permanent) or the Keeper would leave no way to
// pay {W}.
#[test]
fn each_color_among_and_an_altar_in_one_payment() {
    let white = bear("Test White Bear", "W");
    let big = creature("Test Big Spell", "2 W G", "Elf");
    let mut sc = scenario(&[BLOOM, &white, ALTAR, &big]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Bloom Keeper", "Test White Bear", "Test Bone Altar"],
    );
    sc.card(P0, Zone::Hand, "Test Big Spell");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Big Spell"));
    s.cast("Test Big Spell");
    assert!(offers_mana(&s, "Test Bloom Keeper"));
    assert!(!offers_mana(&s, "Test Bone Altar"), "a dead end");
    s.tap("Test Bloom Keeper", ManaType::White);
    drive_until(&mut s, |s| s.kind() != ChoiceKind::ChooseColor);
    assert!(offers_mana(&s, "Test Bone Altar"));
    s.pay();
    drive_until(&mut s, |s| s.kind() == ChoiceKind::Priority);
    assert!(s.find(P0, Zone::Stack, "Test Big Spell").is_some());
}

// ---------------------------------------------------------------------------------------
// What stays blocked, by name.

#[test]
fn mana_rider_shapes_left_blocked() {
    let blocked = |card: &str, what: &str| {
        let b = forge_test_blockers(card);
        assert!(b.iter().any(|x| x.contains(what)), "{what}: {b:?}");
    };
    // D-1659 handles spell and activated ability copies. Triggered
    // abilities are not activations.
    blocked(
        "Name:Test Sunk Hall\nManaCost:no cost\nTypes:Land\n\
         A:AB$ Mana | Cost$ T | Produced$ U | TriggersWhenSpent$ TrigCopy | SpellDescription$ Text.\n\
         SVar:TrigCopy:Mode$ SpellAbilityCast | ValidSA$ Spell,Triggered | ValidActivatingPlayer$ You | Execute$ TrigCopyMain | TriggerDescription$ Text.\n\
         SVar:TrigCopyMain:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\n\
         Oracle:Text.",
        "Mana:unsupported delayed spell or ability copy",
    );
    // Another filter for "can't be countered".
    blocked(
        "Name:Test Choosy Grove\nManaCost:no cost\nTypes:Land\n\
         A:AB$ Mana | Cost$ T | Produced$ C | AddsNoCounter$ Creature | SpellDescription$ Text.\n\
         Oracle:Text.",
        "Mana:AddsNoCounter",
    );
    // An ability word without a meaning here.
    blocked(
        "Name:Test Odd Mox\nManaCost:0\nTypes:Artifact\n\
         A:AB$ Mana | Cost$ T | Produced$ Any | Activation$ Unrecognized | SpellDescription$ Text.\n\
         Oracle:Text.",
        "Activation:Unrecognized",
    );
    // An undefined counter amount still has no meaning.
    blocked(
        "Name:Test Opal Hall\nManaCost:no cost\nTypes:Land\n\
         A:AB$ Mana | Cost$ 1 T | Produced$ Combo ColorIdentity | AddsCounters$ Card.IsCommander_P1P1_X | SpellDescription$ Text.\n\
         Oracle:Text.",
        "Mana:AddsCounters amount",
    );
}

// ---------------------------------------------------------------------------------------
// Where D-109 (what players may cast and activate) meets D-110.

/// A permanent with one static line (D-109's form).
fn rule(name: &str, types: &str, line: &str) -> String {
    let pt = if types.contains("Creature") {
        "PT:2/2\n"
    } else {
        ""
    };
    format!("Name:{name}\nManaCost:W\nTypes:{types}\n{pt}S:{line}\nOracle:Text.")
}

const STEEL: &str = "Name:Test Steel Rock\nManaCost:2\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ T | Produced$ G | TriggersWhenSpent$ TrigSpent | SpellDescription$ Text.\n\
    SVar:TrigSpent:Mode$ SpellCast | ValidCard$ Creature | Execute$ TrigGainLife | TriggerDescription$ Text.\n\
    SVar:TrigGainLife:DB$ GainLife | LifeAmount$ 2\n\
    Oracle:{T}: Add {G}. When that mana is spent to cast a creature spell, you gain 2 life.";

fn never_asked_to_spend(s: &Script) -> bool {
    s.answered
        .iter()
        .all(|d| !matches!(d.kind, ChoiceKind::SpendMana { .. }))
}

// CR 602.5, 605.3 (D-109 x D-110): "activated abilities of artifacts can't be activated" stops
// a metalcraft mana ability and a mana ability with a rider — each a way of its own — at
// priority and in the planner; "… unless they're mana abilities" spares both.
#[test]
fn a_forbidden_mana_ability_with_a_condition_or_a_rider_pays_for_nothing() {
    let ouphe = rule(
        "Test Ouphe",
        "Creature Ouphe",
        "Mode$ CantBeActivated | Activator$ Player | AffectedZone$ Battlefield | ValidCard$ Artifact | ValidSA$ Activated | Description$ Text.",
    );
    let matrix = rule(
        "Test Matrix",
        "Artifact",
        "Mode$ CantBeActivated | ValidCard$ Artifact,Creature | ValidSA$ Activated.!ManaAbility | AffectedZone$ Battlefield | Description$ Text.",
    );
    let two = creature("Test Two Drop", "2", "Golem");
    for (rule_card, allowed) in [
        (None, true),
        (Some("Test Ouphe"), false),
        (Some("Test Matrix"), true),
    ] {
        let mut sc = scenario(&[MOX, STEEL, BAUBLE, &ouphe, &matrix, &two]);
        sc.cards(
            P0,
            Zone::Battlefield,
            &["Test Opal Mox", "Test Steel Rock", "Test Bauble"],
        );
        if let Some(r) = rule_card {
            sc.card(P1, Zone::Battlefield, r);
        }
        sc.card(P0, Zone::Hand, "Test Two Drop");
        let s = Script::new(sc.build());
        assert_eq!(offers_mana(&s, "Test Opal Mox"), allowed, "{rule_card:?}");
        assert_eq!(offers_mana(&s, "Test Steel Rock"), allowed, "{rule_card:?}");
        assert_eq!(s.can_cast("Test Two Drop"), allowed, "{rule_card:?}");
    }
}

// CR 601.3 (D-109): "you can't cast creature spells" — the Cave's mana floating doesn't make
// an Elf castable, and nothing about paying is asked.
#[test]
fn a_prohibited_spell_is_not_offered_whatever_mana_floats() {
    let golem = rule(
        "Test Steel Golem",
        "Artifact Creature Golem",
        "Mode$ CantBeCast | ValidCard$ Creature | Caster$ You | Description$ Text.",
    );
    let mut sc = scenario(&[CAVE, &golem, &elf()]);
    let cave = sc.card(P0, Zone::Battlefield, "Test Soul Cave");
    sc.card(P0, Zone::Battlefield, "Forest");
    sc.card(P0, Zone::Battlefield, "Test Steel Golem");
    sc.card(P0, Zone::Hand, "Test Elf Scout");
    let mut s = Script::new(chose_type(sc.build(), cave, "Elf"));
    s.tap("Test Soul Cave", ManaType::Green);
    s.tap("Forest", ManaType::Green);
    assert!(!s.can_cast("Test Elf Scout"));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(never_asked_to_spend(&s));
}

// D-109's `CastAsThoughFlash` and a restriction: "spend this mana only to cast a creature
// spell of the chosen type" pays for an Elf cast at instant speed in an opponent's turn, and
// the Elf can't be countered.
#[test]
fn restricted_mana_pays_a_creature_cast_as_though_it_had_flash() {
    let flash = rule(
        "Test Quick Wind",
        "Enchantment",
        "Mode$ CastWithFlash | ValidCard$ Creature | ValidSA$ Spell | Caster$ You | Description$ Text.",
    );
    let e = elf();
    let mut sc = scenario(&[FONT, &flash, &e]);
    let font = sc.card(P0, Zone::Battlefield, "Test Elf Font");
    sc.card(P0, Zone::Battlefield, "Test Quick Wind");
    sc.card(P0, Zone::Hand, "Test Elf Scout");
    sc.turn(P1, engine_core::turn::Step::PrecombatMain);
    let mut s = Script::new(chose_type(sc.build(), font, "Elf"));
    s.pass();
    assert_eq!(s.who(), P0);
    assert!(
        s.can_cast("Test Elf Scout"),
        "flash, and only the Font's mana"
    );
    s.cast("Test Elf Scout").pay();
    assert!(s.st.stack[0].uncounterable);
    settle(&mut s);
    assert!(s.find(P0, Zone::Battlefield, "Test Elf Scout").is_some());
}

// CR 608.2g, 601.2h (D-103 x D-110): a spell cast while another resolves is paid like any
// other — mana spent on it carries its riders (the Path's scry); cast without paying its mana
// cost, no mana is spent: nothing is asked, nothing triggers, the Path's mana keeps floating.
#[test]
fn riders_on_spells_cast_while_resolving() {
    let cue = "Name:Test Call Forth\nManaCost:U\nTypes:Sorcery\n\
        A:SP$ Play | Valid$ Card.Creature+YouOwn | ValidZone$ Hand | Controller$ You | Optional$ True | Amount$ 1 | SpellDescription$ You may cast a creature spell from your hand.\n\
        Oracle:You may cast a creature spell from your hand.";
    let free = "Name:Test Free Call\nManaCost:U\nTypes:Sorcery\n\
        A:SP$ Play | Valid$ Card.Creature+YouOwn | ValidZone$ Hand | WithoutManaCost$ True | Controller$ You | Optional$ True | Amount$ 1 | SpellDescription$ You may cast a creature spell from your hand without paying its mana cost.\n\
        Oracle:You may cast a creature spell from your hand without paying its mana cost.";
    let e = elf();
    for (spell, paid) in [("Test Call Forth", true), ("Test Free Call", false)] {
        let mut sc = scenario(&[PATH, LORD, cue, free, &e]);
        sc.commander(P0, Zone::Command, "Test Elf Lord");
        sc.cards(P0, Zone::Battlefield, &["Test Ancestral Path", "Island"]);
        sc.cards(P0, Zone::Hand, &[spell, "Test Elf Scout"]);
        let mut s = Script::new(sc.build());
        s.tap("Test Ancestral Path", ManaType::Green);
        s.cast(spell).pay().pass_all();
        assert!(
            matches!(s.kind(), ChoiceKind::PlayNow { .. }),
            "{:?}",
            s.kind()
        );
        s.pick(
            "the Elf",
            |s, o| matches!(o, OptionDesc::Card { card } if s.name(*card) == "Test Elf Scout"),
        );
        drive_until(&mut s, |s| s.kind() == ChoiceKind::Priority);
        assert!(never_asked_to_spend(&s));
        assert_eq!(mana_spent_triggers(&s), usize::from(paid), "{spell}");
        assert_eq!(
            s.st.player(P0).rider_mana.len(),
            usize::from(!paid),
            "{spell}"
        );
        settle(&mut s);
        assert!(s.find(P0, Zone::Battlefield, "Test Elf Scout").is_some());
    }
}
