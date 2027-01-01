//! D-2373. See docs/rules-notes/d2373-graveyard-exile-count.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Moss Trail";
const TRAIL: &str = "Name:Test Moss Trail
ManaCost:2 G
Types:Sorcery
A:SP$ Token | TokenScript$ test_twig | RememberTokens$ True | SubAbility$ Grow | SpellDescription$ Text.
SVar:Grow:DB$ PutCounter | Defined$ Remembered | CounterType$ P1P1 | CounterNum$ Count$ValidGraveyard,Exile Treefolk.YouOwn,Card.YouOwn+namedTest Moss Trail/Plus.2 | StackDescription$ SpellDescription | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
K:A deck can have any number of cards named CARDNAME.
Oracle:Text.\\nA deck can have any number of cards named Test Moss Trail.";
const TWIG: &str = "Name:Test Moss Twig\nManaCost:no cost\nColors:green\nTypes:Creature Treefolk\nPT:0/0\nK:Trample\nOracle:Trample";
const TREE: &str = "Name:Test Moss Tree\nManaCost:4 G\nTypes:Creature Treefolk\nPT:4/5\nK:Foretell:2 G\nOracle:Foretell {2}{G}";
const DOUBLE: &str = "Name:Test Moss Seeds
ManaCost:1 G
Types:Enchantment
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Divide | Description$ Text.
SVar:Divide:DB$ ReplaceToken | Type$ Amount
Oracle:Text.";

fn setup(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, TREE, DOUBLE], &[("test_twig", TWIG)]),
        2373,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 6]);
    sc.cards(A, Hand, &[NAME, NAME]);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc
}
fn counters(s: &Script) -> Vec<u32> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == "Test Moss Twig")
        .map(|id| s.st.object(id).counters_of(CounterKind::PlusOne))
        .collect()
}

#[test]
fn the_spell_counts_earlier_copies_but_not_itself_and_every_created_token_grows() {
    let mut sc = setup(TRAIL);
    sc.card(A, Battlefield, "Test Moss Seeds");
    let mut s = Script::new(sc.build());
    let def = s.st.card_def(s.find(A, Hand, NAME).unwrap());
    assert_eq!(def.deck_copy_limit(1), None);
    let text = rules_text(def).join(" ");
    for phrase in [
        "Treefolk",
        "named Test Moss Trail",
        "you own",
        "your graveyard",
        "on each token created this way",
        "in exile",
        "plus 2",
    ] {
        assert!(text.contains(phrase), "{text}");
    }
    s.cast(NAME).pay().pass_all();
    assert_eq!(counters(&s), [2, 2]);
    s.cast(NAME).pay();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all();
        assert_eq!(counters(g), [2, 2, 3, 3]);
    }
    assert_eq!(save_json(&s.st), save_json(&copy.st));
}

#[test]
fn only_owned_cards_with_characteristics_count_in_the_two_zones() {
    let mut sc = setup(TRAIL);
    sc.cards(A, Graveyard, &[NAME, "Test Moss Tree", "Forest"]);
    sc.cards(A, Exile, &[NAME, "Test Moss Tree", "Forest"]);
    sc.cards(B, Exile, &[NAME, "Test Moss Tree"]);
    sc.cards(B, Graveyard, &[NAME, "Test Moss Tree"]);
    sc.card(A, Battlefield, "Test Moss Tree");
    let hidden = sc.card(A, Hand, "Test Moss Tree");
    let mut s = Script::new(sc.build());
    s.pick(
        "foretell",
        |_, o| matches!(o,OptionDesc::Foretell{card} if *card==hidden),
    )
    .pay();
    assert!(
        s.st.object(*s.st.zones.exile.last().unwrap())
            .face_down
            .is_some()
    );
    s.cast(NAME).pay().pass_all();
    assert_eq!(counters(&s), [6]);
}

#[test]
fn one_card_matching_multiple_alternatives_counts_once() {
    let mut sc = setup(&TRAIL.replace("namedTest Moss Trail", "namedTest Moss Tree"));
    sc.card(A, Graveyard, "Test Moss Tree");
    sc.card(A, Exile, "Test Moss Tree");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert_eq!(counters(&s), [4]);
}

#[test]
fn other_zones_missing_characteristics_and_different_owners_stay_blocked() {
    let check = |card: &str| forge_test_blockers_with_tokens(card, &[("test_twig", TWIG)]);
    assert_eq!(check(TRAIL), Vec::<String>::new());
    for (from, to) in [
        ("Graveyard,Exile", "Graveyard,Hand"),
        ("Treefolk.YouOwn", "Card.YouOwn"),
        ("Treefolk.YouOwn", "Treefolk.YouCtrl"),
        ("Card.YouOwn+named", "Card.OppOwn+named"),
        ("namedTest Moss Trail", "named"),
    ] {
        let bad = TRAIL.replace(from, to);
        assert!(!check(&bad).is_empty(), "{bad}");
    }
}
