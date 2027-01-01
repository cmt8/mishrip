//! CR 702.16. The source may be a spell, a permanent cast this turn, or neither.
use engine_core::layers::controller_of;
use engine_core::protection::may_block;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WARD: &str = "Name:Test Twilight Warden\nManaCost:0\nTypes:Creature Spirit\nPT:4/4\nK:Protection:Spell:spells\nK:Protection:Permanent.ThisTurnCast:permanents that were cast this turn\nOracle:Text.";
const GIANT: &str = "Name:Test Brass Conqueror\nManaCost:0\nTypes:Creature Giant\nPT:4/4\nK:Protection:Spell:spells\nT:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Take | TriggerDescription$ Text.\nSVar:Take:DB$ GainControl | ValidTgts$ Player | AllValid$ Creature.TargetedPlayerCtrl | NewController$ You\nT:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Fall | TriggerDescription$ Text.\nSVar:Fall:DB$ SacrificeAll | ValidCards$ Creature.YouCtrl\nOracle:Text.";
const PING: &str = "Name:Test Cinder Knight\nManaCost:0\nTypes:Creature Knight\nPT:2/2\nA:AB$ DealDamage | Cost$ 0 | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BOMB: &str = "Name:Test Fuse\nManaCost:0\nTypes:Artifact\nA:AB$ DamageAll | Cost$ Sac<1/CARDNAME> | ValidCards$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const HIDE: &str = "Name:Test Faceless Guard\nManaCost:0\nTypes:Creature Knight\nPT:2/2\nK:Shroud\nK:Flash\nOracle:Text.";
const BOLT: &str = "Name:Test Fast Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Embers\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidCards$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WIPE: &str = "Name:Test Erasure\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Objection\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell\nOracle:Text.";
const STEP: &str = "Name:Test Sidestep\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.\nSVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ Forget\nSVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const RETURN: &str = "Name:Test Recall Giants\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZoneAll | Origin$ Battlefield | Destination$ Hand | ChangeType$ Giant | SpellDescription$ Text.\nOracle:Text.";

fn game(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(
            &[
                WARD, GIANT, PING, BOMB, HIDE, BOLT, SWEEP, WIPE, STOP, RETURN, STEP,
            ],
            &[],
        ),
        695,
    );
    for p in 0..n {
        sc.library(PlayerId(p), "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn offered(s: &Script, who: ObjectId) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::Target {target:Target::Object(t)} if *t==who))
}

#[test]
fn protection_covers_targeting_and_damage_but_not_destruction() {
    let mut sc = game(2);
    let ward = sc.card(B, Zone::Battlefield, "Test Twilight Warden");
    let other = sc.card(B, Zone::Battlefield, "Test Cinder Knight");
    sc.cards(
        A,
        Zone::Hand,
        &["Test Fast Spark", "Test Embers", "Test Erasure"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Fast Spark");
    assert!(!offered(&s, ward));
    assert!(offered(&s, other));
    s.target_player(B).pass_all().cast("Test Embers").pass_all();
    assert_eq!(s.st.object(ward).damage_marked, 0);
    assert!(!s.st.zones.battlefield.contains(&other));
    s.cast("Test Erasure").pass_all();
    assert!(!s.st.zones.battlefield.contains(&ward));
}

#[test]
fn only_an_actually_cast_permanent_is_barred_and_only_for_one_turn() {
    for cast in [false, true] {
        let mut sc = game(2);
        let ward = sc.card(B, Zone::Battlefield, "Test Twilight Warden");
        sc.card(
            A,
            if cast { Zone::Hand } else { Zone::Battlefield },
            "Test Cinder Knight",
        );
        let mut s = Script::new(sc.build());
        if cast {
            s.cast("Test Cinder Knight").pass_all();
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        let knight = s.find(A, Zone::Battlefield, "Test Cinder Knight").unwrap();
        assert_eq!(may_block(&s.st, knight, ward), !cast);
        s.activate("Test Cinder Knight");
        assert_eq!(offered(&s, ward), !cast);
        s.target_player(B).pass_all();
        let turn = s.st.turn.turn_number;
        for _ in 0..80 {
            if s.st.turn.turn_number != turn {
                break;
            }
            if s.kind() == engine_core::ChoiceKind::DeclareAttackers {
                s.respond(engine_core::Response::Pick(vec![]));
            } else {
                s.pass();
            }
        }
        assert_ne!(turn, s.st.turn.turn_number);
        assert!(may_block(&s.st, knight, ward));
        s.pass().activate("Test Cinder Knight");
        assert!(offered(&s, ward));
        s.target_object(ward).pass_all();
        assert_eq!(s.st.object(ward).damage_marked, 1);
    }
}

#[test]
fn blink_makes_a_new_uncast_object_even_on_the_same_turn() {
    let mut sc = game(2);
    let ward = sc.card(B, Zone::Battlefield, "Test Twilight Warden");
    sc.cards(A, Zone::Hand, &["Test Cinder Knight", "Test Sidestep"]);
    let mut s = Script::new(sc.build());
    assert!(
        !s.can_cast("Test Sidestep"),
        "only protected creature exists"
    );
    s.cast("Test Cinder Knight").pass_all();
    let old = s.find(A, Zone::Battlefield, "Test Cinder Knight").unwrap();
    assert!(!may_block(&s.st, old, ward));
    s.cast("Test Sidestep").target_object(old).pass_all();
    let new = s.find(A, Zone::Battlefield, "Test Cinder Knight").unwrap();
    assert_ne!(old, new);
    assert!(may_block(&s.st, new, ward));
    s.activate("Test Cinder Knight");
    assert!(offered(&s, ward));
}

#[test]
fn sacrificing_the_source_retains_its_cast_history_for_damage() {
    for cast in [false, true] {
        let mut sc = game(2);
        let ward = sc.card(B, Zone::Battlefield, "Test Twilight Warden");
        sc.card(
            A,
            if cast { Zone::Hand } else { Zone::Battlefield },
            "Test Fuse",
        );
        let mut s = Script::new(sc.build());
        if cast {
            s.cast("Test Fuse").pass_all();
        }
        s.activate("Test Fuse");
        assert!(s.find(A, Zone::Graveyard, "Test Fuse").is_some());
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(s.st.object(ward).damage_marked, if cast { 0 } else { 2 });
    }
}

#[test]
fn countering_the_spell_leaves_the_cast_trigger_and_its_fixed_set_intact() {
    let mut sc = game(3);
    let hidden = sc.card(B, Zone::Battlefield, "Test Faceless Guard");
    let ward = sc.card(B, Zone::Battlefield, "Test Twilight Warden");
    let third = sc.card(C, Zone::Battlefield, "Test Cinder Knight");
    let artifact = sc.card(B, Zone::Battlefield, "Test Fuse");
    sc.card(A, Zone::Hand, "Test Brass Conqueror");
    sc.cards(B, Zone::Hand, &["Test Objection", "Test Faceless Guard"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Brass Conqueror")
        .target_player(B)
        .pass()
        .cast("Test Objection")
        .target("Test Brass Conqueror")
        .pass_all();
    assert!(s.find(A, Zone::Graveyard, "Test Brass Conqueror").is_some());
    assert_eq!(controller_of(&s.st, hidden), B);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(controller_of(&s.st, hidden), A);
    assert_eq!(controller_of(&s.st, ward), A);
    assert_eq!(controller_of(&s.st, third), C);
    assert_eq!(controller_of(&s.st, artifact), B);
    s.pass().cast("Test Faceless Guard").pass_all();
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .any(|&id| s.name(id) == "Test Faceless Guard" && controller_of(&s.st, id) == B)
    );
}

#[test]
fn departure_sacrifices_all_currently_controlled_creatures() {
    let mut sc = game(2);
    let taken = sc.card(B, Zone::Battlefield, "Test Faceless Guard");
    let own = sc.card(A, Zone::Battlefield, "Test Cinder Knight");
    sc.cards(
        A,
        Zone::Hand,
        &["Test Brass Conqueror", "Test Recall Giants"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Brass Conqueror")
        .target_player(B)
        .pass_all()
        .pass_all();
    assert_eq!(controller_of(&s.st, taken), A);
    s.cast("Test Recall Giants").pass_all();
    assert!(s.find(A, Zone::Hand, "Test Brass Conqueror").is_some());
    assert!(s.st.zones.battlefield.contains(&own));
    s.pass_all();
    assert!(s.find(B, Zone::Graveyard, "Test Faceless Guard").is_some());
    assert!(s.find(A, Zone::Graveyard, "Test Cinder Knight").is_some());
}

#[test]
fn variants_with_unimplemented_durations_or_other_qualities_stay_blocked() {
    for text in [
        GIANT.replace(
            "NewController$ You",
            "NewController$ You | LoseControl$ EOT",
        ),
        GIANT.replace("ValidTgts$ Player", "ValidTgts$ Opponent"),
        WARD.replace("Permanent.ThisTurnCast", "Permanent.ThisTurnEntered"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
