//! D-955. See docs/rules-notes/d955-lasting-life.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Onyx Runner";
const CALL: &str = "Test Onyx Call";
const CROWN: &str = "Name:Test Onyx Runner\nManaCost:2\nTypes:Creature Fox\nPT:2/2\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Enable | TriggerDescription$ Text.\n\
 SVar:Enable:DB$ Effect | StaticAbilities$ Window\n\
 SVar:Window:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | MayPlay$ True | MayPlayAltManaCost$ PayLife<ConvertedManaCost> | Description$ Text.\nOracle:Text.";
const LEVER: &str = "Name:Test Onyx Lever\nManaCost:1\nTypes:Artifact\n\
 A:AB$ Effect | Cost$ T | StaticAbilities$ Window | SpellDescription$ Text.\n\
 SVar:Window:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | MayPlay$ True | MayPlayAltManaCost$ PayLife<ConvertedManaCost> | Description$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Onyx Call\nManaCost:3 U\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Onyx Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn setup(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CROWN, LEVER, SPELL, DROP], &[]),
        955,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, step);
    sc
}
fn top(s: &Script, p: PlayerId) -> Option<ObjectId> {
    player_view(&s.st, p).players[A.index()]
        .library_top
        .as_ref()
        .map(|card| card.id)
}
#[test]
fn cr_401_5_visibility_and_life_price_survive_removal_of_the_source() {
    let mut sc = setup(Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Onyx Fall");
    let next = sc.card(A, Library, CALL);
    let first = sc.card(A, Library, CALL);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("until end of turn")
            && text.contains("top card")
            && text.contains("pay life equal to its mana value"),
        "{text}"
    );
    s.pass_all();
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    s.cast("Test Onyx Fall").target_object(attacker).pass_all();
    assert_eq!(top(&s, A), None);
    assert!(!s.can_cast_with(CALL));
    s.pass_all();
    assert_eq!(top(&s, A), Some(first));
    assert_eq!(top(&s, B), None);
    assert!(!s.can_cast(CALL));
    s.cast_with(CALL);
    assert_eq!(top(&s, A), None);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_player(B);
        assert_eq!(top(g, A), Some(next));
        assert_eq!(top(g, B), None);
        assert!(!g.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        g.cast_with(CALL).target_player(B).pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 32);
        assert_eq!(g.st.player(B).life, 36);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_305_2_ordinary_land_play_then_expiration_of_both_permissions() {
    let mut sc = setup(Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Onyx Lever");
    sc.card(A, Battlefield, "Test Onyx Lever");
    let card = sc.card(A, Library, CALL);
    let land = sc.card(A, Library, "Forest");
    let mut s = Script::new(sc.build());
    s.activate("Test Onyx Lever")
        .pass_all()
        .activate("Test Onyx Lever")
        .pass_all();
    assert_eq!(top(&s, A), Some(land));
    s.pick(
        "play",
        |_, o| matches!(o,OptionDesc::PlayLand{card,..} if *card==land),
    );
    assert_eq!(top(&s, A), Some(card));
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o,OptionDesc::CastWith{card:id,..} if *id==card))
            .count(),
        1
    );
    assert_eq!(s.st.player(A).life, 40);
    s.pass_all();
    assert!(s.can_cast_with(CALL));
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    assert_eq!(top(&s, A), None);
    s.pass();
    assert!(!s.can_cast_with(CALL));
}
#[test]
fn cr_119_4_the_private_view_does_not_require_enough_life() {
    let mut sc = setup(Step::PrecombatMain);
    sc.st.players[A.index()].life = 3;
    sc.card(A, Battlefield, "Test Onyx Lever");
    let top_id = sc.card(A, Library, CALL);
    let mut s = Script::new(sc.build());
    s.activate("Test Onyx Lever").pass_all();
    assert_eq!(top(&s, A), Some(top_id));
    assert!(!s.can_cast_with(CALL));
}
#[test]
fn missing_private_access_or_a_different_scope_stays_blocked() {
    for bad in [
        CROWN.replace("MayLookAt$ You | ", ""),
        CROWN.replace("MayLookAt$ You", "MayLookAt$ Player"),
        CROWN.replace("PayLife<ConvertedManaCost>", "PayLife<1>"),
        CROWN.replace(
            "StaticAbilities$ Window",
            "StaticAbilities$ Window | Duration$ Permanent",
        ),
        CROWN.replace("Card.TopLibrary", "Creature.TopLibrary"),
        CROWN.replace("MayPlay$ True", "MayPlay$ True | MayPlayLimit$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
