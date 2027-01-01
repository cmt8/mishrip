//! D-966. See docs/rules-notes/d966-owner-cast.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Harbor Clerk";
const CAT: &str = "Test Wharf Cat";
const TAKE: &str = "Test Take a Number";
const KILL: &str = "Test Close the Door";
const SOURCE: &str = "Name:Test Harbor Clerk\nManaCost:0\nTypes:Creature Advisor\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Store | TriggerDescription$ Text.\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Store | TriggerZones$ Battlefield | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:Store:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Permanent.nonLand | TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Lend\n\
 SVar:Lend:DB$ Effect | RememberObjects$ Targeted | StaticAbilities$ Permit | ForgetOnMoved$ Exile | EffectOwner$ TargetedOwner | Duration$ Permanent\n\
 SVar:Permit:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
 T:Mode$ SpellCast | ValidCard$ Card.!wasCastFromTheirHand | ValidActivatingPlayer$ Player.Other | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ Draw\nOracle:File a permanent. While filed, its owner may cast it.";
const FOX: &str = "Name:Test Wharf Cat\nManaCost:U\nTypes:Creature Cat\nPT:2/1\nK:Flash\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Cat Port\nManaCost:no cost\nTypes:Land Island\nOracle:";
const STEAL: &str = "Name:Test Take a Number\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Close the Door\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, FOX, STEAL, BREAK], &[]),
        966,
    );
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.cards(A, Hand, &[NAME, KILL, TAKE]);
    sc
}
fn can_cast(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==id))
}
fn entry(s: &mut Script, id: ObjectId) {
    s.cast(NAME).pass_all().target_object(id).pass_all();
}
#[test]
fn cr_400_7j_only_the_owner_can_recast_the_exact_card_after_a_control_change() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, CAT);
    let other = sc.card(B, Exile, CAT);
    sc.card(B, Battlefield, "Island");
    sc.card(A, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.cast(TAKE).target_object(id).pass_all();
    assert_eq!(controller_of(&s.st, id), A);
    entry(&mut s, id);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("up to one target nonland")
            && text.contains("its owner may cast it")
            && text.contains("hand"),
        "{text}"
    );
    let exiled = s
        .events
        .iter()
        .find_map(|e| match e {
            Event::MayPlay { player, cards, .. } if *player == B => Some(cards[0]),
            _ => None,
        })
        .unwrap();
    assert_ne!(exiled, other);
    assert!(!can_cast(&s, exiled));
    s.pass();
    assert!(can_cast(&s, exiled) && !can_cast(&s, other));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        let before = g.st.zones.hands[A.index()].len();
        g.cast(CAT).pay();
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        assert_eq!(g.st.zones.hands[A.index()].len(), before + 1);
        g.pass_all();
        let new = g.find(B, Battlefield, CAT).unwrap();
        assert_eq!(controller_of(&g.st, new), B);
        assert_ne!(new, id);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn cr_611_2a_the_grant_survives_the_source_but_neither_pays_nor_plays_a_land() {
    for blue in [true, false] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, CAT);
        sc.card(A, Battlefield, if blue { "Island" } else { "Forest" });
        let mut s = Script::new(sc.build());
        entry(&mut s, id);
        s.cast(KILL).target(NAME).pass_all();
        let card = s.find(A, Exile, CAT).unwrap();
        assert_eq!(can_cast(&s, card), blue);
        assert!(!s.has(|_, o| matches!(o,OptionDesc::PlayLandFace{card:id,..} if *id==card)));
    }
}

#[test]
fn cr_603_2_casting_from_hand_or_casting_your_own_exiled_card_does_not_trigger() {
    let mut sc = scene();
    let card = sc.card(A, Battlefield, CAT);
    sc.card(B, Hand, CAT);
    for p in [A, B] {
        sc.card(p, Battlefield, "Island");
    }
    let mut s = Script::new(sc.build());
    entry(&mut s, card);
    s.cast(CAT).pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass().cast(CAT).pay();
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn cr_608_2b_an_omitted_or_missing_target_grants_nothing() {
    for omit in [true, false] {
        let mut sc = scene();
        let card = sc.card(B, Battlefield, CAT);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        if omit {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(card)
                .cast(KILL)
                .target_object(card)
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(B, Exile, CAT).is_none());
        assert_eq!(s.count(|e| matches!(e, Event::MayPlay { .. })), 0);
    }
}

#[test]
fn reject_mismatched_permission_zone_recipient_scope_and_duration() {
    for bad in [
        SOURCE.replace(
            "EffectOwner$ TargetedOwner",
            "EffectOwner$ TargetedController",
        ),
        SOURCE.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Battlefield"),
        SOURCE.replace("TargetMax$ 1", "TargetMax$ 2"),
        SOURCE.replace("Duration$ Permanent", "Duration$ EndOfTurn"),
        SOURCE.replace("Card.IsRemembered", "Card"),
        SOURCE.replace("AffectedZone$ Exile", "AffectedZone$ Graveyard"),
        SOURCE.replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
        SOURCE.replace("owner may cast", "owner may play"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
