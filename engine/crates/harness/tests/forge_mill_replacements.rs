//! D-718. See docs/rules-notes/d718-mill-replacements.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const PLUS: &str = "Name:Test Sluice\nManaCost:1\nTypes:Artifact\n\
R:Event$ Mill | ActiveZones$ Battlefield | ValidPlayer$ Player.Opponent | ReplaceWith$ Extra | Description$ Text.\n\
SVar:Extra:DB$ ReplaceEffect | VarName$ Number | VarValue$ X\nSVar:X:ReplaceCount$Number/Plus.4\n\
A:AB$ Mill | Cost$ T | Defined$ Opponent | NumCards$ Y | SpellDescription$ Text.\nSVar:Y:Count$ValidHand Card.YouOwn\nOracle:Text.";
const TWICE: &str = "Name:Test Tides\nManaCost:0\nTypes:Enchantment\n\
R:Event$ Mill | ActiveZones$ Battlefield | ValidPlayer$ Player.Opponent | ReplaceWith$ Extra | Description$ Text.\n\
SVar:Extra:DB$ ReplaceEffect | VarName$ Number | VarValue$ X\nSVar:X:ReplaceCount$Number/Twice\nOracle:Text.";
const MILL: &str = "Name:Test Torrent\nManaCost:0\nTypes:Instant\nA:SP$ Mill | ValidTgts$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Target player mills two cards.";
const CHARGE: &str = "Name:Test Tide Wheel\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ T Mill<2> | Produced$ C | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LOST: &str = "Name:Test Fog\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const CHOOSE: &str = "Name:Test Tide Pools\nManaCost:0\nTypes:Instant\n\
A:SP$ Mill | NumCards$ 2 | RememberMilled$ True | SubAbility$ Take | SpellDescription$ Text.\n\
SVar:Take:DB$ ChangeZone | Hidden$ True | Origin$ Graveyard,Exile | Destination$ Hand | ChangeType$ Land.IsRemembered | Optional$ True | SelectPrompt$ Pick one | SubAbility$ Clean\n\
SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const DRIFT: &str =
    "Name:Test Drift\nManaCost:1\nTypes:Creature Fish\nPT:1/1\nK:Dredge:2\nOracle:Dredge 2";
const DRAW: &str = "Name:Test Learn\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Draw a card.";
const FIELD: &str = "Name:Test Damp Field\nManaCost:0\nTypes:Enchantment\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | PreventionEffect$ True | AlwaysReplace$ True | ValidTarget$ You | ReplaceWith$ Drown | Description$ Text.\n\
SVar:Drown:DB$ Mill | Defined$ ReplacedTarget | NumCards$ N\nSVar:N:ReplaceCount$DamageAmount/Twice\nOracle:Text.";
const STONE: &str = "Name:Test Pebble\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                PLUS, TWICE, MILL, CHARGE, LOST, CHOOSE, DRIFT, DRAW, FIELD, STONE,
            ],
            &[],
        ),
        718,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", n);
    for p in [B, C] {
        sc.library(p, "Island", 16);
    }
    sc
}
fn order(s: &mut Script, player: PlayerId, n: usize) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderGraveyard, player));
    assert_eq!(s.options().len(), n);
    s.respond(Response::Order((0..n).rev().collect()));
}
#[test]
fn cr_616_1_affected_player_orders_addition_and_multiplication_before_cards_move() {
    for (first, count) in [("Test Sluice", 12), ("Test Tides", 8)] {
        let mut sc = scene(16);
        let plus = sc.card(A, Battlefield, "Test Sluice");
        let twice = sc.card(A, Battlefield, "Test Tides");
        sc.card(A, Hand, "Test Torrent");
        let mut s = Script::new(sc.build());
        for (id, part) in [
            (plus, "that many cards plus four"),
            (twice, "twice that many cards"),
        ] {
            let text = rules_text(s.st.card_def(id)).join(" ");
            assert!(
                text.contains("If an opponent would mill one or more cards") && text.contains(part),
                "{text}"
            );
        }
        s.cast("Test Torrent").target_player(B).pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, B));
        assert_eq!(s.st.zones.list(Library, B).len(), 16);
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut g] {
            game.pick(
                "first",
                |s, o| matches!(o,OptionDesc::Replacement{source,..} if s.name(*source)==first),
            );
            order(game, B, count);
            assert_eq!(game.st.zones.list(Graveyard, B).len(), count);
            assert_eq!(game.st.zones.list(Library, A).len(), 16);
            assert_eq!(game.st.zones.list(Library, C).len(), 16);
        }
        assert_eq!(s.st.state_hash(), g.st.state_hash());
    }
}
#[test]
fn zero_is_unchanged_and_each_opponent_orders_only_their_own_graveyard() {
    for n in 0..=2 {
        let mut sc = scene(10);
        sc.card(A, Battlefield, "Test Sluice");
        sc.cards(A, Hand, &vec!["Forest"; n]);
        let mut s = Script::new(sc.build());
        s.activate("Test Sluice").pass_all();
        for p in [B, C] {
            if n != 0 {
                order(&mut s, p, n + 4);
            }
            assert_eq!(
                s.st.zones.list(Graveyard, p).len(),
                if n == 0 { 0 } else { n + 4 }
            );
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn only_the_cards_actually_milled_are_remembered_even_after_exile() {
    let mut sc = scene(8);
    sc.card(B, Battlefield, "Test Sluice");
    sc.card(B, Battlefield, "Test Fog");
    sc.card(A, Exile, "Island");
    sc.card(A, Hand, "Test Tide Pools");
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Pools").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 6);
    assert_eq!(s.st.zones.list(Library, A).len(), 2);
    s.respond(Response::Pick(vec![5]));
    assert!(s.find(A, Hand, "Forest").is_some());
}
#[test]
fn cr_118_11_activation_cost_and_dredge_check_the_original_threshold() {
    for n in [1, 3, 8] {
        for cost in [true, false] {
            let mut sc = scene(n);
            sc.card(B, Battlefield, "Test Tides");
            sc.card(A, Battlefield, "Test Tide Wheel");
            sc.card(A, Graveyard, "Test Drift");
            sc.card(A, Hand, "Test Learn");
            let mut s = Script::new(sc.build());
            if cost {
                assert_eq!(
                    s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })),
                    n >= 2
                );
                if n < 2 {
                    continue;
                }
                s.activate("Test Tide Wheel");
            } else {
                s.cast("Test Learn").pass_all();
                if n < 2 {
                    assert!(s.find(A, Graveyard, "Test Drift").is_some());
                    continue;
                }
                s.pick("dredge", |_, o| {
                    matches!(o, OptionDesc::Dredge { n: 2, .. })
                });
            }
            order(&mut s, A, n.min(4));
            assert_eq!(s.st.zones.list(Library, A).len(), n.saturating_sub(4));
            assert_eq!(s.find(A, Hand, "Test Drift").is_some(), !cost);
        }
    }
}
#[test]
fn damage_prevention_mills_and_unrelated_zone_moves() {
    let mut sc = scene(10);
    sc.card(A, Battlefield, "Test Sluice");
    sc.card(B, Battlefield, "Test Damp Field");
    sc.card(A, Hand, "Test Pebble");
    let mut s = Script::new(sc.build());
    s.cast("Test Pebble").target_player(B).pass_all();
    order(&mut s, B, 6);
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.zones.list(Graveyard, B).len(), 6);
    assert_eq!(s.st.zones.list(Graveyard, A).len(), 1);
}
#[test]
fn reject_other_events_subjects_and_counts() {
    for bad in [
        PLUS.replace("Player.Opponent", "Player"),
        PLUS.replace("VarName$ Number", "VarName$ Amount"),
        PLUS.replace("Number/Plus.4", "Amount/Plus.4"),
        PLUS.replace("Plus.4", "HalfDown"),
        PLUS.replace("VarValue$ X", "VarValue$ X | SubAbility$ More"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
