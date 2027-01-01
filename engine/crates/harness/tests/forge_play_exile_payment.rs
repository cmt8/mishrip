//! D-2365. See docs/rules-notes/d2365-play-exile-payment.md.
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Veiled Grove";
const MIST: &str = "Name:Test Veiled Grove\nManaCost:3 G\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Create | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Create:DB$ Manifest\n\
A:AB$ Effect | Cost$ Exile<1/Permanent.faceDown> | RememberObjects$ ExiledCards | StaticAbilities$ Permit | ExileOnMoved$ Exile | SpellDescription$ Text.\n\
SVar:Permit:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\nOracle:Text.";
const PLANT: &str = "Name:Test Veiled Seed\nManaCost:0\nTypes:Instant\nA:SP$ Manifest | SpellDescription$ Text.\nOracle:Text.";
const AID: &str = "Name:Test Veiled Rain\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const WIN: &str = "Name:Test Veiled Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Veiled Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MIST, PLANT, AID, WIN, BREAK], &[]),
        2365,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc
}
fn down(s: &Script) -> ObjectId {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .find(|id| s.st.object(*id).face_down == Some(FaceDown::Manifest))
        .unwrap()
}
fn can_activate(s: &Script) -> bool {
    s.has(|g, o| matches!(o,OptionDesc::ActivateAbility{source,..} if g.name(*source)==NAME))
}
fn exile(s: &mut Script, id: ObjectId) {
    s.activate(NAME);
    assert_eq!(s.kind(), ChoiceKind::ExilePermanents);
    assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
    s.pick("exile", |_, o| *o == OptionDesc::Card { card: id });
    assert!(!s.st.still_there(id));
    assert_eq!(s.count(|e| matches!(e, Event::TurnedFaceUp { .. })), 0);
}
#[test]
fn the_activator_can_cast_the_exiled_card_for_its_normal_cost_even_after_source_removal() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &["Test Veiled Dust", "Test Veiled Claim"]);
    sc.card(B, Hand, "Test Veiled Seed");
    sc.card(B, Library, "Test Veiled Rain");
    let mut s = Script::new(sc.build());
    let source = s.find(A, Battlefield, NAME).unwrap();
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("face-down")
            && words.contains("face up")
            && words.contains("that card this turn"),
        "{words}"
    );
    s.pass().cast("Test Veiled Seed").pass_all();
    let hidden = down(&s);
    assert!(!can_activate(&s));
    s.cast("Test Veiled Claim").target_object(hidden).pass_all();
    assert!(can_activate(&s));
    exile(&mut s, hidden);
    let moved = s.find(B, Exile, "Test Veiled Rain").unwrap();
    assert_eq!(s.st.object(moved).face_down, None);
    assert!(!s.can_cast("Test Veiled Rain"));
    s.cast("Test Veiled Dust").target_object(source).pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert!(g.can_cast("Test Veiled Rain"));
        g.cast("Test Veiled Rain").pay().pass_all();
        assert!(
            g.st.object(g.find(A, Battlefield, "Forest").unwrap())
                .tapped
        );
        assert_eq!(g.st.player(A).life, 43);
        assert!(!g.st.still_there(moved));
        assert!(g.find(B, Graveyard, "Test Veiled Rain").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn play_the_land_once_only_if_a_land_play_is_available() {
    for use_first in [false, true] {
        let mut sc = setup();
        sc.card(A, Hand, "Test Veiled Seed");
        let first = sc.card(A, Hand, "Island");
        let mut s = Script::new(sc.build());
        s.cast("Test Veiled Seed").pass_all();
        let land = down(&s);
        if use_first {
            s.pick("island", |_, o| *o == OptionDesc::PlayLand { card: first });
        }
        exile(&mut s, land);
        let forest = s.find(A, Exile, "Forest").unwrap();
        s.pass_all();
        let play = OptionDesc::PlayLand { card: forest };
        assert_eq!(s.options().contains(&play), !use_first);
        if !use_first {
            s.pick("forest", |_, o| *o == play);
            assert!(s.find(A, Battlefield, "Forest").is_some());
            assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        }
    }
}
#[test]
fn the_manifested_card_can_stay_in_exile_and_permission_expires_at_cleanup() {
    let mut sc = setup();
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Library, "Test Veiled Rain");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pass_all()
        .pick("manifest", |_, o| matches!(o, OptionDesc::Accept));
    let hidden = down(&s);
    exile(&mut s, hidden);
    s.pass_all();
    assert!(s.can_cast("Test Veiled Rain"));
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    s.pass();
    assert_eq!(s.who(), A);
    assert!(!s.can_cast("Test Veiled Rain"));
    assert!(s.find(A, Exile, "Test Veiled Rain").is_some());
}
#[test]
fn face_down_token_is_a_valid_payment_but_grants_no_play() {
    let mut sc = setup();
    let token = sc.card(A, Battlefield, "Forest");
    let o = sc.st.objects.get_mut(&token).unwrap();
    o.is_token = true;
    o.face_down = Some(FaceDown::Manifest);
    let mut s = Script::new(sc.build());
    exile(&mut s, token);
    s.pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
}
#[test]
fn reject_unrelated_permissions_or_lifetime_changes() {
    for bad in [
        MIST.replace("Affected$ Card.IsRemembered", "Affected$ Card"),
        MIST.replace("AffectedZone$ Exile", "AffectedZone$ Graveyard"),
        MIST.replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
        MIST.replace("ExileOnMoved$ Exile", "Duration$ Permanent"),
        MIST.replace("Exile<1/", "Exile<2/"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
