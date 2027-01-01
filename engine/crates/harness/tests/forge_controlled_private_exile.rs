//! D-2238. See docs/rules-notes/d2238-controlled-private-exile.md.
mod knowledge;
use card_model::{CardDefId, CreatureType, ExilePlay, ExileSpend, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId,
    actions::move_object,
    client::{EventView, Seat},
    hash::stable_hash,
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::{LibraryPosition, Zone::*},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
use serde::Serialize;
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Quiet Mage";
const HOST:&str="Name:Test Quiet Mage
ManaCost:0
Types:Creature Wizard
PT:1/3
AlternateMode:Adventure
Oracle:

ALTERNATE

Name:Test Resting Spell
ManaCost:0
Types:Sorcery Adventure
A:SP$ Dig | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | ExileFaceDown$ True | WithMayLook$ True | RememberChanged$ True | SubAbility$ Grant
SVar:Grant:DB$ Effect | StaticAbilities$ Rule | RememberObjects$ RememberedCard | ForgetOnMoved$ Exile | Duration$ Permanent | SubAbility$ End
SVar:Rule:Mode$ Continuous | MayPlay$ True | CheckSVar$ Count | Affected$ Card.IsRemembered | AffectedZone$ Exile
SVar:End:DB$ Cleanup | ClearRemembered$ True
SVar:Count:Count$Valid Wizard.YouCtrl
Oracle:Text.";
const FOX: &str = "Name:Test Quiet Fox\nManaCost:G\nTypes:Creature Fox\nPT:2/2\nOracle:";
const GHOST: &str = "Name:Test Quiet Spirit\nManaCost:0\nTypes:Creature Spirit\nPT:2/1\nOracle:";
const BREAK: &str = "Name:Test Quiet Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const SHIFTER: &str = "Name:Test Quiet Shifter\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
fn scene(top: &[&str]) -> Scenario {
    assert_eq!(forge_test_blockers(HOST), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, FOX, GHOST, BREAK, SHIFTER], &[]),
        2238,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(A, Library, top);
    sc
}
fn can_land(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. }))
}
fn hidden_spell(game: &Script, o: &OptionDesc) -> bool {
    matches!(o,OptionDesc::CastSpell{card} if game.st.object(*card).face_down.is_some())
}
fn adventure(s: &mut Script) {
    s.cast_face("Test Resting Spell").pass_all();
}
#[test]
fn original_adventure_is_playable_immediately_and_can_supply_the_subtype() {
    let mut s = Script::new(scene(&["Forest", "Test Quiet Fox"]).build());
    adventure(&mut s);
    assert!(!can_land(&s));
    assert!(s.can_cast(NAME));
    assert_eq!(
        player_view(&s.st, A)
            .exile
            .iter()
            .filter(|o| o.underneath.is_some())
            .count(),
        2
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.cast(NAME).pass_all();
        assert!(can_land(game));
        assert!(!game.has(hidden_spell));
        game.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
        game.pick("play the fox", hidden_spell).pay().pass_all();
        assert!(game.st.zones.exile.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn losing_the_last_matching_permanent_suspends_play_but_not_looking() {
    let mut sc = scene(&["Test Quiet Spirit", "Forest"]);
    let wizard = sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Quiet Fall", "Test Quiet Shifter"]);
    let mut s = Script::new(sc.build());
    adventure(&mut s);
    assert!(can_land(&s) && s.has(hidden_spell));
    s.cast("Test Quiet Fall").target_object(wizard).pass_all();
    assert!(!can_land(&s) && !s.has(hidden_spell));
    assert_eq!(
        player_view(&s.st, A)
            .exile
            .iter()
            .filter(|o| o.underneath.is_some())
            .count(),
        2
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.cast("Test Quiet Shifter").pass_all();
        assert!(can_land(game) && game.has(hidden_spell));
        game.pick("play the spirit", hidden_spell).pass_all();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn look_precedes_the_moves_and_only_the_controller_knows_the_cards() {
    let mut redacted = None;
    for top in [
        ["Forest", "Test Quiet Spirit"],
        ["Test Quiet Fox", "Island"],
    ] {
        let mut sc = scene(&top);
        sc.card(A, Battlefield, NAME);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        let text = rules_text(&s.st.card_def(s.find(A, Hand, NAME).unwrap()).faces[0]).join(" ");
        assert!(
            text.contains("face down") && text.contains("control a Wizard"),
            "{text}"
        );
        adventure(&mut s);
        let first = s
            .events
            .iter()
            .position(|e| matches!(e,Event::LookedAt{player:A,cards} if cards.len()==2))
            .unwrap();
        assert!(
            !s.events[..first]
                .iter()
                .any(|e| matches!(e, Event::ZoneChange { to: Exile, .. }))
        );
        let mut reports = Vec::new();
        for seat in [Seat::Player(B), Seat::Spectator] {
            let mut redactor = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut events = Vec::new();
            for e in &s.events {
                let sent = redactor.redact(std::slice::from_ref(e));
                model.check(e, &sent);
                events.extend(sent);
            }
            let v = seat_view(&s.st, seat);
            model.check_view(&s.st, &v);
            assert_eq!(
                v.exile
                    .iter()
                    .filter(|o| o.card == CardDefId::FORETOLD && o.underneath.is_none())
                    .count(),
                2
            );
            reports.push((v, events));
        }
        if let Some(previous) = redacted {
            assert_eq!(reports, previous);
        }
        redacted = Some(reports);
    }
}

#[test]
fn partial_library_and_new_public_object_do_not_carry_unrelated_access() {
    let mut sc = scene(&["Test Quiet Spirit"]);
    sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    adventure(&mut s);
    let old =
        s.st.zones
            .exile
            .iter()
            .copied()
            .find(|&id| s.st.object(id).face_down.is_some())
            .unwrap();
    assert!(s.has(hidden_spell));
    let moved = move_object(&mut s.st, old, Graveyard, LibraryPosition::Top, None);
    let new = move_object(&mut s.st, moved, Exile, LibraryPosition::Top, None);
    assert!(!engine_core::players::may_play_face(&s.st, A, new, 0));
    assert!(s.st.object(new).face_down.is_none());
}

#[test]
fn existing_permission_hashes_and_json_are_unchanged() {
    #[derive(Serialize)]
    struct Prior {
        cast_only: bool,
        spend: ExileSpend,
        #[serde(skip_serializing_if = "core::ops::Not::not")]
        creature_only: bool,
        #[serde(skip_serializing_if = "core::ops::Not::not")]
        permanent_only: bool,
    }
    for (cast_only, creature_only, permanent_only, spend) in [
        (false, false, false, ExileSpend::Normal),
        (true, false, false, ExileSpend::AnyType),
        (true, true, false, ExileSpend::Normal),
        (true, false, true, ExileSpend::AnyColor),
    ] {
        let previous = Prior {
            cast_only,
            creature_only,
            permanent_only,
            spend,
        };
        let old = serde_json::to_string(&previous).unwrap();
        let current: ExilePlay = serde_json::from_str(&old).unwrap();
        assert_eq!(serde_json::to_string(&current).unwrap(), old);
        assert_eq!(stable_hash(&previous), stable_hash(&current));
        let conditional = ExilePlay {
            requires_control: CreatureType::named("Wizard"),
            ..current
        };
        assert_ne!(stable_hash(&conditional), stable_hash(&current));
    }
}
#[test]
fn unsupported_subtypes_counts_visibility_and_prices_are_blocked() {
    for (from, to) in [
        ("Wizard.YouCtrl", "Wizard.OppCtrl"),
        ("Wizard.YouCtrl", "Wizard.YouCtrl+Tapped"),
        ("Wizard.YouCtrl", "NotASubtype.YouCtrl"),
        ("CheckSVar$ Count", "CheckSVar$ Count | SVarCompare$ GE2"),
        ("ChangeNum$ All", "ChangeNum$ 1"),
        ("WithMayLook$ True", "WithMayLook$ False"),
        ("MayPlay$ True", "MayPlay$ True | MayPlayIgnoreColor$ True"),
        ("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(
            !forge_test_blockers(&HOST.replace(from, to)).is_empty(),
            "{from} => {to}"
        );
    }
}
