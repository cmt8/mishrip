//! D-206. Tokens whose power and toughness the creating effect defines.
//! See docs/rules-notes/d206-sized-tokens.md.

use card_model::{CounterKind, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, step};
use harness::script::Script;
use harness::{forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOKENS: [(&str, &str); 2] = [
    (
        "test_bird",
        "Name:Test Skylark\nManaCost:no cost\nTypes:Creature Bird\nColors:blue\nPT:*/*\nK:Flying\nOracle:Flying",
    ),
    (
        "test_bear",
        "Name:Test Cub\nManaCost:no cost\nTypes:Creature Bear\nColors:green\nPT:1/2\nOracle:",
    ),
];
const NEST: &str = "Name:Test Nest\nManaCost:X\nTypes:Sorcery\n\
    A:SP$ Token | TokenScript$ test_bird | TokenPower$ X | TokenToughness$ X | SpellDescription$ Text.\n\
    SVar:X:Count$xPaid\nOracle:Text.";
const COPY: &str = "Name:Test Sketch\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Brown Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const BOOST: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\n\
    A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene(maker: &str, extra: &[&str]) -> Scenario {
    let mut cards = vec![BEAR, BOOST, COPY, maker];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &TOKENS),
        206,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Zone::Battlefield, &["Island"; 5]);
    sc.card(A, Zone::Hand, "Test Nest");
    sc
}

fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| s.st.object(*id).is_token)
        .collect()
}

fn size(s: &Script, id: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}

fn replace(filter: &str, outcome: &str) -> String {
    format!(
        "Name:Test Substitution\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ {filter} | ReplaceWith$ Change | Description$ Text.\n\
        SVar:Change:DB$ ReplaceToken | Type$ {outcome}\nOracle:Text."
    )
}

#[test]
fn a_token_has_its_own_copiable_base_size_and_keeps_the_templates_other_values() {
    let mut sc = scene(NEST, &[]);
    sc.cards(A, Zone::Hand, &["Test Sketch", "Test Lift"]);
    let mut s = Script::new(sc.build());
    let card = s.find(A, Zone::Hand, "Test Nest").unwrap();
    let catalog = &s.st.catalog;
    let text = card_model::describe::rules_text_in(s.st.card_def(card), &|key| {
        catalog.find(key).map(|t| catalog.get(t))
    })
    .join(" ");
    assert!(text.contains("X/X") && !text.contains("0/0"), "{text}");
    s.cast("Test Nest").x(3).pay().pass_all();
    let original = tokens(&s)[0];
    assert_eq!(size(&s, original), (3, 3));
    assert!(s.st.object(original).copy.is_none());
    assert_eq!(s.count(|e| matches!(e, Event::BecameCopy { .. })), 0);
    assert!(chars(&s.st, original).has(Keyword::Flying));
    s.cast("Test Lift").target_object(original).pass_all();
    assert_eq!(s.st.object(original).counters_of(CounterKind::PlusOne), 1);
    s.cast("Test Sketch").target_object(original).pass_all();
    let copy = tokens(&s)[1];
    assert_eq!(size(&s, original), (4, 4));
    assert_eq!(size(&s, copy), (3, 3));
    assert!(chars(&s.st, copy).has(Keyword::Flying));
    assert_eq!(s.count(|e| matches!(e, Event::BecameCopy { .. })), 1);
}

#[test]
fn x_can_determine_both_quantity_and_size() {
    let nest = NEST.replace("TokenPower$", "TokenAmount$ X | TokenPower$");
    let mut s = Script::new(scene(&nest, &[]).build());
    s.cast("Test Nest").x(3).pay().pass_all();
    assert_eq!(tokens(&s).len(), 3);
    for id in tokens(&s) {
        assert_eq!(size(&s, id), (3, 3));
    }
}

#[test]
fn a_battlefield_count_is_read_before_the_new_tokens_enter_and_never_recomputed() {
    let nest = NEST
        .replace("ManaCost:X", "ManaCost:0")
        .replace("Count$xPaid", "Count$Valid Creature.YouCtrl")
        .replace("TokenPower$", "TokenAmount$ 2 | TokenPower$");
    let mut sc = scene(&nest, &[]);
    sc.cards(A, Zone::Battlefield, &["Test Brown Bear"; 2]);
    sc.card(B, Zone::Battlefield, "Test Brown Bear");
    sc.card(A, Zone::Hand, "Test Brown Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Nest").pass_all();
    s.cast("Test Brown Bear").pass_all();
    assert_eq!(tokens(&s).len(), 2);
    for id in tokens(&s) {
        assert_eq!(size(&s, id), (2, 2));
    }
}

#[test]
fn a_token_replacement_scales_the_count_and_keeps_the_independent_stats() {
    let nest = NEST.replace("TokenPower$ X", "TokenPower$ 4 | TokenTapped$ True");
    let twice = replace("Creature.YouCtrl+powerGE4", "Amount");
    let mut sc = scene(&nest, &[&twice]);
    sc.card(A, Zone::Battlefield, "Test Substitution");
    let mut s = Script::new(sc.build());
    s.cast("Test Nest").x(2).pay().pass_all();
    assert_eq!(tokens(&s).len(), 2);
    for id in tokens(&s) {
        assert_eq!(size(&s, id), (4, 2));
        assert!(s.st.object(id).tapped);
    }
}

#[test]
fn extra_or_replacement_tokens_keep_their_own_stats() {
    for substitute in [false, true] {
        let change = replace(
            "Creature.YouCtrl",
            if substitute {
                "ReplaceToken | TokenScript$ test_bear"
            } else {
                "AddToken | Amount$ 1 | TokenScript$ test_bear"
            },
        );
        let mut sc = scene(NEST, &[&change]);
        sc.card(A, Zone::Battlefield, "Test Substitution");
        let mut s = Script::new(sc.build());
        s.cast("Test Nest").x(4).pay().pass_all();
        let t = tokens(&s);
        assert_eq!(t.len(), if substitute { 1 } else { 2 });
        assert_eq!(size(&s, *t.last().unwrap()), (1, 2));
        if !substitute {
            assert_eq!(size(&s, t[0]), (4, 4));
        }
    }
}

#[test]
fn a_zero_size_token_enters_before_state_based_actions() {
    let mut s = Script::new(scene(NEST, &[]).build());
    s.cast("Test Nest").x(0).pay().pass_all();
    assert!(tokens(&s).is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 1);
}

#[test]
fn entry_and_replay_keep_the_creating_effects_size() {
    let drums = "Name:Test Drums\nManaCost:0\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Riot | Description$ Text.\nOracle:Text.";
    let mut sc = scene(NEST, &[drums]);
    sc.card(A, Zone::Battlefield, "Test Drums");
    let mut s = Script::new(sc.build());
    s.cast("Test Nest").x(3).pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    let mut loaded = load_json(&save_json(&s.st)).unwrap();
    step(&mut loaded, Response::Pick(vec![0])).unwrap();
    s.pick("counter", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.state_hash(), loaded.state_hash());
    assert_eq!(size(&s, tokens(&s)[0]), (4, 4));
}

#[test]
fn a_template_cannot_be_created_without_both_values() {
    for invalid in [
        NEST.replace("TokenPower$ X | ", ""),
        NEST.replace("TokenToughness$ X | ", ""),
        NEST.replace("TokenPower$ X | TokenToughness$ X | ", ""),
        NEST.replace("test_bird", "test_bear"),
        NEST.replace("TokenPower$ X", "TokenPower$ Missing"),
        replace("Creature.YouCtrl", "ReplaceToken | TokenScript$ test_bird"),
    ] {
        let tokens = TOKENS.map(|(key, script)| (key.to_string(), script.to_string()));
        let lib =
            card_db::forge::Library::build(&[("invalid".into(), invalid.clone())], &tokens, None);
        assert!(!lib.blocked.is_empty(), "{invalid}");
    }
}

#[test]
fn sizes_use_the_last_known_values_of_a_target_destroyed_in_an_earlier_instruction() {
    let spell = "Name:Test Nest\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ Destroy | ValidTgts$ Creature | SubAbility$ Bird | SpellDescription$ Text.\n\
        SVar:Bird:DB$ Token | TokenScript$ test_bird | TokenPower$ P | TokenToughness$ T | AtEOT$ Sacrifice\n\
        SVar:P:Targeted$CardPower\nSVar:T:Targeted$CardToughness\nOracle:Text.";
    let mut sc = scene(spell, &[]);
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Zone::Hand, "Test Lift");
    let target = sc.card(B, Zone::Battlefield, "Test Brown Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Lift").target_object(target).pass_all();
    s.cast("Test Nest").target_object(target).pass_all();
    assert!(s.find(B, Zone::Graveyard, "Test Brown Bear").is_some());
    assert_eq!(size(&s, tokens(&s)[0]), (3, 3));
    s.pass_all().pass_all();
    assert!(tokens(&s).is_empty());
}

#[test]
fn count_only_permanents_actually_destroyed() {
    let spell = "Name:Test Nest\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ DestroyAll | ValidCards$ Creature | RememberDestroyed$ True | SubAbility$ Bird | SpellDescription$ Text.\n\
        SVar:Bird:DB$ Token | TokenScript$ test_bird | TokenPower$ X | TokenToughness$ X | SubAbility$ Finish\nSVar:Finish:DB$ Cleanup | ClearRemembered$ True\n\
        SVar:X:Remembered$Amount\nOracle:Text.";
    let survivor = "Name:Test Turtle\nManaCost:0\nTypes:Creature Turtle\nPT:1/2\nK:Indestructible\nOracle:Indestructible";
    let mut sc = scene(spell, &[survivor]);
    sc.cards(A, Zone::Battlefield, &["Test Brown Bear", "Test Turtle"]);
    sc.card(B, Zone::Battlefield, "Test Brown Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Nest").pass_all();
    assert!(s.find(A, Zone::Battlefield, "Test Turtle").is_some());
    assert_eq!(size(&s, tokens(&s)[0]), (2, 2));
}

#[test]
fn totals_include_negative_power_before_determining_the_result() {
    let spell = "Name:Test Nest\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ Sacrifice | SacValid$ Creature | Defined$ Player | RememberSacrificed$ True | SubAbility$ Bird | SpellDescription$ Text.\n\
        SVar:Bird:DB$ Token | TokenScript$ test_bird | TokenPower$ X | TokenToughness$ X | SubAbility$ Finish\nSVar:Finish:DB$ Cleanup | ClearRemembered$ True\n\
        SVar:X:RememberedLKI$CardPower\nOracle:Text.";
    let shade = "Name:Test Shadow\nManaCost:0\nTypes:Creature Shade\nPT:-1/2\nOracle:";
    let mut sc = scene(spell, &[shade]);
    sc.card(A, Zone::Battlefield, "Test Shadow");
    sc.card(B, Zone::Battlefield, "Test Brown Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Nest").pass_all();
    while s.kind() == ChoiceKind::Sacrifice {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(tokens(&s).len(), 1, "{:?}", s.kind());
    assert_eq!(size(&s, tokens(&s)[0]), (1, 1));
}

#[test]
fn a_departed_source_can_supply_power_and_toughness_independently() {
    let spell = "Name:Test Nest\nManaCost:0\nTypes:Creature Bird\nPT:1/3\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Bird | TriggerDescription$ Text.\n\
        SVar:Bird:DB$ Token | TokenScript$ test_bird | TokenPower$ X | TokenToughness$ Y\n\
        SVar:X:Count$CardPower\nSVar:Y:Count$CardToughness\nOracle:Text.";
    let kill = "Name:Test Pluck\nManaCost:0\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(spell, &[kill]);
    sc.cards(A, Zone::Hand, &["Test Lift", "Test Pluck"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Nest").pass_all();
    let target = s.find(A, Zone::Battlefield, "Test Nest").unwrap();
    s.cast("Test Lift").target_object(target).pass_all();
    s.cast("Test Pluck")
        .target_object(target)
        .pass_all()
        .pass_all();
    assert_eq!(size(&s, tokens(&s)[0]), (2, 4));
}
