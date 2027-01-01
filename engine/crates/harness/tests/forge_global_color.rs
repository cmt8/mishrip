//! D-2544. Linked color in layer five, in play and across zone changes.
use card_model::{
    ChoiceOf,
    Color::{self, *},
    ColorCount, Selector,
    describe::rules_text,
};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    client::Seat,
    layers::{chars, chars_as},
    seat_view, targeting,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tint Lens";
const LENS: &str = "Name:Test Tint Lens
ManaCost:0
Types:Artifact
K:ETBReplacement:Other:Hue
SVar:Hue:DB$ ChooseColor | Defined$ You | SpellDescription$ Text.
S:Mode$ Continuous | AffectedZone$ All | Affected$ Card | AddColor$ ChosenColor | Description$ Text.
Oracle:As this artifact enters, choose a color. Cards also have the chosen color.";
const CREATURE: &str = "Name:Test Lamp\nManaCost:0\nTypes:Creature Construct\nPT:1/2\nOracle:Text.";
const MODAL: &str = "Name:Test Window\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Window Light\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const RED: &str =
    "Name:Test Sunrise\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const BLUE: &str = "Name:Test Indigo Sky\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature | SetColor$ Blue | Description$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Twin\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Break Glass\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const WATCH:&str="Name:Test Amber Bell
ManaCost:2
Types:Enchantment
R:Event$ Moved | ValidCard$ Creature.Red | Destination$ Battlefield | ReplaceWith$ Tap | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.
SVar:Tap:DB$ Tap | ETB$ True | Defined$ ReplacedCard
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Red | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.
SVar:Gain:DB$ GainLife | LifeAmount$ 3
Oracle:Text.";
fn start() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[LENS, CREATURE, RED, MODAL, BLUE, COPY, REMOVE, WATCH],
            &[],
        ),
        2544,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 4);
    }
    let id = sc.card(A, Hand, NAME);
    let text = rules_text(sc.st.card_def(id)).join(" ");
    assert!(
        text.contains("chosen color") && text.contains("spells") && text.contains("cards"),
        "{text}"
    );
    sc
}
fn add(g: &mut Script, color: Color) {
    g.cast(NAME).pay().pass_all();
    assert!(matches!(
        g.kind(),
        ChoiceKind::Choose {
            what: ChoiceOf::Color,
            ..
        }
    ));
    assert_eq!(g.options().len(), 5);
    g.st = load_json(&save_json(&g.st)).unwrap();
    g.pick("color", |_, o| *o == OptionDesc::Color { color });
}
fn colors(g: &Script, id: ObjectId, cs: &[Color]) {
    let mut expected = cs.to_vec();
    expected.sort();
    assert_eq!(
        chars(&g.st, id).colors,
        expected,
        "{} {:?}",
        g.name(id),
        g.st.object(id).zone
    );
}
#[test]
fn all_zones_and_an_alternate_face_use_the_same_color_without_exposing_hidden_cards() {
    let mut sc = start();
    let window = sc.card(A, Hand, "Test Window");
    let hand = sc.card(B, Hand, "Test Sunrise");
    let other = sc.card(B, Graveyard, "Test Sunrise");
    let exiled = sc.card(B, Exile, "Test Sunrise");
    let creature = sc.card(A, Battlefield, "Test Lamp");
    let commander = sc.card(B, Command, "Test Lamp");
    let card = sc.card(B, Library, "Test Lamp");
    sc.card(A, Hand, "Test Break Glass");
    let mut g = Script::new(sc.build());
    add(&mut g, White);
    for id in [creature, commander, card, window] {
        colors(&g, id, &[White]);
    }
    for id in [hand, other, exiled] {
        colors(&g, id, &[Red, White]);
    }
    assert_eq!(chars_as(&g.st, window, 1).colors, [White, Green]);
    assert!(!targeting::card_matches_as(
        &g.st,
        window,
        1,
        &Selector {
            color_count: Some(ColorCount::Monocolored),
            ..Selector::default()
        }
    ));
    assert!(targeting::card_matches(
        &g.st,
        card,
        &Selector {
            colors: vec![White],
            ..Selector::default()
        }
    ));
    let view = seat_view(&g.st, Seat::Player(B));
    assert_eq!(view.hand[0].colors, [White, Red]);
    assert!(seat_view(&g.st, Seat::Spectator).revealed.is_empty());
    assert!(
        seat_view(&g.st, Seat::Player(A)).players[B.index()]
            .hand
            .is_none()
    );
    g.cast("Test Break Glass").target(NAME).pay().pass_all();
    for id in [creature, commander, card, window] {
        colors(&g, id, &[]);
    }
    for id in [hand, other, exiled] {
        colors(&g, id, &[Red]);
    }
    assert_eq!(chars_as(&g.st, window, 1).colors, [Green]);
}
#[test]
fn each_choice_is_linked_to_its_source_and_obeys_timestamp_order() {
    let mut sc = start();
    let id = sc.card(B, Battlefield, "Test Lamp");
    let red = sc.card(B, Graveyard, "Test Sunrise");
    sc.cards(A, Hand, &[NAME, "Test Indigo Sky", "Test Break Glass"]);
    let mut g = Script::new(sc.build());
    add(&mut g, Red);
    let first = g.find(A, Battlefield, NAME).unwrap();
    colors(&g, id, &[Red]);
    colors(&g, red, &[Red]);
    g.cast("Test Indigo Sky").pay().pass_all();
    colors(&g, id, &[Blue]);
    add(&mut g, White);
    colors(&g, id, &[Blue, White]);
    colors(&g, red, &[Red, White]);
    colors(&g, first, &[White, Red]);
    let second =
        g.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&c| g.name(c) == NAME && c != first)
            .unwrap();
    g.cast("Test Break Glass")
        .target_object(second)
        .pay()
        .pass_all();
    colors(&g, id, &[Blue]);
    colors(&g, red, &[Red]);
    colors(&g, first, &[Red]);
}
#[test]
fn source_changes_both_entry_replacements_and_triggers() {
    let mut sc = start();
    sc.card(B, Battlefield, "Test Amber Bell");
    sc.card(A, Hand, "Test Lamp");
    let mut g = Script::new(sc.build());
    add(&mut g, Red);
    g.cast("Test Lamp").pay().pass_all();
    let lamp = g.find(A, Battlefield, "Test Lamp").unwrap();
    assert!(g.st.object(lamp).tapped);
    assert_eq!(g.st.stack.len(), 1);
    g.pass_all();
    assert_eq!(g.st.player(B).life, 43);
}
#[test]
fn both_the_spell_and_its_copy_are_affected() {
    let mut sc = start();
    sc.cards(A, Hand, &["Test Sunrise", "Test Twin"]);
    sc.card(A, Battlefield, "Mountain");
    let mut g = Script::new(sc.build());
    add(&mut g, Green);
    g.cast("Test Sunrise").pay();
    g.cast("Test Twin").target("Test Sunrise").pay().pass_all();
    assert_eq!(g.st.stack.len(), 2);
    for spell in &g.st.stack {
        colors(&g, spell.id, &[Red, Green]);
    }
    assert_eq!(
        g.st.stack
            .iter()
            .filter(|entry| g.st.object(entry.id).spell_copy)
            .count(),
        1
    );
    g.pass_all().pass_all();
    assert_eq!(g.st.player(A).life, 44);
}
#[test]
fn no_link_or_a_different_affected_group_is_rejected() {
    for text in [
        LENS.replace("K:ETBReplacement:Other:Hue\n", ""),
        LENS.replace("AffectedZone$ All", "AffectedZone$ Hand"),
        LENS.replace("Affected$ Card", "Affected$ Creature"),
        LENS.replace(
            "AddColor$ ChosenColor",
            "AddColor$ ChosenColor | SetColor$ Red",
        ),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

// D-2389. CR 105.3. A color setting replaces prior colors in
// timestamp order within layer five. It affects only the stated set.
#[test]
fn linked_color_settings_affect_the_source_or_nonland_permanents() {
    let tint = |scope: &str| {
        LENS.replace(
            "AffectedZone$ All | Affected$ Card | AddColor",
            &format!("{scope} | SetColor"),
        )
    };
    let self_color = tint("AffectedDefined$ Self");
    let sky = tint("Affected$ Permanent.nonLand").replace(NAME, "Test Tint Sky");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&self_color, &sky, CREATURE, RED], &[]),
        2389,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.cards(A, Hand, &[NAME, "Test Tint Sky", "Test Lamp"]);
    let land = sc.card(B, Battlefield, "Forest");
    let hand = sc.card(B, Hand, "Test Sunrise");
    let other = sc.card(B, Battlefield, "Test Lamp");
    let mut s = Script::new(sc.build());
    add(&mut s, Green);
    let lens = s.find(A, Battlefield, NAME).unwrap();
    colors(&s, lens, &[Green]);
    colors(&s, other, &[]);
    s.cast("Test Tint Sky").pay().pass_all();
    s.pick("blue", |_, o| *o == OptionDesc::Color { color: Blue });
    colors(&s, lens, &[Blue]);
    colors(&s, other, &[Blue]);
    colors(&s, land, &[]);
    colors(&s, hand, &[Red]);
    s.cast("Test Lamp").pay().pass_all();
    colors(&s, s.find(A, Battlefield, "Test Lamp").unwrap(), &[Blue]);
    for bad in [
        self_color.replace("K:ETBReplacement:Other:Hue\n", ""),
        self_color.replace(
            "AffectedDefined$ Self",
            "AffectedDefined$ Self | AffectedZone$ All",
        ),
        sky.replace(
            "SetColor$ ChosenColor",
            "SetColor$ ChosenColor | AddColor$ Red",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
