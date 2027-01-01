//! D-1609. See docs/rules-notes/d1609-extra-target-cost.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sunburst";
const SPELL:&str="Name:Test Sunburst
ManaCost:X R
Types:Instant
S:Mode$ RaiseCost | ValidCard$ Card.Self | Type$ Spell | Amount$ More | Relative$ True | EffectZone$ All | Description$ Text.
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ X | TargetMin$ 0 | TargetMax$ Total | DivideEvenly$ RoundedDown | SpellDescription$ Text.
SVar:X:Count$xPaid
SVar:Total:SVar$Seats/Plus.Others
SVar:Seats:PlayerCountPlayers$Amount
SVar:Others:Count$Valid Any
SVar:More:TargetedObjects$Amount/Minus.1
Oracle:Text.";
const SEEK:&str="Name:Test Blue Search
ManaCost:U
Types:Instant
S:Mode$ RaiseCost | ValidCard$ Card.Self | Type$ Spell | Amount$ Extra | Relative$ True | Cost$ W U | EffectZone$ All | Description$ Text.
SVar:Extra:TargetedObjects$Amount/Minus.1
A:SP$ Pump | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ Seats | SubAbility$ Search | SpellDescription$ Text.
SVar:Search:DB$ Investigate | Num$ Total | SpellDescription$ Text.
SVar:Seats:PlayerCountPlayers$Amount
SVar:Total:Count$Valid Creature.TargetedPlayerCtrl
Oracle:Text.";
const CLUE: &str = "Name:Test Clue\nManaCost:no cost\nTypes:Artifact Clue\nOracle:";
const FOX: &str = "Name:Test Red Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/6\nOracle:";
const LIFT: &str = "Name:Test Mist\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn scene(lands: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SPELL, SEEK, FOX, LIFT, SHIELD],
            &[("c_a_clue_draw", CLUE)],
        ),
        1609,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, lands);
    sc.cards(A, Hand, &[NAME, "Test Blue Search", "Test Mist"]);
    sc.card(B, Hand, "Test Veil");
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn finish(s: &mut Script) {
    if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
        s.respond(Response::Pick(vec![]));
    }
    s.pay();
}
#[test]
fn pay_for_all_targets_and_divide_only_among_legal_targets_on_resolution() {
    let mut sc = scene(&["Mountain"; 8]);
    let first = sc.card(A, Battlefield, "Test Red Fox");
    let second = sc.card(B, Battlefield, "Test Red Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("costs {1} more")
            && !text.contains("Strive")
            && text.contains("divided evenly"),
        "{text}"
    );
    s.cast(NAME)
        .x(5)
        .target_object(first)
        .target_object(second)
        .target_player(B);
    assert!(!matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    s.pay();
    assert_eq!(player_view(&s.st, B).stack[0].spent_to_cast.total(), 8);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.cast("Test Mist")
        .target_object(first)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(second).damage_marked, 2);
    assert_eq!(s.st.player(B).life, 38);
    restored.pass_all();
    assert_eq!(restored.st.object(second).damage_marked, 1);
    assert_eq!(restored.st.object(first).damage_marked, 1);
    assert_eq!(restored.st.player(B).life, 39);
}
#[test]
fn zero_targets_and_more_targets_than_x_are_both_legal() {
    for (x, n) in [(4, 0), (0, 1), (1, 2), (3, 1)] {
        let mut s = Script::new(scene(&["Mountain"; 5]).build());
        s.cast(NAME).x(x);
        for p in [B, A].into_iter().take(n) {
            s.target_player(p);
        }
        finish(&mut s);
        assert_eq!(
            player_view(&s.st, B).stack[0].spent_to_cast.total(),
            1 + x + n.saturating_sub(1) as u32
        );
        s.pass_all();
        assert_eq!(s.st.player(B).life, if x == 3 { 37 } else { 40 });
        assert_eq!(s.st.player(A).life, 40);
        assert!(s.find(A, Graveyard, NAME).is_some());
    }
}
#[test]
fn colored_increase_for_extra_players_and_a_single_legal_group_total() {
    for shield in [false, true] {
        let mut sc = scene(&["Island", "Island", "Plains"]);
        sc.card(A, Battlefield, "Test Red Fox");
        sc.cards(B, Battlefield, &["Test Red Fox"; 2]);
        let mut s = Script::new(sc.build());
        s.cast("Test Blue Search")
            .target_player(A)
            .target_player(B)
            .pay();
        assert_eq!(player_view(&s.st, B).stack[0].spent_to_cast.total(), 3);
        if shield {
            s.pass().cast("Test Veil").pay().pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Investigated { player: A, .. })),
            if shield { 1 } else { 3 }
        );
    }
    let mut s = Script::new(scene(&["Island"; 3]).build());
    s.cast("Test Blue Search").target_player(A);
    assert!(!matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
}
#[test]
fn reject_other_rounding_cost_expressions_and_target_bounds() {
    for bad in [
        SPELL.replace("RoundedDown", "RoundedUp"),
        SPELL.replace("TargetedObjects$Amount/Minus.1", "TargetedObjects$Amount"),
        SPELL.replace("Count$Valid Any", "Count$Valid Creature"),
        SPELL.replace("TargetMin$ 0", "TargetMin$ 1"),
        SPELL.replace("Relative$ True", "Relative$ True | Cost$ 0"),
        SEEK.replace("Cost$ W U", "Cost$ X"),
        SEEK.replace("Creature.TargetedPlayerCtrl", "Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
