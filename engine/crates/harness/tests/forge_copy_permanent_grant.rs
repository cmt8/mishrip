//! D-1274. CR 400.7a and 707.10. Invented spells and triggers.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, PlayerId, Response,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand, Stack},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LENS: &str = "Name:Test Echo Lens\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Card.wasCastFromExile | ValidActivatingPlayer$ You | Execute$ Echo | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True | RememberNewCard$ True | SubAbility$ Gift\n\
 SVar:Gift:DB$ Animate | ConditionDefined$ Remembered | ConditionPresent$ Permanent | Defined$ Remembered | Keywords$ Haste | Triggers$ Fade | Duration$ Permanent | SubAbility$ Done\n\
 SVar:Fade:Mode$ Phase | Phase$ End of Turn | Execute$ Sac | TriggerDescription$ Text.\n\
 SVar:Sac:DB$ Sacrifice\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Whenever you cast a spell from exile, copy it. You may choose new targets for the copy. If it's a permanent spell, the copy gains haste and \"At the beginning of the end step, sacrifice this permanent.\"";
const SHOW: &str = "Name:Test Find Trail\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant | SpellDescription$ Text.\n\
 SVar:Grant:DB$ Effect | StaticAbilities$ Play | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Play:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.\nOracle:Exile the top card of your library. Until end of turn, you may play that card.";
const OWL: &str = "Name:Test Echo Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nOracle:";
const IMAGE: &str = "Name:Test Portrait\nManaCost:0\nTypes:Instant\n\
 A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Copy target creature.";
const ZAP: &str = "Name:Test Echo Bolt\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Refusal\nManaCost:0\nTypes:Instant\n\
 A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Shatter Lens\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn ready(top: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LENS, SHOW, OWL, IMAGE, ZAP, DENY, BREAK], &[]),
        1274,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, top, 8);
    sc.library(B, "Forest", 8);
    let id = sc.card(A, Battlefield, "Test Echo Lens");
    sc.cards(
        A,
        Hand,
        &[
            "Test Find Trail",
            "Test Portrait",
            "Test Shatter Lens",
            "Test Refusal",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("the copy gains haste") && text.contains("sacrifice this permanent"),
        "{text}"
    );
    s.cast("Test Find Trail").pay();
    assert_eq!(s.st.stack.len(), 1, "casting from hand");
    s.pass_all();
    s
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn end_step(s: &mut Script) {
    for _ in 0..70 {
        if s.st.turn.step == Step::End && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            kind => panic!("unexpected choice {kind:?}"),
        }
    }
    panic!("missed end step")
}

#[test]
fn grant_follows_the_spell_copy_but_is_not_a_copiable_value() {
    let mut s = ready("Test Echo Owl");
    s.cast("Test Echo Owl").pay().pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all().pass_all();
    let token = tokens(&s)[0];
    assert!(chars(&s.st, token).has(Keyword::Haste));
    let original =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.name(id) == "Test Echo Owl" && !s.st.object(id).is_token)
            .unwrap();
    assert!(!chars(&s.st, original).has(Keyword::Haste));
    s.cast("Test Portrait").target_object(token).pass_all();
    let later = tokens(&s).into_iter().find(|&id| id != token).unwrap();
    assert!(!chars(&s.st, later).has(Keyword::Haste));
    s.cast("Test Shatter Lens")
        .target("Test Echo Lens")
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Echo Lens").is_some());
    end_step(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(tokens(&s), [later]);
    assert!(s.st.zones.battlefield.contains(&original));
}

#[test]
fn last_known_spell_is_copied_after_the_original_was_countered() {
    let mut s = ready("Test Echo Owl");
    s.cast("Test Echo Owl").pay();
    let id = s.find(A, Stack, "Test Echo Owl").unwrap();
    s.cast("Test Refusal").target_object(id).pass_all();
    assert!(s.find(A, Graveyard, "Test Echo Owl").is_some());
    s.pass_all().pass_all();
    assert!(chars(&s.st, tokens(&s)[0]).has(Keyword::Haste));
    end_step(&mut s);
    s.pass_all();
    assert!(tokens(&s).is_empty());
}

#[test]
fn instant_can_be_retargeted_and_creates_no_end_step_trigger() {
    let mut s = ready("Test Echo Bolt");
    s.cast("Test Echo Bolt").target_player(B).pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
    s.target_player(A).pass_all().pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (38, 38));
    end_step(&mut s);
    assert!(s.st.stack.is_empty());
}

#[test]
fn malformed_grants_are_rejected() {
    for bad in [
        LENS.replace("ConditionPresent$ Permanent", "ConditionPresent$ Creature"),
        LENS.replace("Duration$ Permanent", "Duration$ EOT"),
        LENS.replace("Keywords$ Haste", "Keywords$ Flying"),
        LENS.replace("DB$ Sacrifice", "DB$ Destroy"),
        LENS.replace("Phase$ End of Turn", "Phase$ Upkeep"),
        LENS.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
