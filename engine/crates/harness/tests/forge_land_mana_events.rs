//! D-413. Invented scripts, see docs/rules-notes/d413-land-mana-events.md.
use card_model::{CardType, Color};
use engine_core::mana::ManaType::{self, Green, Red};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Alpine Horn";
const HORN: &str = "Name:Test Alpine Horn\nManaCost:0\nTypes:Artifact\n\
K:ETBReplacement:Other:Tint\nSVar:Tint:DB$ ChooseColor | Defined$ You | SpellDescription$ Text.\n\
T:Mode$ ManaAdded | ValidSource$ Land | ValidSA$ SpellAbility.ManaAbility | Produced$ ChosenColor | Player$ You | Execute$ Echo | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
T:Mode$ ManaAdded | ValidSource$ Land | ValidSA$ SpellAbility.!ManaAbility | Produced$ ChosenColor | Player$ You | Execute$ Echo | TriggerZones$ Battlefield | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Echo:DB$ Mana | Produced$ Chosen | Amount$ 1\nOracle:As this enters, choose a color. Whenever a land adds mana of the chosen color for you, add one more of that color.";
const SCALE: &str = "Name:Test Mirror Tower\nManaCost:4\nTypes:Artifact\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Repeat | Description$ Text.\n\
SVar:Repeat:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
const GROVE: &str = "Name:Test Grove\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ Combo R G | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CLOVER: &str = "Name:Test Clover\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const CAVE: &str = "Name:Test Cave\nManaCost:no cost\nTypes:Land\nT:Mode$ TapsForMana | ValidCard$ Land | Activator$ You | Execute$ More | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\nSVar:More:DB$ Mana | Produced$ G | Amount$ 2\nOracle:Text.";
const RIDGE: &str = "Name:Test Ridge\nManaCost:no cost\nTypes:Land\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ More | TriggerDescription$ Text.\nSVar:More:DB$ Mana | Produced$ G | Amount$ 2\nOracle:Text.";
const STONE: &str = "Name:Test Rock\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
fn spell(name: &str, price: &str) -> String {
    format!("Name:{name}\nManaCost:{price}\nTypes:Artifact\nOracle:")
}
fn scene(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(cards, &[]),
        413,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
fn choose(s: &mut Script, c: Color) {
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick(
        "chosen color",
        |_, o| matches!(o,OptionDesc::Color{color} if *color==c),
    );
}
fn start(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    choose(&mut s, Color::Green);
    s
}
fn play(s: &mut Script, name: &str) {
    s.pick(
        "play land",
        |s, o| matches!(o,OptionDesc::PlayLand{card} if s.name(*card)==name),
    );
}
fn amount(s: &Script, m: ManaType) -> u32 {
    s.st.player(A).mana_pool.amounts[m.index()]
}
fn bonuses(s: &Script, source: ObjectId) -> usize {
    s.count(|e|matches!(e,Event::ManaAdded{source:Some(id),mana:Green,restricted:false,..}if *id==source))
}
#[test]
fn cr_605_4a_match_the_land_recipient_and_color() {
    let mut sc = scene(&[HORN, STONE]);
    sc.cards(A, Battlefield, &["Test Rock", "Mountain", "Forest"]);
    sc.card(B, Battlefield, "Forest");
    let mut s = start(sc);
    let horn = s.find(A, Battlefield, NAME).unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(horn)).join(" ");
    assert_eq!(text.matches("Whenever a land").count(), 1, "{text}");
    s.tap("Test Rock", Green).tap("Mountain", Red);
    assert_eq!(bonuses(&s, horn), 0);
    s.tap("Forest", Green);
    assert_eq!(amount(&s, Green), 3);
    assert_eq!(bonuses(&s, horn), 1);
    assert!(s.st.stack.is_empty());
    s.pass().tap("Forest", Green);
    assert_eq!(s.st.player(B).mana_pool.total(), 1);
    assert_eq!(bonuses(&s, horn), 1);
}
#[test]
fn cr_603_2c_once_per_production_even_when_multiplied() {
    let five = spell("Test Five", "G G G G G");
    let six = spell("Test Six", "G G G G G G");
    let mut sc = scene(&[HORN, GROVE, SCALE, &five, &six]);
    sc.cards(A, Battlefield, &["Test Mirror Tower", "Test Grove"]);
    sc.cards(A, Hand, &["Test Five", "Test Six"]);
    let mut s = start(sc);
    assert!(s.can_cast("Test Five"));
    assert!(!s.can_cast("Test Six"));
    let horn = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Five")
        .tap("Test Grove", Green)
        .pay()
        .pass_all();
    assert_eq!(bonuses(&s, horn), 1);
    assert!(s.st.player(A).mana_pool.is_empty());
}
#[test]
fn cr_607_2d_each_choice_applies_to_the_full_set_of_types() {
    let mut sc = scene(&[HORN, GROVE]);
    sc.card(A, Battlefield, "Test Grove");
    sc.card(A, Hand, NAME);
    let mut s = start(sc);
    s.cast(NAME).pass_all();
    choose(&mut s, Color::Red);
    s.tap("Test Grove", Red);
    assert_eq!(s.kind(), ChoiceKind::ChooseColor);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("green", |_, o| {
            matches!(o, OptionDesc::Mana { mana: Green })
        });
        assert_eq!((amount(g, Red), amount(g, Green)), (2, 2));
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_608_2h_check_a_sacrificed_land_even_without_a_tap() {
    let pair = spell("Test Pair", "G G");
    for cost in ["T Sac<1/CARDNAME>", "Sac<1/CARDNAME>"] {
        let clover = CLOVER.replace("Cost$ T", &format!("Cost$ {cost}"));
        let mut sc = scene(&[HORN, &clover, &pair]);
        sc.card(A, Battlefield, "Test Clover");
        sc.card(A, Hand, "Test Pair");
        let mut s = start(sc);
        s.cast("Test Pair").pay().pass_all();
        assert!(s.find(A, Graveyard, "Test Clover").is_some());
        assert!(s.st.player(A).mana_pool.is_empty());
    }
}
#[test]
fn cr_605_1b_a_triggered_ability_on_a_land_itself_is_a_new_production() {
    for land in [true, false] {
        let cave = if land {
            CAVE.into()
        } else {
            CAVE.replace("ManaCost:no cost\nTypes:Land", "ManaCost:1\nTypes:Artifact")
        };
        let five = spell("Test Five", "G G G G G");
        let mut sc = scene(&[HORN, &cave, &five]);
        sc.cards(A, Battlefield, &["Test Cave", "Forest"]);
        sc.card(A, Hand, "Test Five");
        let mut s = start(sc);
        assert_eq!(s.can_cast("Test Five"), land);
        let horn = s.find(A, Battlefield, NAME).unwrap();
        s.tap("Forest", Green);
        assert_eq!(amount(&s, Green), if land { 5 } else { 4 });
        assert_eq!(bonuses(&s, horn), if land { 2 } else { 1 });
    }
}
#[test]
fn cr_605_1b_check_a_nonmana_ability_when_it_actually_adds_mana() {
    let mut sc = scene(&[HORN, RIDGE]);
    sc.card(A, Hand, "Test Ridge");
    let mut s = start(sc);
    play(&mut s, "Test Ridge");
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(amount(&s, Green), 0);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(amount(&s, Green), 3);
}

#[test]
fn cr_605_1b_group_a_nonmana_abilitys_chosen_types() {
    let ridge = RIDGE.replace("Produced$ G | Amount$ 2", "Produced$ Combo R G | Amount$ 3");
    let mut sc = scene(&[HORN, &ridge]);
    sc.card(A, Hand, "Test Ridge");
    let mut s = start(sc);
    play(&mut s, "Test Ridge");
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ManaCombination);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Allocate(vec![1, 2]));
        assert_eq!((amount(g, Red), amount(g, Green)), (1, 3));
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_104_4b_a_live_land_repeating_its_own_unconditional_bonus_is_a_draw() {
    let horn = HORN.replace("ManaCost:0\nTypes:Artifact", "ManaCost:no cost\nTypes:Land");
    let mut sc = scene(&[&horn]);
    sc.cards(A, Battlefield, &["Mountain", "Forest"]);
    let mut s = Script::new(sc.build());
    play(&mut s, NAME);
    choose(&mut s, Color::Green);
    let source = s.find(A, Battlefield, NAME).unwrap();
    s.tap("Mountain", Red);
    assert!(!s.st.is_over());
    s.tap("Forest", Green);
    assert!(s.st.is_over());
    assert!(s.st.result.as_ref().unwrap().winner.is_none());
    assert_eq!(bonuses(&s, source), 1);
}
#[test]
fn cr_605_3b_a_sacrificed_bonus_source_cannot_trigger_on_its_own_production() {
    let horn = HORN
        .replace("ManaCost:0\nTypes:Artifact", "ManaCost:no cost\nTypes:Land")
        .replace(
            "Oracle:",
            "A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:",
        );
    let pair = spell("Test Pair", "G G");
    let mut sc = scene(&[&horn, &pair]);
    sc.card(A, Hand, "Test Pair");
    let mut s = Script::new(sc.build());
    play(&mut s, NAME);
    choose(&mut s, Color::Green);
    let source = s.find(A, Battlefield, NAME).unwrap();
    assert!(engine_core::layers::chars(&s.st, source).is(CardType::Land));
    assert!(!s.can_cast("Test Pair"));
    s.tap(NAME, Green);
    assert!(!s.st.is_over());
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(amount(&s, Green), 1);
}
#[test]
fn cr_601_2g_losing_the_bonus_while_paying_removes_it_from_the_plan() {
    let horn = HORN.replace("Types:Artifact", "Types:Creature Beast\nPT:2/2");
    let clover = CLOVER.replace("Cost$ T", "Cost$ T Sac<1/Creature>");
    let pair = spell("Test Pair", "G G");
    let cub = "Name:Test Willow Pup\nManaCost:1\nTypes:Creature Wolf\nPT:1/1\nOracle:";
    for second in [false, true] {
        let mut sc = scene(&[&horn, &clover, &pair, cub]);
        sc.card(A, Battlefield, "Test Clover");
        if second {
            sc.card(A, Battlefield, "Test Willow Pup");
        }
        sc.card(A, Hand, "Test Pair");
        let mut s = start(sc);
        assert_eq!(s.can_cast("Test Pair"), second);
        if second {
            s.cast("Test Pair").tap("Test Clover", Green);
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            assert_eq!(s.options().len(), 1);
            s.respond(Response::Pick(vec![0])).pay().pass_all();
            assert!(s.find(A, Graveyard, "Test Willow Pup").is_some());
            assert!(s.find(A, Battlefield, NAME).is_some());
            assert!(s.st.player(A).mana_pool.is_empty());
        } else {
            s.tap("Test Clover", Green).respond(Response::Pick(vec![0]));
            assert_eq!(amount(&s, Green), 1);
        }
    }
}
#[test]
fn reject_partial_divergent_or_unlinked_triggers() {
    for bad in [
        HORN.replace("ValidSource$ Land", "ValidSource$ Permanent"),
        HORN.replace("Player$ You", "Player$ Opponent"),
        HORN.replace("SpellAbility.!ManaAbility", "SpellAbility.ManaAbility"),
        HORN.replace("Secondary$ True", "Optional$ True"),
        HORN.replace("Amount$ 1", "Amount$ 2"),
        HORN.replace("K:ETBReplacement:Other:Tint\n", ""),
        HORN.replace(
            "ValidSA$ SpellAbility.!ManaAbility",
            "ValidSA$ SpellAbility.!ManaAbility | Condition$ PlayerTurn",
        ),
        HORN.lines()
            .filter(|line| !line.contains("Secondary"))
            .collect::<Vec<_>>()
            .join("\n"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2390. CR 605.1b. A mana-added trigger qualifies in a library.
// A replacement doubling mana production is not a triggered ability.
#[test]
fn a_mana_ability_search_finds_the_land_mana_trigger_but_not_a_replacement() {
    use engine_core::zones::Zone::Library;
    let seek = "Name:Test Alpine Route\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Artifact.hasManaAbility,Land.Basic | ChangeNum$ 1 | ShuffleNonMandatory$ True | SpellDescription$ Text.\n\
        Oracle:Search your library. Reveal that card, then shuffle.";
    let mut sc = scene(&[HORN, SCALE, seek]);
    sc.card(A, Hand, "Test Alpine Route");
    let horn = sc.card(A, Library, NAME);
    let replacement = sc.card(A, Library, "Test Mirror Tower");
    let mut s = Script::new(sc.build());
    s.cast("Test Alpine Route").pay().pass_all();
    assert!(
        !s.options()
            .contains(&OptionDesc::Card { card: replacement })
    );
    s.pick("trigger", |_, o| *o == OptionDesc::Card { card: horn });
    assert_eq!(
        s.st.zones
            .list(Hand, A)
            .iter()
            .filter(|&&id| s.name(id) == NAME)
            .count(),
        2
    );
}
