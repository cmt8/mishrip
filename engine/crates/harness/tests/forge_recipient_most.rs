//! Compare the damage recipient's totals at resolution. A tie fails a strict comparison (CR
//! 608.2c,h and 800.4i).

use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Courier";
const COURIER: &str = "Name:Test Courier\nManaCost:2 G\nTypes:Creature Elf\nPT:2/2\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | Execute$ Read | CombatDamage$ True | ValidTarget$ Player | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Read:DB$ Draw | ConditionCheckSVar$ Hand | ConditionSVarCompare$ GTOtherHand | SubAbility$ Make\n\
SVar:Make:DB$ Token | ConditionCheckSVar$ Land | ConditionSVarCompare$ GTOtherLand | TokenScript$ test_green_boar | SubAbility$ Restore\n\
SVar:Restore:DB$ GainLife | ConditionCheckSVar$ Life | ConditionSVarCompare$ GTOtherLife | LifeAmount$ 4\n\
SVar:Hand:TriggeredTarget$CardsInHand\nSVar:OtherHand:PlayerCountDefinedNonTriggeredTarget$HighestCardsInHand\n\
SVar:Land:TriggeredTarget$Valid Land.YouCtrl\nSVar:OtherLand:PlayerCountDefinedNonTriggeredTarget$HighestValid Land.YouCtrl\n\
SVar:Life:TriggeredTarget$LifeTotal\nSVar:OtherLife:PlayerCountDefinedNonTriggeredTarget$HighestLifeTotal\nOracle:Text.";
const ERASE: &str = "Name:Test Sweep\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BOAR: &str =
    "Name:Test Boar Token\nManaCost:no cost\nTypes:Creature Boar\nColors:green\nPT:1/1\nOracle:";
fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[card, ERASE], &[("test_green_boar", BOAR)]),
        847,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, NAME);
    sc
}
fn attack(sc: Scenario, myriad: bool) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack B", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    if myriad {
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Myriad);
        s.respond(Response::Pick(vec![0]));
    }
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    if myriad {
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order(vec![1, 0]));
    }
    s
}
fn results(s: &Script) -> (usize, bool, i32) {
    (
        s.st.zones.hands[A.index()].len(),
        s.find(A, Battlefield, "Test Boar Token").is_some(),
        s.st.player(A).life,
    )
}
#[test]
fn each_strict_comparison_can_pass_or_tie_independently() {
    for mask in 0..8 {
        let mut sc = scene(COURIER);
        let hand = mask & 1 != 0;
        let lands = mask & 2 != 0;
        let life = mask & 4 != 0;
        sc.life(B, if life { 43 } else { 42 });
        sc.card(C, Hand, "Forest");
        sc.card(B, Hand, "Forest");
        sc.card(A, Battlefield, "Forest");
        sc.card(B, Battlefield, "Forest");
        if hand {
            sc.card(B, Hand, "Forest");
        }
        if lands {
            sc.card(B, Battlefield, "Forest");
        }
        let mut s = attack(sc, false);
        assert_eq!(s.st.stack.len(), 1);
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(text.contains("draw a card if that player"), "{text}");
        for phrase in ["more cards in hand", "more lands", "more life"] {
            assert!(
                text.contains(&format!("{phrase} than each other player")),
                "{text}"
            );
        }
        s.pass_all();
        assert_eq!(
            results(&s),
            (usize::from(hand), lands, if life { 44 } else { 40 })
        );
    }
}
#[test]
fn compare_at_resolution_even_when_a_response_ends_one_tie_and_creates_another() {
    let mut sc = scene(COURIER);
    sc.card(A, Hand, "Test Sweep");
    sc.card(B, Hand, "Forest");
    let land = sc.card(B, Battlefield, "Forest");
    let mut s = attack(sc, false);
    s.cast("Test Sweep")
        .target_object(land)
        .pass_all()
        .pass_all();
    assert_eq!(results(&s), (1, false, 40));
}
#[test]
fn the_recipient_left_after_lethal_damage_keep_public_counts_through_save() {
    let mut sc = scene(COURIER);
    sc.life(B, 2);
    sc.cards(B, Hand, &["Forest"; 2]);
    sc.card(B, Battlefield, "Forest");
    let mut s = attack(sc, false);
    assert!(!s.st.in_game(B));
    assert!(s.st.zones.hands[B.index()].is_empty());
    assert_eq!(s.st.stack[0].facts.player, Some(B));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        game.pass_all();
        assert_eq!(results(game), (1, true, 40));
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn each_myriad_copy_tracks_its_own_recipient() {
    let mut sc = scene(&COURIER.replace("PT:2/2", "PT:2/2\nK:Myriad"));
    sc.cards(B, Hand, &["Forest"; 2]);
    sc.card(C, Battlefield, "Forest");
    sc.life(B, 46);
    let mut s = attack(sc, true);
    assert_eq!(s.st.stack.len(), 2);
    for p in [B, C] {
        assert!(s.st.stack.iter().any(|t| t.facts.player == Some(p)));
    }
    s.pass_all().pass_all();
    assert_eq!(results(&s), (1, true, 44));
}
#[test]
fn require_the_same_quantity_a_single_recipient_and_strict_comparison() {
    let card = COURIER
        .replace("TokenScript$ test_green_boar", "LifeAmount$ 1")
        .replace("DB$ Token", "DB$ GainLife");
    assert!(forge_test_blockers(&card).is_empty());
    for bad in [
        card.replace("GTOtherHand", "GEOtherHand"),
        card.replace("GTOtherLand", "GTOtherLife"),
        card.replace("TriggeredTarget$LifeTotal", "TriggeredSource$LifeTotal"),
        card.replace("DefinedNonTriggeredTarget", "Opponents"),
        card.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
        card.replace("Land.YouCtrl", "Artifact.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
