//! D-2447. CR 400.3, 400.7, 608.2c,h–i, 614.6, 701.9a, 701.17a and 702.34a.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Gathering";
const RITE:&str="Name:Trial Gathering
ManaCost:0
Types:Instant
A:SP$ Draw | NumCards$ 2 | SubAbility$ Toss | SpellDescription$ Text.
SVar:Toss:DB$ Discard | Defined$ You | NumCards$ 1 | Mode$ TgtChoose | SubAbility$ Pay
SVar:Pay:DB$ LoseLife | LifeAmount$ 1 | Defined$ You | SubAbility$ Make
SVar:Make:DB$ Token | TokenAmount$ N | TokenScript$ u_1_1_test_fish | TokenOwner$ You | TokenTapped$ True
K:Flashback:U
SVar:N:Count$ThisTurnEntered_Graveyard_from_Hand_Card.YouOwn/Plus.Pages
SVar:Pages:Count$ThisTurnEntered_Graveyard_from_Library_Card.YouOwn
Oracle:Create tapped Fish based on the number of cards put into your graveyard from your hand or library this turn.";
const TOKEN: (&str, &str) = (
    "u_1_1_test_fish",
    "Name:Trial Fish\nManaCost:no cost\nTypes:Creature Fish\nPT:1/1\nOracle:Text.",
);
const MILL: &str = "Name:Trial Silt\nManaCost:0\nTypes:Instant\nA:SP$ Mill | Defined$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Each player mills two cards.";
const BREAK: &str = "Name:Trial Tide\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const REDIRECT: &str = "Name:Trial Horizon\nManaCost:2\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.\nSVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const RECOVER: &str = "Name:Trial Wake\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, MILL, BREAK, REDIRECT, RECOVER], &[TOKEN]),
        2447,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn tokens(s: &Script, n: usize) {
    let fish: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.st.object(id).is_token)
            .collect();
    assert_eq!(fish.len(), n);
    assert!(fish.into_iter().all(|id| s.st.object(id).tapped));
}
fn discard(s: &mut Script) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, A));
    s.respond(Response::Pick(vec![0]));
}

#[test]
fn flashback_counts_the_spell_itself_when_milled_and_the_current_discard() {
    let mut sc = scene(RITE);
    sc.card(A, Hand, "Trial Silt");
    sc.card(A, Battlefield, "Island");
    let spell = sc.card(A, Library, NAME);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        words.contains("from your hand or library this turn"),
        "{words}"
    );
    s.cast("Trial Silt").pass_all().keep_graveyard_order();
    s.cast_with(NAME).pay().pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        discard(g);
        tokens(g, 3);
        assert_eq!(g.st.player(A).life, 39);
        assert!(g.find(A, Exile, NAME).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_returned_card_can_count_again_but_a_destroyed_permanent_and_resolved_spells_do_not() {
    let mut sc = scene(RITE);
    sc.cards(A, Hand, &["Trial Silt", "Trial Wake", "Trial Tide", NAME]);
    sc.card(A, Library, "Swamp");
    sc.card(A, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Trial Silt").pass_all().keep_graveyard_order();
    s.cast("Trial Wake").target("Swamp").pass_all();
    s.cast("Trial Tide").target("Island").pass_all();
    s.cast(NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.pick(
        "Swamp",
        |s, o| matches!(o,engine_core::OptionDesc::Card{card} if s.name(*card)=="Swamp"),
    );
    tokens(&s, 3);
}

#[test]
fn replaced_moves_never_count() {
    let mut sc = scene(RITE);
    sc.cards(A, Hand, &["Trial Silt", NAME]);
    sc.card(A, Battlefield, "Trial Horizon");
    let mut s = Script::new(sc.build());
    s.cast("Trial Silt").pass_all().cast(NAME).pass_all();
    discard(&mut s);
    tokens(&s, 0);
    assert!(s.st.zones.list(Graveyard, A).is_empty());
    assert!(s.st.zones.exile.len() >= 5);
}

#[test]
fn a_new_turn_clears_both_origins_and_order_of_the_terms_is_immaterial() {
    let reverse = RITE
        .replace("_from_Hand_", "_from_Work_")
        .replace("_from_Library_", "_from_Hand_")
        .replace("_from_Work_", "_from_Library_");
    let mut sc = scene(&reverse);
    sc.cards(A, Hand, &["Trial Silt", NAME, NAME]);
    let mut s = Script::new(sc.build());
    s.cast("Trial Silt")
        .pass_all()
        .keep_graveyard_order()
        .cast(NAME)
        .pass_all();
    s.pick(
        "discard land",
        |s, o| matches!(o,engine_core::OptionDesc::Card{card} if s.name(*card)=="Forest"),
    );
    tokens(&s, 3);
    for _ in 0..20 {
        if s.st.turn.active == B && s.who() == A {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    s.cast(NAME).pass_all();
    discard(&mut s);
    tokens(&s, 4);
}

#[test]
fn reject_non_disjoint_counts_and_mixed_players() {
    let count = "Name:Trial Origin Count\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ N | SpellDescription$ Text.\nSVar:N:Count$ThisTurnEntered_Graveyard_from_Hand_Card.YouOwn/Plus.Pages\nSVar:Pages:Count$ThisTurnEntered_Graveyard_from_Library_Card.YouOwn\nOracle:Text.";
    assert!(forge_test_blockers(count).is_empty());
    for bad in [
        count.replace("Library", "Hand"),
        count.replace("Library_Card.YouOwn", "Library_Card.OppOwn"),
        count.replace("_from_Library", ""),
        count.replace("Plus.", "LimitMin."),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
