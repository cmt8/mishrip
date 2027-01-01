//! D-1429. See docs/rules-notes/d1429-shared-token.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TOKENS: [(&str, &str); 2] = [
    (
        "test_tide_fox",
        "Name:Test Tide Fox\nManaCost:no cost\nTypes:Creature Fox\nPT:*/*\nColors:white\nOracle:",
    ),
    (
        "test_tide_cat",
        "Name:Test Tide Cat\nManaCost:no cost\nTypes:Creature Cat\nPT:2/1\nColors:blue\nOracle:",
    ),
];
const GIFT: &str = "Name:Test Tide Gift\nManaCost:X\nTypes:Sorcery\n\
 A:SP$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | SubAbility$ One | SpellDescription$ Text.\n\
 SVar:One:DB$ Token | TokenScript$ test_tide_fox | TokenOwner$ .Chosen,You | TokenPower$ X | TokenToughness$ X | SubAbility$ Next\n\
 SVar:Next:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | SubAbility$ Many\n\
 SVar:Many:DB$ Token | TokenScript$ test_tide_cat | TokenOwner$ .Chosen,You | TokenAmount$ X\n\
 SVar:X:Count$xPaid\nOracle:Text.";
const DOUBLE: &str = "Name:Test Tide Echo\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Edit | Description$ Text.\n\
 SVar:Edit:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
fn game(players: u8, x: u32, double: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[GIFT, DOUBLE], &TOKENS),
        1429,
    );
    sc.turn(A, Step::PrecombatMain);
    for i in 0..players {
        sc.library(PlayerId(i), "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Island"; 4]);
    if double {
        sc.card(B, Battlefield, "Test Tide Echo");
    }
    let id = sc.card(A, Hand, "Test Tide Gift");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text_in(s.st.card_def(id), &|key| {
        s.st.catalog.find(key).map(|t| s.st.catalog.get(t))
    })
    .join(" ");
    assert!(
        text.contains("X/X")
            && text.contains("2/1")
            && text.matches("You and that player each create").count() == 2,
        "{text}"
    );
    s.cast("Test Tide Gift").x(x).pay().pass_all();
    s
}
fn choose(s: &mut Script, p: PlayerId) {
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChoosePlayer));
    assert_eq!(
        s.options(),
        [
            OptionDesc::Player { player: B },
            OptionDesc::Player { player: C }
        ]
    );
    s.pick("opponent", |_, o| *o == OptionDesc::Player { player: p });
}
fn sizes(s: &Script, owner: PlayerId) -> Vec<(i32, i32)> {
    s.st.zones
        .battlefield
        .iter()
        .filter_map(|&id| {
            let o = s.st.object(id);
            if !o.is_token || o.owner != owner {
                return None;
            }
            let c = chars(&s.st, id);
            assert_eq!(c.controller, owner);
            Some((c.power.unwrap(), c.toughness.unwrap()))
        })
        .collect()
}
#[test]
fn choices_are_independent_non_targets_and_may_repeat() {
    for next in [B, C] {
        let mut s = game(3, 3, true);
        assert!(sizes(&s, A).is_empty());
        choose(&mut s, B);
        assert_eq!(sizes(&s, A), [(3, 3)]);
        assert_eq!(sizes(&s, B), [(3, 3); 2]);
        assert!(sizes(&s, C).is_empty());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            choose(g, next);
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(sizes(g, A), [(3, 3), (2, 1), (2, 1), (2, 1)]);
            assert_eq!(sizes(g, B).len(), if next == B { 8 } else { 2 });
            assert_eq!(sizes(g, C).len(), if next == C { 3 } else { 0 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn zero_creates_zero_toughness_tokens_until_resolution_finishes() {
    let mut s = game(3, 0, false);
    choose(&mut s, C);
    assert_eq!(sizes(&s, A), [(0, 0)]);
    assert_eq!(sizes(&s, C), [(0, 0)]);
    choose(&mut s, B);
    for p in [A, B, C] {
        assert!(sizes(&s, p).is_empty());
    }
}
#[test]
fn one_opponent_makes_both_choices_automatic() {
    let s = game(2, 1, false);
    for p in [A, B] {
        assert_eq!(sizes(&s, p), [(1, 1), (2, 1)]);
    }
}
#[test]
fn mismatched_count_sources_owners_and_cycles_are_rejected() {
    let tokens = TOKENS.map(|(key, text)| (key.to_owned(), text.to_owned()));
    for bad in [
        GIFT.replace(
            "Player.Opponent | SubAbility$ Many",
            "Player | SubAbility$ Many",
        ),
        GIFT.replace("Count$xPaid", "Number$2"),
        GIFT.replace("TokenAmount$ X", "TokenAmount$ X | SubAbility$ Next"),
        GIFT.replace("TokenAmount$ X", "TokenAmount$ X | TokenTapped$ True"),
        GIFT.replace(".Chosen,You | TokenAmount", "You | TokenAmount"),
        GIFT.replace("TokenToughness$ X | ", ""),
    ] {
        let lib = card_db::forge::Library::build(&[("test".into(), bad.clone())], &tokens, None);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
