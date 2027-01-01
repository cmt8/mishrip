//! D-577. See docs/rules-notes/d577-linked-replacement.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, players, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Dusk Archive";
const ARCHIVE: &str = "Name:Test Dusk Archive\nManaCost:0\nTypes:Artifact\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidLKI$ Card.!token+YouDontCtrl+OppOwn | ReplaceWith$ File | Description$ Text.\n\
SVar:File:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\n\
S:Mode$ Continuous | Condition$ PlayerTurn | MayPlay$ True | Affected$ Card.ExiledWithSource | AffectedZone$ Exile | MayPlayAltManaCost$ PayLife<ConvertedManaCost> | Description$ Text.\nOracle:Text.";
const MILL: &str = "Name:Test File Dust\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Dusk Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Dusk Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const RIDER: &str = "Name:Test Dusk Rider\nManaCost:3 G\nTypes:Creature Elf\nPT:3/3\nOracle:";
const DRAIN: &str = "Name:Test Dusk Dart\nManaCost:2 R\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ARCHIVE, MILL, DROP, TAKE, RIDER, DRAIN], &[]),
        577,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc.cards(
        A,
        Hand,
        &[
            "Test File Dust",
            "Test File Dust",
            "Test Dusk Fall",
            "Test Dusk Loan",
        ],
    );
    sc
}
#[test]
fn cr_118_9_milled_spell_costs_life_and_cannot_be_exiled_again_by_its_caster() {
    let mut sc = scene();
    let unrelated = sc.card(B, Exile, "Test Dusk Dart");
    sc.card(B, Library, "Test Dusk Dart");
    let mut s = Script::new(sc.build());
    let source = s.find(A, Battlefield, NAME).unwrap();
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("you didn't control")
            && words.contains("During your turn")
            && words.contains("life equal to its mana value"),
        "{words}"
    );
    s.cast("Test File Dust").target_player(B).pay().pass_all();
    assert!(!s.can_cast("Test Dusk Dart"));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastWith{card,..}if *card==unrelated)));
    s.cast_with("Test Dusk Dart");
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_player(B).pay().pass_all();
        assert_eq!(g.st.player(A).life, 37);
        assert_eq!(g.st.player(B).life, 39);
        assert!(g.find(B, Graveyard, "Test Dusk Dart").is_some());
        assert!(!g.can_cast_with("Test Dusk Dart"));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_400_3_owner_and_prior_control_are_distinct() {
    for take in [false, true] {
        let mut sc = scene();
        let host = sc.card(B, Battlefield, "Test Dusk Rider");
        let mut s = Script::new(sc.build());
        if take {
            s.cast("Test Dusk Loan")
                .target_object(host)
                .pay()
                .pass_all();
        }
        s.cast("Test Dusk Fall")
            .target_object(host)
            .pay()
            .pass_all();
        assert_eq!(s.find(B, Graveyard, "Test Dusk Rider").is_some(), take);
        assert_eq!(s.can_cast_with("Test Dusk Rider"), !take);
    }
}
#[test]
fn cr_305_2_land_advances_only_one_play_and_no_life_is_paid() {
    let mut sc = scene();
    let hand = sc.card(A, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Test File Dust").target_player(B).pay().pass_all();
    let land = s.find(B, Exile, "Forest").unwrap();
    s.pick(
        "linked land",
        |_, o| matches!(o,OptionDesc::PlayLand{card}if *card==land),
    );
    assert_eq!(s.st.player(A).life, 40);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::PlayLand{card}if *card==hand)));
}
#[test]
fn cr_607_2b_a_different_source_cannot_reuse_the_link() {
    let mut sc = scene();
    sc.card(B, Library, "Test Dusk Dart");
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let source = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test File Dust").target_player(B).pay().pass_all();
    let exiled = s.find(B, Exile, "Test Dusk Dart").unwrap();
    assert!(players::playable_elsewhere(&s.st, A).contains(&exiled));
    s.cast("Test Dusk Fall")
        .target_object(source)
        .pay()
        .pass_all()
        .cast(NAME)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(!s.can_cast_with("Test Dusk Dart"));
}
#[test]
fn cr_601_3_even_instants_must_wait_for_your_turn() {
    let mut sc = scene();
    sc.turn(B, Step::PrecombatMain);
    sc.card(B, Library, "Test Dusk Dart");
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test File Dust")
        .target_player(B)
        .pay()
        .pass_all()
        .pass();
    assert_eq!(s.who(), A);
    assert!(s.find(B, Exile, "Test Dusk Dart").is_some());
    assert!(!s.can_cast_with("Test Dusk Dart"));
}
#[test]
fn unlinked_or_changed_costs_and_unconditional_permissions_are_blocked() {
    for bad in [
        ARCHIVE.replace("YouDontCtrl", "YouCtrl"),
        ARCHIVE.replace("PayLife<ConvertedManaCost>", "0"),
        ARCHIVE.replace("Condition$ PlayerTurn | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
