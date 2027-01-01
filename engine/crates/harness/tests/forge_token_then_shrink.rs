//! D-2800. CR 107.3a, 601.2c, 608.2b,c,h, 611.2c and 614.6.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, PlayerId, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Moon Gifts";
const TOKEN: &str = "Test Moon Shade";
const BIG: &str = "Test Moon Ox";
const SMALL: &str = "Test Moon Crow";
const KILL: &str = "Test Moon Fall";
const VEIL: &str = "Test Moon Veil";
const GIFT: &str = "Name:Test Moon Gifts\nManaCost:X X B\nTypes:Sorcery\n\
A:SP$ Token | ValidTgts$ Player | TokenAmount$ X | TokenScript$ test_moon_shade | TokenOwner$ TargetedPlayer | SubAbility$ Shrink | SpellDescription$ Text.\n\
SVar:Shrink:DB$ Pump | NumAtt$ -Count | NumDef$ -Count | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | IsCurse$ True\n\
SVar:X:Count$xPaid\nSVar:Count:Count$Valid Zombie.TargetedPlayerCtrl\nOracle:Text.";
const TOKENS: &[(&str, &str)] = &[(
    "test_moon_shade",
    "Name:Test Moon Shade\nManaCost:no cost\nColors:black\nTypes:Creature Zombie\nPT:2/2\nOracle:",
)];
const OX: &str = "Name:Test Moon Ox\nManaCost:2\nTypes:Creature Ox\nPT:8/8\nOracle:";
const CROW: &str = "Name:Test Moon Crow\nManaCost:1\nTypes:Creature Zombie Bird\nPT:1/1\nOracle:";
const TWICE: &str = "Name:Test Moon Twin\nManaCost:0\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const FALL: &str = "Name:Test Moon Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CLOAK: &str = "Name:Test Moon Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[GIFT, OX, CROW, TWICE, FALL, CLOAK], TOKENS),
        2800,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(A, Battlefield, &["Swamp"; 5]);
    sc.cards(A, Hand, &[NAME, KILL]);
    sc.card(B, Hand, VEIL);
    sc.card(A, Battlefield, SMALL);
    let crow = sc.card(B, Battlefield, SMALL);
    let ox = sc.card(C, Battlefield, BIG);
    (sc, crow, ox)
}
fn made(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.name(id) == TOKEN && chars(&s.st, id).controller == B)
        .count()
}
#[test]
fn measure_the_player_after_a_replacement_then_freeze_the_result() {
    let (mut sc, crow, ox) = scene();
    sc.card(B, Battlefield, "Test Moon Twin");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("target creature") && text.contains("each Zombie that player controls"),
        "{text}"
    );
    s.cast(NAME).x(2).target_player(B).target_object(ox).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(made(g), 4);
        let view = chars(&g.st, ox);
        assert_eq!((view.power, view.toughness), (Some(3), Some(3)));
        g.cast(KILL).target_object(crow).pass_all();
        assert_eq!(chars(&g.st, ox).power, Some(3));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn zero_x_and_the_optional_target_are_independent() {
    for (x, pick) in [(0, false), (0, true), (1, false)] {
        let (sc, _, ox) = scene();
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(x).target_player(B);
        if pick {
            s.target_object(ox);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pay().pass_all();
        assert_eq!(made(&s), x as usize);
        assert_eq!(chars(&s.st, ox).power, Some(if pick { 7 } else { 8 }));
    }
}
#[test]
fn an_illegal_creature_still_allows_creation_but_an_illegal_player_supplies_no_count() {
    for lose_player in [false, true] {
        let (sc, _, ox) = scene();
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(1).target_player(B).target_object(ox).pay();
        if lose_player {
            s.pass().cast(VEIL);
        } else {
            s.cast(KILL).target_object(ox);
        }
        s.pass_all().pass_all();
        if lose_player {
            assert_eq!(made(&s), 0);
            assert_eq!(chars(&s.st, ox).power, Some(8));
        } else {
            assert!(!s.st.still_there(ox));
            assert_eq!(made(&s), 1);
        }
    }
}
#[test]
fn changing_the_payment_count_player_or_optional_target_is_not_silently_accepted() {
    assert!(forge_test_blockers_with_tokens(GIFT, TOKENS).is_empty());
    for bad in [
        GIFT.replace("Count$xPaid", "Count$CardsInHand"),
        GIFT.replace("Zombie.TargetedPlayerCtrl", "Zombie.YouCtrl"),
        GIFT.replace("TargetMax$ 1", "TargetMax$ 2"),
        GIFT.replace("NumDef$ -Count", "NumDef$ -X"),
    ] {
        assert!(
            !forge_test_blockers_with_tokens(&bad, TOKENS).is_empty(),
            "{bad}"
        );
    }
}
