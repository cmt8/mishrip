//! Triggered mana abilities and reflected colors (D-102, part 2). Invented cards in Forge's
//! format. Rules text: docs/rules-notes/d102-what-mana-abilities-make.md (CR 605.1b, 605.4a,
//! 605.5a, 106.12, 106.12a, 607.2d).

use card_model::{Chosen, Color};
use engine_core::client::{EventView, Seat};
use engine_core::events::Event;
use engine_core::mana::ManaType;
use engine_core::testing::Scenario;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 67);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc
}

fn pool(s: &Script, p: PlayerId, t: ManaType) -> u32 {
    s.st.player(p).mana_pool.amounts[t.index()]
}

fn creature(name: &str, cost: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:Creature Human\nPT:2/2\nOracle:")
}

fn chose(mut st: GameState, id: ObjectId, c: Color) -> GameState {
    st.objects.get_mut(&id).unwrap().chosen = vec![Chosen::Color(c)];
    st
}

const GROWTH: &str = "Name:Test Growth Aura\nManaCost:G\nTypes:Enchantment Aura\nK:Enchant:Land\n\
    T:Mode$ TapsForMana | ValidCard$ Card.AttachedBy | Execute$ TrigMana | Static$ True | TriggerDescription$ Whenever enchanted land is tapped for mana, its controller adds an additional {G}.\n\
    SVar:TrigMana:DB$ Mana | Produced$ G | Amount$ 1 | Defined$ TriggeredCardController\n\
    Oracle:Enchant land\\nWhenever enchanted land is tapped for mana, its controller adds an additional {G}.";

// CR 605.1b, 605.4a, 106.12a (2026-11-06): "Whenever enchanted land is tapped for mana, its
// controller adds an additional {G}" is a mana ability: it resolves right after the land's
// ability — no stack. One Forest pays {G}{G}, and the payment planner knows it. Every seat is
// told whose ability added what (`ManaAdded::source`).
#[test]
fn cr_605_4a_an_additional_mana() {
    let duo = creature("Test Double Green", "G G");
    let mut sc = scenario(&[GROWTH, &duo]);
    let forest = sc.card(P0, Zone::Battlefield, "Forest");
    let aura = sc.card(P0, Zone::Battlefield, "Test Growth Aura");
    sc.attach(aura, forest);
    sc.card(P0, Zone::Hand, "Test Double Green");
    sc.turn(P0, engine_core::turn::Step::PrecombatMain);
    let start = sc.build();
    let mut s = Script::new(start.clone());
    assert!(
        s.can_cast("Test Double Green"),
        "the planner counts the extra {{G}}"
    );
    s.tap("Forest", ManaType::Green);
    assert_eq!(pool(&s, P0, ManaType::Green), 2);
    assert!(s.st.stack.is_empty(), "no stack (605.4a)");
    let theirs = EventView::new(&start, Seat::Player(P1)).redact(&s.events);
    let from_aura = theirs.iter().any(|e| {
        matches!(e, Event::ManaAdded { player, source: Some(src), .. } if *player == P0 && *src == aura)
    });
    assert!(from_aura, "the opponent is told the Aura added it");
    s.cast("Test Double Green").pay().pass_all();
    assert!(s.find(P0, Zone::Battlefield, "Test Double Green").is_some());
}

const GHAST: &str = "Name:Test Swamp Ghast\nManaCost:3 B\nTypes:Creature Spirit\nPT:2/2\n\
    T:Mode$ TapsForMana | ValidCard$ Swamp | Activator$ You | Execute$ TrigMana | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Whenever you tap a Swamp for mana, add an additional {B}.\n\
    SVar:TrigMana:DB$ Mana | Produced$ B | Amount$ 1\n\
    Oracle:Whenever you tap a Swamp for mana, add an additional {B}.";

/// (A card with the Swamp subtype, so the test library knows the word.)
const MARSH: &str = "Name:Test Marsh\nManaCost:no cost\nTypes:Land Swamp\nOracle:";

// CR 106.12a, 605.1b: "Whenever you tap a Swamp for mana" — your Swamps only; the opponent's
// don't trigger it.
#[test]
fn cr_106_12a_whenever_you_tap() {
    let mut sc = scenario(&[GHAST, MARSH]);
    sc.card(P0, Zone::Battlefield, "Test Swamp Ghast");
    sc.card(P0, Zone::Battlefield, "Swamp");
    sc.card(P1, Zone::Battlefield, "Swamp");
    let mut s = Script::new(sc.build());
    s.tap("Swamp", ManaType::Black);
    assert_eq!(pool(&s, P0, ManaType::Black), 2);
    // P1 taps their own Swamp on their turn: one {B}.
    let mut sc = scenario(&[GHAST, MARSH]);
    sc.card(P0, Zone::Battlefield, "Test Swamp Ghast");
    sc.card(P1, Zone::Battlefield, "Swamp");
    sc.turn(P1, engine_core::turn::Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.tap("Swamp", ManaType::Black);
    assert_eq!(pool(&s, P1, ManaType::Black), 1, "the Ghast is P0's");
}

const DICTATE: &str = "Name:Test Dictate\nManaCost:3 G G\nTypes:Enchantment\n\
    T:Mode$ TapsForMana | ValidCard$ Land | Execute$ TrigMana | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Whenever a player taps a land for mana, that player adds one mana of any type that land produced.\n\
    SVar:TrigMana:DB$ ManaReflected | ColorOrType$ Type | ReflectProperty$ Produced | Defined$ TriggeredActivator\n\
    Oracle:Whenever a player taps a land for mana, that player adds one mana of any type that land produced.";
const BOUNCE: &str = "Name:Test Bounce Land\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Mana | Cost$ T | Produced$ W U | SpellDescription$ Add {W}{U}.\nOracle:{T}: Add {W}{U}.";

// CR 106.12a: "one mana of any type that land produced" — the type it made; a land that made
// {W}{U} makes the player choose one of the two. Every player's lands trigger it, and "that
// player" adds it.
#[test]
fn cr_106_12a_any_type_that_land_produced() {
    let mut sc = scenario(&[DICTATE, BOUNCE]);
    sc.card(P0, Zone::Battlefield, "Test Dictate");
    sc.card(P0, Zone::Battlefield, "Island");
    sc.card(P0, Zone::Battlefield, "Test Bounce Land");
    sc.card(P1, Zone::Battlefield, "Mountain");
    let mut s = Script::new(sc.build());
    s.tap("Island", ManaType::Blue);
    assert_eq!(pool(&s, P0, ManaType::Blue), 2);
    s.tap("Test Bounce Land", ManaType::White);
    assert_eq!(s.kind(), ChoiceKind::ChooseColor, "which of the two types");
    let opts: Vec<ManaType> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Mana { mana } => Some(*mana),
            _ => None,
        })
        .collect();
    assert_eq!(opts, [ManaType::White, ManaType::Blue]);
    s.pick("white", |_, o| {
        matches!(
            o,
            OptionDesc::Mana {
                mana: ManaType::White
            }
        )
    });
    assert_eq!(
        (pool(&s, P0, ManaType::White), pool(&s, P0, ManaType::Blue)),
        (2, 3)
    );
}

const FERTILE: &str = "Name:Test Fertile Aura\nManaCost:1 G\nTypes:Enchantment Aura\nK:Enchant:Land\n\
    T:Mode$ TapsForMana | ValidCard$ Card.AttachedBy | Execute$ TrigMana | Static$ True | TriggerDescription$ Whenever enchanted land is tapped for mana, its controller adds an additional one mana of any color.\n\
    SVar:TrigMana:DB$ Mana | Produced$ Any | Amount$ 1 | Defined$ TriggeredCardController\n\
    Oracle:Enchant land\\nWhenever enchanted land is tapped for mana, its controller adds an additional one mana of any color.";

// CR 605.4a: the extra mana's color is chosen as the triggered ability resolves; while paying,
// only a color that keeps the cost payable is offered (here only {R} pays — chosen for them).
#[test]
fn cr_605_4a_a_color_chosen_as_it_resolves() {
    let gr = creature("Test Green Red", "G R");
    let mut sc = scenario(&[FERTILE, &gr]);
    let forest = sc.card(P0, Zone::Battlefield, "Forest");
    let aura = sc.card(P0, Zone::Battlefield, "Test Fertile Aura");
    sc.attach(aura, forest);
    sc.card(P0, Zone::Hand, "Test Green Red");
    sc.turn(P0, engine_core::turn::Step::PrecombatMain);
    let st = sc.build();
    let mut s = Script::new(st.clone());
    s.tap("Forest", ManaType::Green);
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseColor,
        "with priority: any color"
    );
    assert_eq!(s.options().len(), 5);
    let mut s = Script::new(st);
    assert!(s.can_cast("Test Green Red"));
    s.cast("Test Green Red").pay().pass_all();
    assert!(s.find(P0, Zone::Battlefield, "Test Green Red").is_some());
}

const SPRAWL: &str = "Name:Test Sprawl Aura\nManaCost:G\nTypes:Enchantment Aura\nK:Enchant:Land\n\
    K:ETBReplacement:Other:ChooseColor\n\
    SVar:ChooseColor:DB$ ChooseColor | Defined$ You | SpellDescription$ As CARDNAME enters, choose a color.\n\
    T:Mode$ TapsForMana | ValidCard$ Card.AttachedBy | TriggerZones$ Battlefield | Execute$ TrigMana | Static$ True | TriggerDescription$ Whenever enchanted land is tapped for mana, its controller adds an additional one mana of the chosen color.\n\
    SVar:TrigMana:DB$ Mana | Produced$ Chosen | Defined$ TriggeredCardController\n\
    Oracle:Enchant land\\nAs this Aura enters, choose a color.\\nWhenever enchanted land is tapped for mana, its controller adds an additional one mana of the chosen color.";

// CR 607.2d: "one mana of the chosen color" — the Aura's choice.
#[test]
fn cr_607_2d_the_auras_chosen_color() {
    let mut sc = scenario(&[SPRAWL]);
    let forest = sc.card(P0, Zone::Battlefield, "Forest");
    let aura = sc.card(P0, Zone::Battlefield, "Test Sprawl Aura");
    sc.attach(aura, forest);
    let mut s = Script::new(chose(sc.build(), aura, Color::Blue));
    s.tap("Forest", ManaType::Green);
    assert_eq!(
        (pool(&s, P0, ManaType::Green), pool(&s, P0, ManaType::Blue)),
        (1, 1)
    );
}

const AMBER: &str = "Name:Test Amber Mox\nManaCost:0\nTypes:Legendary Artifact\n\
    A:AB$ ManaReflected | Cost$ T | ColorOrType$ Color | Valid$ Creature.Legendary+YouCtrl,Planeswalker.Legendary+YouCtrl | ReflectProperty$ Is | SpellDescription$ Add one mana of any color among legendary creatures and planeswalkers you control.\n\
    Oracle:{T}: Add one mana of any color among legendary creatures and planeswalkers you control.";

// "Add one mana of any color among legendary creatures and planeswalkers you control": the
// colors they have now; with none, no mana.
#[test]
fn a_color_among_permanents() {
    let hero = "Name:Test Green Hero\nManaCost:G\nTypes:Legendary Creature Elf\nPT:1/1\nOracle:";
    let mut sc = scenario(&[AMBER, hero]);
    let mox = sc.card(P0, Zone::Battlefield, "Test Amber Mox");
    let s = Script::new(sc.build());
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o, OptionDesc::TapForMana { source, .. } if *source == mox))
    );
    let mut sc = scenario(&[AMBER, hero]);
    let mox = sc.card(P0, Zone::Battlefield, "Test Amber Mox");
    sc.card(P0, Zone::Battlefield, "Test Green Hero");
    let s = Script::new(sc.build());
    let offered: Vec<ManaType> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == mox => Some(*mana),
            _ => None,
        })
        .collect();
    assert_eq!(offered, [ManaType::Green]);
}

// CR 605.5a, invariant 15: what isn't a mana ability, or isn't built, is named.
#[test]
fn what_is_not_built_is_named() {
    let ordinary = "Name:Test Mana Barbs\nManaCost:3 R\nTypes:Enchantment\n\
        T:Mode$ TapsForMana | ValidCard$ Land.YouCtrl | Execute$ TrigDmg | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
        SVar:TrigDmg:DB$ DealDamage | Defined$ TriggeredActivator | NumDmg$ 1\nOracle:Text.";
    assert!(
        forge_test_blockers(ordinary)
            .iter()
            .any(|b| b.contains("trig:TapsForMana"))
    );
    let typed = "Name:Test Typed Trigger\nManaCost:3 R\nTypes:Enchantment\n\
        T:Mode$ TapsForMana | ValidCard$ Permanent | Produced$ W | Execute$ TrigMana | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
        SVar:TrigMana:DB$ Mana | Produced$ C\nOracle:Text.";
    assert!(
        forge_test_blockers(typed)
            .iter()
            .any(|b| b.contains("TapsForMana.Produced"))
    );
    let counted = "Name:Test Counted Trigger\nManaCost:3 R\nTypes:Enchantment\n\
        T:Mode$ TapsForMana | ValidCard$ Land | Execute$ TrigMana | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
        SVar:TrigMana:DB$ Mana | Produced$ R | Amount$ X\nSVar:X:Count$Valid Creature.YouCtrl\nOracle:Text.";
    assert!(
        forge_test_blockers(counted)
            .iter()
            .any(|b| b.contains("trig:TapsForMana counted"))
    );
}

// CR 106.12a, 605.4a: a land that sacrifices itself as part of the cost (paid before the
// ability resolves) still "is tapped for mana" as it resolves — the triggered mana ability
// sees it as it was (found when it was activated). Found by the forge-4p soak.
#[test]
fn cr_106_12a_a_land_that_sacrifices_itself() {
    let gone = "Name:Test Spent Land\nManaCost:no cost\nTypes:Land\n\
        A:AB$ Mana | Cost$ T PayLife<1> Sac<1/CARDNAME> | Produced$ G G | SpellDescription$ Add {G}{G}.\n\
        Oracle:{T}, Pay 1 life, Sacrifice this land: Add {G}{G}.";
    let mut sc = scenario(&[DICTATE, gone]);
    sc.card(P0, Zone::Battlefield, "Test Dictate");
    sc.card(P0, Zone::Battlefield, "Test Spent Land");
    let mut s = Script::new(sc.build());
    s.tap("Test Spent Land", ManaType::Green);
    while s.kind() != ChoiceKind::Priority {
        let first = s.options()[0].clone();
        s.pick("first", |_, o| *o == first);
    }
    assert_eq!(pool(&s, P0, ManaType::Green), 3, "{{G}}{{G}} and one more");
    assert!(s.find(P0, Zone::Battlefield, "Test Spent Land").is_none());
}

const DIVIDE: &str = "Name:Test Divide\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Mana | Cost$ 1 T | Produced$ R W | SpellDescription$ Add {R}{W}.\nOracle:{1}, {T}: Add {R}{W}.";
const IDOL: &str = "Name:Test Four Idol\nManaCost:4\nTypes:Artifact\nOracle:";

// CR 605.3b, 605.4a, 106.12a (D-102): a mana ability that costs mana and makes fixed types
// ("{1}, {T}: Add {R}{W}"), tapped while a land's tapping for mana adds one more of a type it
// produced, while paying a cost the extra mana is needed for. The extra is counted when the
// ability was offered (`ManaWay::same`), so it must be counted too as the ability resolves
// and the type of each further mana it makes is checked against the cost — else no type
// "keeps the cost payable" (the D-108 heuristic soak's seed-50 panic, in
// `ManaStage::Types`). {4}: the Plains makes {W}+{W}, one of them pays for the Divide, which
// makes {R}{W} and one more {R} or {W}.
#[test]
fn cr_605_4a_extra_mana_counted_while_a_mana_ability_resolves() {
    let mut sc = scenario(&[DICTATE, DIVIDE, IDOL]);
    sc.turn(P0, engine_core::turn::Step::PrecombatMain);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Dictate", "Plains", "Test Divide"],
    );
    let idol = sc.card(P0, Zone::Hand, "Test Four Idol");
    let mut s = Script::new(sc.build());
    s.cast("Test Four Idol");
    s.tap("Plains", ManaType::White);
    while s.kind() != ChoiceKind::Priority {
        let i = s
            .options()
            .iter()
            .position(|o| matches!(o, OptionDesc::TapForMana { .. }))
            .unwrap_or(0);
        s.respond(engine_core::Response::Pick(vec![i]));
    }
    s.pass_all();
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .any(|&id| s.name(id) == "Test Four Idol")
    );
    assert!(!s.st.objects.contains_key(&idol), "cast");
}

// D-405. See docs/rules-notes/d405-triggered-mana-types.md.
const TOWER: &str = "Name:Test Glass Tower\nManaCost:3\nTypes:Artifact\n\
    T:Mode$ TapsForMana | ValidCard$ Permanent | Activator$ You | Produced$ C | Execute$ More | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
    SVar:More:DB$ Mana | Produced$ C\nOracle:Text.";
const PENDANT: &str = "Name:Test Pendant\nManaCost:0\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ T | Produced$ Combo C G | SpellDescription$ Text.\nOracle:Text.";
const PRIZE: &str = "Name:Test Glass Prize\nManaCost:C C\nTypes:Artifact\nOracle:Text.";

#[test]
fn cr_106_12a_only_the_matching_output_in_the_payment_planner() {
    let other = creature("Test Mixed", "C G");
    let mut sc = scenario(&[TOWER, PENDANT, PRIZE, &other]);
    sc.cards(P0, Zone::Battlefield, &["Test Glass Tower", "Test Pendant"]);
    sc.cards(P0, Zone::Hand, &["Test Glass Prize", "Test Mixed"]);
    sc.turn(P0, engine_core::turn::Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Glass Prize"));
    assert!(!s.can_cast("Test Mixed"));
    let mut separate = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    separate.tap("Test Pendant", ManaType::Green);
    assert_eq!(separate.st.player(P0).mana_pool.total(), 1);
    assert_eq!(pool(&separate, P0, ManaType::Colorless), 0);
    s.cast("Test Glass Prize");
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::TapForMana {
            mana: ManaType::Green,
            ..
        }
    )));
    s.tap("Test Pendant", ManaType::Colorless).pass_all();
    assert!(s.find(P0, Zone::Battlefield, "Test Glass Prize").is_some());
    assert_eq!(s.st.player(P0).mana_pool.total(), 0);
}

#[test]
fn cr_605_4a_match_the_whole_bundle_once_including_its_last_unit() {
    for output in ["G C C", "G G"] {
        let pendant = PENDANT.replace("Combo C G", output);
        let mut sc = scenario(&[TOWER, &pendant]);
        let tower = sc.card(P0, Zone::Battlefield, "Test Glass Tower");
        sc.card(P0, Zone::Battlefield, "Test Pendant");
        let mut s = Script::new(sc.build());
        s.tap("Test Pendant", ManaType::Green);
        assert!(s.st.stack.is_empty());
        let produced = output.contains('C');
        assert_eq!(
            pool(&s, P0, ManaType::Colorless),
            if produced { 3 } else { 0 }
        );
        assert_eq!(
            s.count(|e| matches!(e,Event::ManaAdded{source:Some(src),..} if *src==tower)),
            usize::from(produced)
        );
    }
}

#[test]
fn cr_106_12a_chosen_color_for_each_players_basic_lands() {
    let stone = "Name:Test Harvest Stone\nManaCost:3\nTypes:Artifact\n\
        K:ETBReplacement:Other:ChooseColor\nSVar:ChooseColor:DB$ ChooseColor | Defined$ You | SpellDescription$ Text.\n\
        T:Mode$ TapsForMana | ValidCard$ Land.Basic | Produced$ ChosenColor | Execute$ More | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
        SVar:More:DB$ Mana | Produced$ Chosen | Defined$ TriggeredCardController\nOracle:As this enters, choose a color. Whenever a basic land produces the chosen color, its controller adds one more of that color.";
    let mut sc = scenario(&[stone]);
    let id = sc.card(P1, Zone::Battlefield, "Test Harvest Stone");
    sc.cards(P0, Zone::Battlefield, &["Forest", "Island"]);
    let mut s = Script::new(chose(sc.build(), id, Color::Green));
    s.tap("Forest", ManaType::Green)
        .tap("Island", ManaType::Blue);
    assert_eq!(pool(&s, P0, ManaType::Green), 2);
    assert_eq!(pool(&s, P0, ManaType::Blue), 1);
    assert_eq!(s.st.player(P1).mana_pool.total(), 0);
}

#[test]
fn cr_605_4a_match_a_later_color_choice_and_preserve_the_outer_cost() {
    let pendant = PENDANT.replace("Combo C G", "Combo C G | Amount$ 2");
    let mixed = creature("Test Mixed Gem", "C C G");
    let mut sc = scenario(&[TOWER, &pendant, &mixed]);
    sc.cards(P0, Zone::Battlefield, &["Test Glass Tower", "Test Pendant"]);
    sc.card(P0, Zone::Hand, "Test Mixed Gem");
    sc.turn(P0, engine_core::turn::Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Mixed Gem"));
    let mut pay = Script::new(s.st.clone());
    pay.cast("Test Mixed Gem")
        .tap("Test Pendant", ManaType::Colorless)
        .pass_all();
    assert!(pay.find(P0, Zone::Battlefield, "Test Mixed Gem").is_some());
    assert_eq!(pay.st.player(P0).mana_pool.total(), 0);
    s.tap("Test Pendant", ManaType::Green);
    assert_eq!(s.kind(), ChoiceKind::ChooseColor);
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("colorless", |_, o| {
            *o == OptionDesc::Mana {
                mana: ManaType::Colorless,
            }
        });
        assert_eq!(pool(g, P0, ManaType::Colorless), 2);
        assert_eq!(pool(g, P0, ManaType::Green), 1);
    }
    assert_eq!(harness::save_json(&s.st), harness::save_json(&replay.st));
}

// D-2389. CR 105.3, 303.4e, 605.4a, 607.2d and 613.1e.
fn tinted_sprawl() -> String {
    SPRAWL.replace("ManaCost:G","ManaCost:0").replace("T:Mode$ TapsForMana","S:Mode$ Continuous | AffectedDefined$ AttachedBy Self | SetColor$ ChosenColor | Description$ Text.\nT:Mode$ TapsForMana")
}
#[test]
fn the_later_aura_sets_color_but_both_add_their_own_mana() {
    use engine_core::{layers::chars, turn::Step, zones::Zone::*};
    let three = creature("Test Full Palette", "G U R");
    let mut sc = scenario(&[&tinted_sprawl(), &three]);
    sc.turn(P0, Step::PrecombatMain);
    let forest = sc.card(P0, Battlefield, "Forest");
    sc.cards(
        P0,
        Hand,
        &["Test Sprawl Aura", "Test Sprawl Aura", "Test Full Palette"],
    );
    let mut s = Script::new(sc.build());
    for color in [Color::Blue, Color::Red] {
        assert!(!s.can_cast("Test Full Palette"));
        s.cast("Test Sprawl Aura")
            .target_object(forest)
            .pay()
            .pass_all();
        assert_eq!(s.options().len(), 5);
        s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
        s.pick("color", |_, o| *o == OptionDesc::Color { color });
        assert_eq!(chars(&s.st, forest).colors, [color]);
    }
    s.cast("Test Full Palette").tap("Forest", ManaType::Green);
    assert_eq!(s.st.stack.len(), 1);
    let spell = s.st.stack[0].id;
    assert_eq!(s.st.object(spell).spent_to_cast.total(), 3);
    s.pass_all();
    assert!(s.find(P0, Battlefield, "Test Full Palette").is_some());
}
#[test]
fn the_chosen_color_comes_from_the_aura_and_the_bonus_goes_to_the_land_controller() {
    for selected in [false, true] {
        let mut sc = scenario(&[&tinted_sprawl()]);
        let land = sc.card(P0, Zone::Battlefield, "Forest");
        let aura = sc.card(P1, Zone::Battlefield, "Test Sprawl Aura");
        sc.attach(aura, land);
        let st = sc.build();
        let mut s = Script::new(if selected {
            chose(st, aura, Color::Blue)
        } else {
            st
        });
        let text = card_model::describe::rules_text(s.st.card_def(aura)).join(" ");
        assert!(
            text.contains("Enchanted land is the chosen color"),
            "{text}"
        );
        assert_eq!(
            engine_core::layers::chars(&s.st, land)
                .colors
                .contains(&Color::Blue),
            selected
        );
        s.tap("Forest", ManaType::Green);
        assert_eq!(pool(&s, P0, ManaType::Green), 1);
        assert_eq!(pool(&s, P0, ManaType::Blue), u32::from(selected));
        assert_eq!(pool(&s, P1, ManaType::Blue), 0);
    }
}
