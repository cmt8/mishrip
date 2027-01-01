//! D-1168. Count only newly milled cards that are actually in graveyards.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TIDE: &str = "Name:Test Ripples\nManaCost:X G\nTypes:Sorcery\n\
 A:SP$ Mill | NumCards$ X | Defined$ Player | RememberMilled$ True | SubAbility$ Foxes | SpellDescription$ Text.\n\
 SVar:Foxes:DB$ Token | TokenAmount$ Y | TokenScript$ test_dune_fox | TokenOwner$ You | TokenTapped$ True | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:X:Count$xPaid\nSVar:Y:Remembered$Valid Creature.inZoneGraveyard\nOracle:Text.";
const MIST: &str = "Name:Test Ripples\nManaCost:0\nTypes:Instant\n\
 A:SP$ Mill | NumCards$ 2 | ValidTgts$ Player | RememberMilled$ True | SubAbility$ Draw | SpellDescription$ Text.\n\
 SVar:Draw:DB$ Draw | Defined$ You | NumCards$ X | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Remembered$Valid Creature.inZoneGraveyard\nOracle:Text.";
const FOX: &str = "Name:Test Dune Fox\nManaCost:no cost\nTypes:Creature Fox\nPT:3/1\nOracle:Text.";
const CAT: &str =
    "Name:Test Dune Cat\nManaCost:G\nTypes:Artifact Creature Cat\nPT:1/1\nOracle:Text.";
const REDIRECT: &str = "Name:Test Dune Ash\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Away | Description$ Text.\n\
 SVar:Away:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile | Hidden$ True\nOracle:Text.";
fn scene(spell: &str, redirect: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, CAT, REDIRECT], &[("test_dune_fox", FOX)]),
        1168,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Ripples");
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc.cards(A, Library, &["Forest", "Test Dune Cat"]);
    sc.cards(B, Library, &["Test Dune Cat", "Test Dune Cat"]);
    for p in [A, B] {
        sc.card(p, Graveyard, "Test Dune Cat");
    }
    if redirect {
        sc.card(A, Battlefield, "Test Dune Ash");
    }
    Script::new(sc.build())
}
fn ordered(s: &mut Script) {
    while s.kind() == ChoiceKind::OrderGraveyard {
        let n = s.options().len();
        s.respond(Response::Order((0..n).rev().collect()));
    }
}
#[test]
fn each_player_mills_x_then_the_actual_arrivals_make_one_group_of_tapped_tokens() {
    for redirect in [false, true] {
        let mut s = scene(TIDE, redirect);
        let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Ripples").unwrap())).join(" ");
        assert!(
            text.contains("creature cards put into a graveyard this way"),
            "{text}"
        );
        s.cast("Test Ripples").x(2).pay().pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut saved] {
            ordered(t);
            let foxes: Vec<_> =
                t.st.zones
                    .battlefield
                    .iter()
                    .filter(|id| t.st.object(**id).is_token)
                    .collect();
            assert_eq!(foxes.len(), if redirect { 1 } else { 3 });
            assert!(
                foxes
                    .iter()
                    .all(|id| t.st.object(**id).tapped && t.st.object(**id).controller == A)
            );
            assert_eq!(t.find(B, Exile, "Test Dune Cat").is_some(), redirect);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn zero_mill_ignores_existing_creatures_in_graveyards() {
    let mut s = scene(TIDE, false);
    s.cast("Test Ripples").x(0).pay().pass_all();
    assert!(
        !s.st
            .zones
            .battlefield
            .iter()
            .any(|id| s.st.object(*id).is_token)
    );
    assert_eq!(s.st.zones.libraries[A.index()].len(), 2);
}
#[test]
fn targeted_mill_draws_only_for_matching_arrivals() {
    for (filter, target, redirect, expected) in [
        ("Creature", B, false, 2),
        ("Card", B, true, 0),
        ("Land", B, false, 0),
    ] {
        let mut s = scene(&MIST.replace("Creature.", &format!("{filter}.")), redirect);
        s.cast("Test Ripples").target_player(target).pass_all();
        ordered(&mut s);
        assert_eq!(s.st.zones.hands[A.index()].len(), expected);
    }
}
#[test]
fn reject_mixed_or_unbound_remembered_sets() {
    for bad in [
        MIST.replace(" | RememberMilled$ True", ""),
        MIST.replace("Creature.", "Card.YouCtrl+"),
        MIST.replace("Creature.", "Creature,Land."),
        MIST.replace("Graveyard", "Unknown"),
        MIST.replace("ClearRemembered$ True", "ClearImprinted$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
