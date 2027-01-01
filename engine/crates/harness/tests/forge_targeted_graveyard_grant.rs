//! D-1587. See docs/rules-notes/d1587-targeted-graveyard-grant.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, layers::controller_of, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const RELIC: &str = "Test Silt Sieve";
const SIEVE: &str = "Name:Test Silt Sieve\nManaCost:0\nTypes:Artifact\n\
A:AB$ Mill | Cost$ T | NumCards$ 1 | ValidTgts$ Opponent | SubAbility$ Pick | SpellDescription$ Text.\n\
SVar:Pick:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | Hidden$ True | ChangeType$ Land.TargetedPlayerCtrl | Tapped$ True | RememberChanged$ True | SubAbility$ Grant | SelectPrompt$ Choose a land\n\
SVar:Grant:DB$ Animate | Replacements$ Leave | Defined$ Remembered | Duration$ Permanent | SubAbility$ End\n\
SVar:Leave:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | ValidCard$ Card.Self | ReplaceWith$ Away | Description$ Text.\n\
SVar:Away:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | Defined$ ReplacedCard\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Target opponent mills a card. Put a land card from their graveyard onto the battlefield tapped under your control. It gains a replacement ability.";
const BOUNCE: &str = "Name:Test Tide Shift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Land | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Tide Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BLANK: &str = "Name:Test Tide Quiet\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Permanent | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SIEVE, BOUNCE, BREAK, BLANK], &[]),
        1587,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, RELIC);
    sc.cards(
        A,
        Hand,
        &[
            "Test Tide Shift",
            "Test Tide Quiet",
            "Test Tide Crack",
            "Test Tide Crack",
        ],
    );
    sc.card(A, Graveyard, "Swamp");
    sc.card(C, Graveyard, "Plains");
    sc
}
#[test]
fn after_milling_the_controller_must_pick_only_from_the_targeted_graveyard() {
    for old in [true, false] {
        let mut sc = setup();
        let land = sc.card(B, Graveyard, "Island");
        sc.card(B, Graveyard, RELIC);
        sc.card(B, Library, "Mountain");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(A, Battlefield, RELIC).unwrap())).join(" ");
        assert!(
            words.contains("Target opponent")
                && words.contains("tapped")
                && words.contains("exile"),
            "{words}"
        );
        s.activate(RELIC).target_player(B).pass_all();
        assert_eq!(s.who(), A);
        assert_eq!(
            s.kind(),
            ChoiceKind::ChooseFrom {
                owner: B,
                zone: Graveyard
            }
        );
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        let new = s.find(B, Graveyard, "Mountain").unwrap();
        assert_eq!(s.options().len(), 2);
        for card in [land, new] {
            assert!(s.has(|_, o| *o == OptionDesc::Card { card }));
        }
        assert!(player_view(&s.st, B).decision.is_none());
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            let (card, name) = if old {
                (land, "Island")
            } else {
                (new, "Mountain")
            };
            g.pick("choose", |_, o| *o == OptionDesc::Card { card });
            let id = g.find(B, Battlefield, name).unwrap();
            assert_eq!(controller_of(&g.st, id), A);
            assert!(g.st.object(id).tapped);
            let source = g.find(A, Battlefield, RELIC).unwrap();
            g.cast("Test Tide Crack").target_object(source).pass_all();
            g.cast(if old {
                "Test Tide Shift"
            } else {
                "Test Tide Crack"
            })
            .target_object(id)
            .pass_all();
            assert!(g.find(B, Exile, name).is_some());
            assert!(g.find(B, Hand, name).is_none());
            assert!(g.find(B, Graveyard, name).is_none());
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn suppressing_the_granted_ability_allows_a_normal_zone_change() {
    let mut sc = setup();
    sc.card(B, Library, "Island");
    let mut s = Script::new(sc.build());
    s.activate(RELIC).target_player(B).pass_all();
    if matches!(s.kind(), ChoiceKind::ChooseFrom { .. }) {
        s.pick("land", |_, _| true);
    }
    let id = s.find(B, Battlefield, "Island").unwrap();
    s.cast("Test Tide Quiet")
        .target_object(id)
        .pass_all()
        .cast("Test Tide Shift")
        .target_object(id)
        .pass_all();
    assert!(s.find(B, Hand, "Island").is_some());
    assert!(s.find(B, Exile, "Island").is_none());
}
#[test]
fn no_candidate_leaves_other_graveyards_untouched() {
    let mut sc = setup();
    sc.card(B, Library, RELIC);
    let mut s = Script::new(sc.build());
    s.activate(RELIC).target_player(B).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(s.find(C, Graveyard, "Plains").is_some());
    assert!(s.find(A, Graveyard, "Swamp").is_some());
}
#[test]
fn reject_other_subjects_and_ambiguous_choices() {
    for bad in [
        SIEVE.replace("GainControl$ True", "GainControl$ False"),
        SIEVE.replace("Land.TargetedPlayerCtrl", "Land.TriggeringPlayerCtrl"),
        SIEVE.replace("Tapped$ True", "Tapped$ True | ChangeNum$ 2"),
        SIEVE.replace("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
        SIEVE.replace("Defined$ ReplacedCard", "Defined$ Self"),
        SIEVE.replace("Destination$ Exile", "Destination$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
