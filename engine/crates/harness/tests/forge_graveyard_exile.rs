//! D-898. Invented scripts. See docs/rules-notes/d898-graveyard-exile.md.

use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, rooms::Door,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const VAULT: &str = "Test Gate // Test Vault";
const SPELL: &str = "Name:Test Claim\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ Effect | StaticAbilities$ Grant | ReplacementEffects$ Banish | SpellDescription$ Text.\n\
    SVar:Grant:Mode$ Continuous | Affected$ Card.YouCtrl | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\n\
    SVar:Banish:Event$ Moved | ActiveZones$ Command | Destination$ Graveyard | ValidCard$ Card.!token+YouOwn | ReplaceWith$ Away | Description$ Text.\n\
    SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const ROOM: &str = "Name:Test Gate\nManaCost:0\nTypes:Enchantment Room\n\
    S:Mode$ Continuous | Affected$ Land.YouOwn | MayPlay$ True | AffectedZone$ Graveyard | Description$ Text.\n\
    AlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
    Name:Test Vault\nManaCost:0\nTypes:Enchantment Room\n\
    T:Mode$ UnlockDoor | ValidPlayer$ You | ValidCard$ Card.Self | ThisDoor$ True | Execute$ Recover | TriggerDescription$ Text.\n\
    SVar:Recover:DB$ Effect | StaticAbilities$ Grant | ReplacementEffects$ Banish\n\
    SVar:Grant:Mode$ Continuous | Affected$ Card.YouCtrl+nonLand | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\n\
    SVar:Banish:Event$ Moved | ActiveZones$ Command | Destination$ Graveyard | ValidCard$ Card.!token+YouOwn | ReplaceWith$ Away | Description$ Text.\n\
    SVar:Away:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const DRAW: &str = "Name:Test Read\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MILL: &str = "Name:Test Mill\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const DESTROY: &str = "Name:Test Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/1\nOracle:";

fn scenario() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, ROOM, DRAW, MILL, DESTROY, FOX], &[]),
        898,
    );
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}

fn play_land(id: ObjectId) -> OptionDesc {
    OptionDesc::PlayLand { card: id }
}
fn cast(id: ObjectId) -> OptionDesc {
    OptionDesc::CastSpell { card: id }
}

#[test]
fn cr_611_2c_play_own_cards_until_cleanup_with_normal_land_limit_and_costs() {
    let mut sc = scenario();
    let claim = sc.card(A, Hand, "Test Claim");
    let land = sc.card(A, Graveyard, "Forest");
    let other = sc.card(A, Graveyard, "Forest");
    let read = sc.card(A, Graveyard, "Test Read");
    let theirs = sc.card(B, Graveyard, "Test Read");
    sc.card(A, Graveyard, "Test Fox");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(claim)).join(" ");
    assert!(
        text.contains("Until end of turn, you may play lands and cast spells")
            && text.contains("exile it instead"),
        "{text}"
    );
    assert!(!s.options().contains(&play_land(land)));
    s.cast("Test Claim").pass_all();
    assert!(s.find(A, Exile, "Test Claim").is_some());
    assert!(!s.can_cast("Test Fox"));
    assert!(s.options().contains(&cast(read)));
    assert!(!s.options().contains(&cast(theirs)));
    s.pick("play land", |_, o| *o == play_land(land));
    assert!(!s.options().contains(&play_land(other)));
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Fox").pay().pass_all();
        assert!(g.find(A, Battlefield, "Test Fox").is_some());
        g.cast("Test Read").pass_all();
        assert!(g.find(A, Exile, "Test Read").is_some());
        assert!(g.find(B, Graveyard, "Test Read").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_611_2a_709_5h_source_leaving_before_the_trigger_resolves_does_not_end_the_rules() {
    let mut sc = scenario();
    sc.cards(A, Hand, &[VAULT, "Test Crack", "Test Mill"]);
    let land = sc.card(A, Graveyard, "Forest");
    sc.card(A, Graveyard, "Test Read");
    let mut s = Script::new(sc.build());
    s.cast_face("Test Vault").pass_all();
    let room = s.find(A, Battlefield, VAULT).unwrap();
    assert!(!s.can_cast("Test Read"));
    s.cast("Test Crack").target_object(room).pass_all();
    assert!(s.find(A, Graveyard, VAULT).is_some());
    s.pass_all();
    assert!(!s.options().contains(&play_land(land)));
    assert!(s.can_cast("Test Read"));
    s.cast("Test Mill").target_player(A).pass_all();
    assert!(s.find(A, Exile, "Island").is_some());
    assert!(s.find(A, Exile, "Test Mill").is_some());
    s.cast("Test Read").pass_all();
    assert!(s.find(A, Exile, "Test Read").is_some());
}

#[test]
fn cr_514_2_a_permanent_land_permission_and_a_turn_long_spell_permission_expire_independently() {
    let mut sc = scenario();
    sc.card(A, Hand, VAULT);
    sc.card(A, Hand, "Test Mill");
    let land = sc.card(A, Graveyard, "Forest");
    sc.card(A, Graveyard, "Test Read");
    let mut s = Script::new(sc.build());
    s.cast_face("Test Gate").pass_all();
    assert!(s.options().contains(&play_land(land)));
    assert!(!s.can_cast("Test Read"));
    s.pick("open", |_, o| {
        matches!(
            o,
            OptionDesc::UnlockDoor {
                door: Door::Right,
                ..
            }
        )
    })
    .pass_all();
    assert!(s.options().contains(&play_land(land)) && s.can_cast("Test Read"));
    for _ in 0..120 {
        if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert!(s.options().contains(&play_land(land)));
    assert!(!s.can_cast("Test Read"));
    s.cast("Test Mill").target_player(A).pass_all();
    assert!(s.find(A, Graveyard, "Island").is_some());
    assert!(s.find(A, Graveyard, "Test Mill").is_some());
}

#[test]
fn cr_614_replacement_checks_ownership_and_includes_unrelated_cards() {
    let mut sc = scenario();
    let fox = sc.card(B, Battlefield, "Test Fox");
    sc.cards(A, Hand, &["Test Claim", "Test Crack", "Test Mill"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Claim").pass_all();
    s.cast("Test Mill").target_player(B).pass_all();
    s.cast("Test Crack").target_object(fox).pass_all();
    assert!(s.find(A, Exile, "Test Crack").is_some());
    assert!(s.find(B, Graveyard, "Test Fox").is_some());
    assert!(s.find(B, Graveyard, "Island").is_some());
}

#[test]
fn reject_incorrect_scopes_and_unhandled_replacement_steps() {
    for bad in [
        SPELL.replace("ActiveZones$ Command", "ActiveZones$ Battlefield"),
        SPELL.replace("Card.!token+YouOwn", "Card.!token+YouCtrl"),
        SPELL.replace("Origin$ All", "Origin$ Stack"),
        SPELL.replace("ReplacedCard", "Targeted"),
        SPELL.replace("ReplacedCard", "ReplacedCard | Unknown$ True"),
        SPELL.replace("Destination$ Exile", "Destination$ Hand"),
        SPELL.replace(
            "StaticAbilities$ Grant",
            "StaticAbilities$ Grant | Duration$ Permanent",
        ),
        ROOM.replace("Card.YouCtrl+nonLand", "Card.OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
