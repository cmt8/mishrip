//! D-2199. Invented scripts. See docs/rules-notes/d2199-graveyard-event-limits.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DOG: &str = "Name:Test Echo Guard\nManaCost:2 G\nTypes:Creature Dog\nPT:3/2\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Call | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Call:DB$ ChangeZone | ValidTgts$ Creature.cmcLEX+YouCtrl | Origin$ Graveyard | Destination$ Battlefield\n\
 SVar:X:TriggerCount$DamageAmount\nOracle:Text.";
const ARTIST: &str = "Name:Test Echo Artist\nManaCost:3 G\nTypes:Creature Elf\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Fetch | TriggerDescription$ Text.\n\
 SVar:Fetch:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Permanent.nonCreature+nonLand+YouOwn+cmcLEX\n\
 K:Warp:1 G\nSVar:X:Count$CastTotalManaSpent\nOracle:Warp {1}{G}";
const BIRD: &str = "Name:Test Echo Bird\nManaCost:X 2\nTypes:Creature Bird\nPT:1/1\nOracle:";
const BELL: &str = "Name:Test Echo Bell\nManaCost:2\nTypes:Artifact\nOracle:";
const SIGN: &str = "Name:Test Echo Sign\nManaCost:4\nTypes:Enchantment\nOracle:";
const MARK: &str = "Name:Test Echo Mark\nManaCost:0\nTypes:Artifact\nOracle:";
const SHIELD: &str = "Name:Test Echo Shield\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Player | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Echo Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Echo Dust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Echo Mirror\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Permanent.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";

fn scene(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        2199,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Echo Cut");
    sc.card(B, Hand, "Test Echo Dust");
    sc
}
fn target(card: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(card),
    }
}
fn attack(prevent: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = scene(&[DOG, BIRD, BELL, SHIELD, CUT, EXILE]);
    sc.turn(A, Step::BeginningOfCombat);
    let dog = sc.card(A, Battlefield, "Test Echo Guard");
    let bird = sc.card(A, Graveyard, "Test Echo Bird");
    sc.cards(A, Graveyard, &["Test Echo Guard", "Test Echo Bell"]);
    sc.card(B, Graveyard, "Test Echo Bird");
    sc.card(A, Hand, "Test Echo Shield");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(dog)).join(" ");
    assert!(
        text.contains("mana value")
            && text.contains("combat damage it dealt")
            && text.contains("you may return"),
        "{text}"
    );
    if prevent {
        s.cast("Test Echo Shield").target_player(B).pass_all();
    }
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        })
        .pass_all();
    if s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), if prevent { 1 } else { 2 });
    assert!(s.options().contains(&target(bird)));
    (s, dog, bird)
}

#[test]
fn actual_combat_damage_limits_the_mandatory_target_before_the_optional_choice() {
    for accept in [false, true] {
        let (mut s, dog, bird) = attack(true);
        assert_eq!(s.st.player(B).life, 38);
        s.target_object(bird)
            .cast("Test Echo Cut")
            .target_object(dog)
            .pass_all()
            .pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let answer = if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            };
            g.pick("return", |_, o| *o == answer);
            assert!(
                g.find(
                    A,
                    if accept { Battlefield } else { Graveyard },
                    "Test Echo Bird"
                )
                .is_some()
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn an_illegal_damage_target_leaves_no_optional_choice() {
    let (mut s, _, bird) = attack(false);
    s.target_object(bird)
        .pass()
        .cast("Test Echo Dust")
        .target_object(bird)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Echo Bird").is_some());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

fn entry() -> (Scenario, ObjectId, ObjectId, ObjectId) {
    let mut sc = scene(&[ARTIST, BIRD, BELL, SIGN, MARK, CUT, EXILE, MIRROR]);
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 4]);
    sc.card(A, Hand, "Test Echo Artist");
    sc.cards(
        A,
        Graveyard,
        &["Test Echo Bird", "Forest", "Test Echo Dust"],
    );
    sc.card(B, Graveyard, "Test Echo Bell");
    let zero = sc.card(A, Graveyard, "Test Echo Mark");
    let two = sc.card(A, Graveyard, "Test Echo Bell");
    let four = sc.card(A, Graveyard, "Test Echo Sign");
    (sc, zero, two, four)
}

#[test]
fn the_actual_cast_price_survives_source_removal_and_save() {
    for warp in [true, false] {
        let (sc, zero, two, four) = entry();
        let mut s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(A, Hand, "Test Echo Artist").unwrap())).join(" ");
        assert!(
            text.contains("mana spent") && text.contains("noncreature") && text.contains("nonland"),
            "{text}"
        );
        if warp {
            s.cast_with("Test Echo Artist");
        } else {
            s.cast("Test Echo Artist");
        }
        s.pay().pass_all();
        let mut pool = vec![target(zero), target(two)];
        if !warp {
            pool.push(target(four));
        }
        assert_eq!(s.options(), pool);
        let chosen = if warp { two } else { four };
        s.target_object(chosen)
            .cast("Test Echo Cut")
            .target("Test Echo Artist")
            .pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert!(
                g.find(
                    A,
                    Battlefield,
                    if warp {
                        "Test Echo Bell"
                    } else {
                        "Test Echo Sign"
                    }
                )
                .is_some()
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn a_copied_permanent_spell_has_zero_spent() {
    let (mut sc, zero, two, four) = entry();
    sc.card(A, Battlefield, "Test Echo Mirror");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Artist").pay();
    let spell = s.st.stack[0].id;
    s.activate("Test Echo Mirror")
        .target_object(spell)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.options(), [target(zero)]);
    s.target_object(zero).pass_all().pass_all();
    assert_eq!(s.options(), [target(two), target(four)]);
    s.target_object(four).pass_all();
    for name in ["Test Echo Mark", "Test Echo Sign"] {
        assert!(s.find(A, Battlefield, name).is_some());
    }
}

#[test]
fn disallow_unrelated_events_or_mismatched_mana_ceilings() {
    for bad in [
        DOG.replace("CombatDamage$ True", "CombatDamage$ False"),
        DOG.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
        DOG.replace("TriggerCount$DamageAmount", "Count$CastTotalManaSpent"),
        ARTIST.replace("ValidCard$ Card.Self", "ValidCard$ Creature.YouCtrl"),
        ARTIST.replace("YouOwn+cmcLE", "OppOwn+cmcLE"),
        ARTIST.replace("Count$CastTotalManaSpent", "TriggerCount$DamageAmount"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
