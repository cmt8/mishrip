//! D-542. See docs/rules-notes/d542-mixed-token-creation.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Animal Fair";
const TOKENS: [(&str, &str); 4] = [
    (
        "test_fox",
        "Name:Test Fair Fox\nManaCost:no cost\nTypes:Creature Fox\nPT:2/1\nOracle:",
    ),
    (
        "test_food",
        "Name:Test Fair Food\nManaCost:no cost\nTypes:Artifact Food\nOracle:",
    ),
    (
        "test_dog",
        "Name:Test Fair Dog\nManaCost:no cost\nTypes:Creature Dog\nPT:1/3\nOracle:",
    ),
    (
        "test_prize",
        "Name:Test Fair Prize\nManaCost:no cost\nTypes:Creature Angel\nPT:4/4\nK:Flying\nOracle:Flying",
    ),
];
const SPELL: &str = "Name:Test Animal Fair\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenAmount$ 2 | TokenScript$ test_fox,test_food,test_dog | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const ADD: &str = "Name:Test Favor\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Extra | Description$ Text.\nSVar:Extra:DB$ ReplaceToken | Type$ AddToken | Amount$ 1 | TokenScript$ test_prize\nOracle:Text.";
const DOUBLE: &str = "Name:Test Twin\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const SWAP: &str = "Name:Test Exchange\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Creature.YouCtrl | ReplaceWith$ Change | Description$ Text.\nSVar:Change:DB$ ReplaceToken | Type$ ReplaceToken | TokenScript$ test_prize\nOracle:Text.";
fn setup(extra: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, ADD, DOUBLE, SWAP], &TOKENS),
        542,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, extra);
    sc.card(A, Hand, NAME);
    Script::new(sc.build())
}
fn counts(s: &Script) -> [usize; 4] {
    [
        "Test Fair Fox",
        "Test Fair Food",
        "Test Fair Dog",
        "Test Fair Prize",
    ]
    .map(|name| {
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == name)
            .count()
    })
}
#[test]
fn cr_111_3_each_listed_kind_is_created_in_the_full_quantity() {
    let mut s = setup(&[]);
    let id = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert_eq!(text.to_lowercase().matches("create ").count(), 1, "{text}");
    s.cast(NAME).pay().pass_all();
    assert_eq!(counts(&s), [2, 2, 2, 0]);
}
#[test]
fn cr_614_16_replacing_all_creature_tokens_preserves_the_food() {
    let mut s = setup(&["Test Exchange"]);
    s.cast(NAME).pay().pass_all();
    assert_eq!(counts(&s), [0, 2, 0, 4]);
}
#[test]
fn cr_616_1_one_replacement_decision_and_one_additional_token_for_the_group() {
    let mut s = setup(&["Test Twin", "Test Favor"]);
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for (g, first, n) in [(&mut s, "Test Twin", 1), (&mut restored, "Test Favor", 2)] {
        g.pick(
            "apply first",
            |s, o| matches!(o,OptionDesc::Replacement{source,..} if s.name(*source)==first),
        );
        assert_eq!(counts(g), [4, 4, 4, n]);
        assert_eq!(g.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn missing_scripts_unsupported_creators_and_hostless_auras_stay_blocked() {
    let mut tokens: Vec<_> = TOKENS
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    tokens.push(("test_aura".into(),"Name:Test Fair Aura\nManaCost:no cost\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature".into()));
    for bad in [
        SPELL.replace("test_food", "test_unknown"),
        SPELL.replace("test_dog", ""),
        SPELL.replace("test_fox", "test_aura"),
        SPELL.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        SPELL.replace("TokenOwner$ You", "TokenPower$ 2"),
        SPELL.replace("TokenOwner$ You", "TokenTapped$ True"),
    ] {
        let lib = card_db::forge::Library::build(&[("test".into(), bad.clone())], &tokens, None);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
#[test]
fn cr_107_3_the_quantity_paid_on_the_spell_applies_to_each_kind() {
    let maker = "Name:Test Caravan\nManaCost:X\nTypes:Creature Elf\nPT:1/1\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Make | TriggerDescription$ Text.\nSVar:Make:DB$ Token | TokenAmount$ X | TokenScript$ test_food,test_fox\nSVar:X:Count$xPaid\nOracle:Text.";
    for n in [0, 3] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[maker], &TOKENS),
            542,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, "Test Caravan");
        sc.cards(A, Battlefield, &["Forest"; 3]);
        let mut s = Script::new(sc.build());
        s.cast("Test Caravan").x(n).pay().pass_all().pass_all();
        assert_eq!(counts(&s), [n as usize, n as usize, 0, 0]);
    }
}
// D-1684. A temporary multiplier and an instruction based on an
// actual exile count both reuse the ordinary token pipeline.
const GUIDE: &str = "Name:Test Fair Guide
ManaCost:3 G
Types:Legendary Planeswalker Nissa
Loyalty:4
A:AB$ Effect | Cost$ SubCounter<1/LOYALTY> | Planeswalker$ True | ReplacementEffects$ Expand | SpellDescription$ Text.
SVar:Expand:Event$ CreateToken | ValidToken$ Card.YouCtrl | ReplaceWith$ More | ActiveZones$ Battlefield | Description$ Text.
SVar:More:DB$ ReplaceToken | Type$ Amount
A:AB$ ChangeZoneAll | Cost$ SubCounter<4/LOYALTY> | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card | RememberChanged$ True | Planeswalker$ True | Ultimate$ True | SubAbility$ Hatch | SpellDescription$ Text.
SVar:Hatch:DB$ Token | TokenAmount$ Count | TokenScript$ test_fox
SVar:Count:Remembered$Amount
Oracle:Text.";

fn fair(loyalty: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, ADD, DOUBLE, SPELL], &TOKENS),
        1684,
    );
    sc.turn(A, Step::PrecombatMain);
    let guide = sc.card(A, Battlefield, "Test Fair Guide");
    sc.counters(guide, card_model::CounterKind::LOYALTY, loyalty);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}

fn loyalty(s: &mut Script, index: u16) {
    s.pick("guide", |s,o| matches!(o,OptionDesc::ActivateAbility {source,ability} if s.name(*source)=="Test Fair Guide" && ability.index==index));
}

#[test]
fn exile_counts_both_graveyards_including_the_walker_that_paid_its_last_loyalty() {
    for (paid_last, expected) in [(true, 4), (false, 3)] {
        let mut sc = fair(if paid_last { 4 } else { 5 });
        sc.card(A, Graveyard, NAME);
        sc.cards(B, Graveyard, &["Test Twin", NAME]);
        sc.card(A, Exile, "Test Favor");
        let mut s = Script::new(sc.build());
        let guide = s.find(A, Battlefield, "Test Fair Guide").unwrap();
        let text = card_model::describe::rules_text_in(s.st.card_def(guide), &|k| {
            s.st.catalog.find(k).map(|t| s.st.catalog.get(t))
        })
        .join(" ");
        assert!(
            text.contains("for each card exiled this way")
                && text.contains("all graveyards")
                && text.contains("twice")
                && text.contains("this turn"),
            "{text}"
        );
        loyalty(&mut s, 2);
        assert_eq!(s.find(A, Graveyard, "Test Fair Guide").is_some(), paid_last);
        s.pass_all();
        assert_eq!(counts(&s), [expected, 0, 0, 0]);
        assert!(s.st.zones.graveyards.iter().all(Vec::is_empty));
        assert_eq!(s.find(A, Exile, "Test Fair Guide").is_some(), paid_last);
        assert!(s.find(B, Exile, "Test Twin").is_some());
    }
}

#[test]
fn exile_makes_nothing_from_empty_graveyards() {
    let mut sc = fair(5);
    sc.card(A, Exile, "Test Favor");
    let mut s = Script::new(sc.build());
    loyalty(&mut s, 2);
    s.pass_all();
    assert_eq!(counts(&s), [0; 4]);
}

#[test]
fn the_rule_outlives_its_source_and_only_applies_to_its_controller() {
    let mut sc = fair(1);
    sc.cards(A, Hand, &[NAME, NAME]);
    sc.card(B, Hand, NAME);
    let mut s = Script::new(sc.build());
    loyalty(&mut s, 1);
    assert!(s.find(A, Graveyard, "Test Fair Guide").is_some());
    s.pass_all();
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.cast(NAME).pay().pass_all();
    assert_eq!(counts(&s), [4, 4, 4, 0]);
    s.pass().cast(NAME).pay().pass_all();
    assert_eq!(counts(&s), [6, 6, 6, 0]);
    for _ in 0..60 {
        if s.st.turn.active == B && s.who() == A {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(engine_core::Response::Pick(Vec::new()))
            }
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(s.st.turn.active, B);
    s.cast(NAME).pay().pass_all();
    assert_eq!(counts(&s), [8, 8, 8, 0]);
}

#[test]
fn order_a_temporary_multiplier_with_a_permanent_replacement() {
    let mut sc = fair(2);
    sc.card(A, Battlefield, "Test Favor");
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    loyalty(&mut s, 1);
    s.pass_all().cast(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick(
        "extra first",
        |s, o| matches!(o,OptionDesc::Replacement{source,..} if s.name(*source)=="Test Favor"),
    );
    assert_eq!(counts(&s), [4, 4, 4, 2]);
}

#[test]
fn reject_detached_counts_and_unsupported_carried_replacements() {
    let tokens: Vec<_> = TOKENS
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    for bad in [
        GUIDE.replace("Card.YouCtrl", "Card.OppCtrl"),
        GUIDE.replace("ActiveZones$ Battlefield", "ActiveZones$ Hand"),
        GUIDE.replace("Type$ Amount", "Type$ ReplaceToken | TokenScript$ test_dog"),
        GUIDE.replace("ChangeType$ Card", "ChangeType$ Card.YouOwn"),
        GUIDE.replace("RememberChanged$ True", "RememberChanged$ False"),
        GUIDE.replace("Remembered$Amount", "Remembered$CardPower"),
        GUIDE.replace(
            "TokenScript$ test_fox",
            "TokenScript$ test_fox | TokenTapped$ True",
        ),
    ] {
        let lib = card_db::forge::Library::build(&[("test".into(), bad.clone())], &tokens, None);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}

#[test]
fn targeted_graveyard_exile_counts_only_matching_exiled_cards() {
    const GATHER: &str = "Name:Test Fair Gathering\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZoneAll | ValidTgts$ Opponent | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card | IsCurse$ True | RememberChanged$ True | SubAbility$ Hatch | SpellDescription$ Text.\n\
    SVar:Hatch:DB$ Token | TokenScript$ test_fox | TokenAmount$ X | SubAbility$ Done\n\
    SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
    SVar:X:Remembered$Valid Creature\nOracle:Exile target opponent's graveyard. For each creature card exiled this way, create a 2/1 Fox creature token.";
    const BEAR: &str = "Name:Test Fair Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GATHER, BEAR], &TOKENS),
        1684,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, "Test Fair Gathering");
    sc.card(A, Graveyard, "Test Fair Bear");
    sc.cards(B, Graveyard, &["Test Fair Bear", "Forest"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Fair Gathering")
        .target_player(B)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Fair Bear").is_some());
    assert!(s.find(B, Exile, "Test Fair Bear").is_some());
    assert!(s.find(B, Exile, "Forest").is_some());
    assert_eq!(counts(&s), [1, 0, 0, 0]);
}
