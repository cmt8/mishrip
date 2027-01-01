//! D-1382. See docs/rules-notes/d1382-opponent-gain-cost.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Healing Breeze";
const BREEZE: &str = "Name:Test Healing Breeze\nManaCost:2\nTypes:Instant\n\
S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ GainLife<4/Player.Opponent> | IsPresent$ Forest.YouCtrl | Description$ Text.\n\
A:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Healing Lock\nManaCost:2\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Healing Rain\nManaCost:2\nTypes:Enchantment\n\
R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ X\nSVar:X:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const WARD: &str = "Name:Test Healing Ward\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const GROVE: &str = "Name:Test Healing Grove\nManaCost:no cost\nTypes:Land Forest\nOracle:";
const BEAR: &str = "Name:Test Healing Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/2\nOracle:";
const COUNTER: &str = "Name:Test Healing Interruption\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BREEZE, STOP, DOUBLE, WARD, BEAR, COUNTER, GROVE], &[]),
        1382,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    let id = sc.card(B, Battlefield, "Test Healing Bear");
    (sc, id)
}
#[test]
fn target_first_then_choose_an_opponent_even_through_hexproof() {
    let (mut sc, id) = scene();
    sc.card(A, Battlefield, "Forest");
    sc.card(C, Battlefield, "Test Healing Ward");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(text.contains("have an opponent gain 4 life"), "{text}");
    assert!(!s.can_cast(NAME));
    s.cast_with(NAME).target_object(id).pay();
    assert_eq!(s.kind(), ChoiceKind::OpponentGainsLife { amount: 4 });
    assert_eq!(
        s.options(),
        [
            OptionDesc::Player { player: B },
            OptionDesc::Player { player: C }
        ]
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("other opponent", |_, o| {
            *o == OptionDesc::Player { player: C }
        });
        assert_eq!(g.st.player(C).life, 44);
        assert_eq!(g.st.player(B).life, 40);
        assert!(!g.st.object(id).tapped);
        g.pass_all();
        assert!(g.st.object(id).tapped);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn prohibition_filters_one_recipient_and_doubling_still_pays() {
    let (mut sc, id) = scene();
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Battlefield, "Test Healing Lock");
    for p in [B, C] {
        sc.card(p, Battlefield, "Test Healing Rain");
    }
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).target_object(id).pay();
    assert_eq!(s.options(), [OptionDesc::Player { player: C }]);
    s.pick("only legal opponent", |_, o| {
        *o == OptionDesc::Player { player: C }
    })
    .pass_all();
    assert_eq!(s.st.player(C).life, 48);
    assert_eq!(s.st.player(B).life, 40);
    assert!(s.st.object(id).tapped);
}
#[test]
fn all_banned_or_without_own_forest_only_regular_cost_remains() {
    for forest in [false, true] {
        let (mut sc, id) = scene();
        sc.card(B, Battlefield, "Forest");
        sc.card(A, Battlefield, "Island");
        sc.card(A, Battlefield, if forest { "Forest" } else { "Island" });
        if forest {
            for p in [B, C] {
                sc.card(p, Battlefield, "Test Healing Lock");
            }
        }
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast_with(NAME));
        s.cast(NAME).target_object(id).pay().pass_all();
        assert!(s.st.object(id).tapped);
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.st.player(C).life, 40);
    }
}
#[test]
fn countering_the_spell_does_not_reverse_payment() {
    let (mut sc, id) = scene();
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Healing Interruption");
    let mut s = Script::new(sc.build());
    s.cast_with(NAME)
        .target_object(id)
        .pay()
        .pick("pay", |_, o| *o == OptionDesc::Player { player: B });
    let spell = s.find(A, Stack, NAME).unwrap();
    s.cast("Test Healing Interruption")
        .target_object(spell)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.player(B).life, 44);
    assert!(!s.st.object(id).tapped);
}
#[test]
fn reject_changed_cost_forms() {
    for cost in [
        "GainLife<4/You>",
        "GainLife<X/Player.Opponent>",
        "GainLife<0/Player.Opponent>",
        "GainLife<4/Player.Opponent> PayLife<1>",
    ] {
        assert!(
            !forge_test_blockers(
                &BREEZE
                    .replace("GainLife<4/Player.Opponent>", cost)
                    .replace("Forest.YouCtrl", "Creature.YouCtrl")
            )
            .is_empty(),
            "{cost}"
        );
    }
}
