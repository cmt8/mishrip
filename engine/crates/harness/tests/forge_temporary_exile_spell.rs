//! D-866. See docs/rules-notes/d866-temporary-exile-spell.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::controller_of,
    mana::ManaType::Green,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cobalt Jailor";
const TARGET: &str = "Test Dark Engine";
const SOURCE: &str = "Name:Test Cobalt Jailor\nManaCost:0\nTypes:Creature Human\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Bind | TriggerDescription$ Text.\n\
 SVar:Bind:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature.Other,Artifact.Other | Duration$ UntilHostLeavesPlay | RememberChanged$ True | SubAbility$ Give\n\
 SVar:Give:DB$ Effect | StaticAbilities$ Cast | RememberObjects$ Remembered | Duration$ Permanent | ForgetOnMoved$ Exile | SubAbility$ End\n\
 SVar:Cast:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreType$ True | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Exile | Description$ Text.\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const ENGINE: &str = "Name:Test Dark Engine\nManaCost:C U\nTypes:Artifact\nOracle:";
const KILL: &str = "Name:Test Break Cell\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const THEFT: &str = "Name:Test Acquire Ward\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOOR: &str = "Name:Test River Lock\nManaCost:U\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Small Spring\nManaCost:no cost\nTypes:Land Island\nOracle:";
const MAGE: &str = "Name:Test Spirit Cage\nManaCost:2\nTypes:Creature Spirit\nPT:1/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Storm Key\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ROCK: &str = "Name:Test Tribe Stone\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, ENGINE, KILL, THEFT, DOOR, MAGE, ROCK], &[]),
        866,
    );
    for p in [A, B] {
        sc.library(p, "Island", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Break Cell"]);
    sc
}
fn resolve(sc: Scenario, id: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_object(id).pass_all();
    s
}

// CR 400.7j, 609.4b (2026-11-06). Keep the actual mana types and
// the exiled object's identity. Casting it ends the return effect.
#[test]
fn only_the_exiled_card_can_be_cast_with_any_type_and_does_not_return_again() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, TARGET);
    let other = sc.card(B, Exile, TARGET);
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    sc.card(A, Hand, TARGET);
    let mut s = resolve(sc, id);
    let host = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("leaves the battlefield")
            && text.contains("may cast that card")
            && text.contains("mana of any type"),
        "{text}"
    );
    let exiled = *s.st.zones.exile.last().unwrap();
    assert_ne!(other, exiled);
    let cast: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::CastSpell { card } = o {
                Some(*card)
            } else {
                None
            }
        })
        .collect();
    assert!(cast.contains(&exiled) && !cast.contains(&other));
    assert!(!cast.contains(&s.find(A, Hand, TARGET).unwrap()));
    s.pick("the exiled card", |_, o| {
        *o == OptionDesc::CastSpell { card: exiled }
    });
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pay();
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::ManaPaid{player:A,mana,..} if mana==&[Green,Green]))
    );
    s.pass_all();
    let engine = s.find(B, Battlefield, TARGET).unwrap();
    assert_eq!(controller_of(&s.st, engine), A);
    s.cast("Test Break Cell").target_object(host).pass_all();
    assert_eq!(s.find(B, Battlefield, TARGET), Some(engine));
    assert_eq!(s.st.zones.exile, [other]);
    assert!(!s.can_cast(TARGET));
}

// CR 610.3a–c. A source already gone prevents the exile. Its
// departure after resolution returns the original card immediately.
#[test]
fn source_leaves_before_or_after_exile() {
    for early in [false, true] {
        let mut sc = scene();
        let id = sc.card(B, Battlefield, TARGET);
        sc.cards(A, Battlefield, &["Forest", "Forest"]);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().target_object(id);
        if !early {
            s.pass_all();
            assert!(s.can_cast(TARGET));
        }
        s.cast("Test Break Cell").target(NAME).pass_all();
        if early {
            s.pass_all();
        }
        assert!(s.st.zones.exile.is_empty());
        assert!(!s.can_cast(TARGET));
        let now = s.find(B, Battlefield, TARGET).unwrap();
        assert_eq!(now == id, early);
        assert_eq!(controller_of(&s.st, now), B);
    }
}

// CR 611.2c. The permission belongs to the controller of the
// resolving trigger even after the source changes hands.
#[test]
fn changing_control_does_not_transfer_permission() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, "Test Spirit Cage");
    sc.card(B, Hand, "Test Acquire Ward");
    for player in [A, B] {
        sc.card(player, Battlefield, "Forest");
    }
    let mut s = resolve(sc, id);
    let host = s.find(A, Battlefield, NAME).unwrap();
    let exiled = s.find(B, Exile, "Test Spirit Cage").unwrap();
    assert!(
        player_view(&s.st, B)
            .lasting
            .iter()
            .any(|l| l.objects.contains(&exiled))
    );
    s.pass()
        .cast("Test Acquire Ward")
        .target_object(host)
        .pass_all();
    assert_eq!(controller_of(&s.st, host), B);
    let back = |o: &OptionDesc| {
        *o == OptionDesc::CastFace {
            card: exiled,
            face: 1,
        }
    };
    assert!(s.has(|_, o| back(o)));
    s.pass();
    assert!(!s.has(|_, o| back(o)));
    s.pass();
    if s.who() != A {
        s.pass();
    }
    s.cast_face("Test Storm Key").pay().pass_all();
    assert_eq!(s.st.player(A).life, 41);
}

// CR 106.6, 305.9. Explicit nonland still grants mana flexibility
// for a spell. Neither a land face nor restricted mana can bypass it.
#[test]
fn keep_the_land_face_and_restricted_mana_out() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Forest");
    let id = sc.card(B, Battlefield, "Test River Lock");
    let s = resolve(sc, id);
    assert!(s.can_cast("Test River Lock"));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLandFace { .. })));
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest", "Test Tribe Stone"]);
    let id = sc.card(B, Battlefield, TARGET);
    assert!(!resolve(sc, id).can_cast(TARGET));
}

#[test]
fn reject_other_memory_and_spending_shapes() {
    for bad in [
        SOURCE.replace("RememberChanged", "RememberLKI"),
        SOURCE.replace("RememberChanged", "RememberTargets"),
        SOURCE.replace("IsRemembered+nonLand", "IsRemembered+Artifact"),
        SOURCE.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Hand"),
        SOURCE.replace("MayPlayIgnoreType$ True", "MayPlayIgnoreType$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// CR 400.7, 611.2c. A group keeps a separate permission for each
// original exile object. Only the selected graveyard is affected.
#[test]
fn one_cast_does_not_end_the_permissions_for_other_exiled_cards() {
    use engine_core::zones::Zone::Graveyard;
    let sweep = "Name:Test Empty Vault\nManaCost:0\nTypes:Sorcery\n\
     A:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Player | ChangeType$ Creature | RememberChanged$ True | SubAbility$ Give | SpellDescription$ Text.\n\
     SVar:Give:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Cast | SubAbility$ End | Duration$ Permanent | ForgetOnMoved$ Exile\n\
     SVar:Cast:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreType$ True | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Exile | Description$ Text.\n\
     SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[sweep, ENGINE, MAGE], &[]),
        867,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 6);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    sc.card(A, Hand, "Test Empty Vault");
    sc.cards(
        B,
        Graveyard,
        &["Test Spirit Cage", "Test Spirit Cage", TARGET],
    );
    sc.card(A, Graveyard, "Test Spirit Cage");
    let mut s = Script::new(sc.build());
    s.cast("Test Empty Vault").target_player(B).pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.find(B, Graveyard, TARGET).is_some());
    assert!(s.find(A, Graveyard, "Test Spirit Cage").is_some());
    for _ in 0..2 {
        s.cast_face("Test Storm Key").pay().pass_all();
    }
    assert_eq!(s.st.player(A).life, 42);
    assert!(s.st.zones.exile.is_empty());
}
