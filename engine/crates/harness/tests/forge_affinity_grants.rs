//! D-942. See docs/rules-notes/d942-affinity-grants.md.
use card_model::{AbilityDef, CounterKind, describe::rules_text};
use engine_core::layers::abilities;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield as Field, Hand, Stack};
use engine_core::{ChoiceKind, Event, GameConfig, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const GRANT: &str = "Name:Test Quarry Guide\nManaCost:1\nTypes:Creature Scout\nPT:1/1\n\
 S:Mode$ Continuous | Affected$ Artifact.Creature+wasCastByYou | AffectedZone$ Stack | AddKeyword$ Affinity:Artifact | Description$ Text.\nOracle:Text.";
const AURAS: &str = "Name:Test Spring Weaver\nManaCost:2\nTypes:Creature Spider\nPT:1/4\n\
 S:Mode$ Continuous | Affected$ Enchantment.YouCtrl+wasCast | AffectedZone$ Stack | AddKeyword$ Affinity:Aura | Description$ Text.\n\
 T:Mode$ SpellCast | ValidCard$ Aura | ValidActivatingPlayer$ You | TargetsValid$ Permanent.modified+YouCtrl | Execute$ Gift | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Gift:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const CLOTH: &str =
    "Name:Test Sun Cloth\nManaCost:1 G\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const STEEL: &str =
    "Name:Test Bright Steel\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:0\nOracle:Text.";
const GOLEM: &str = "Name:Test Hearth Golem\nManaCost:4 W\nTypes:Artifact Creature Golem\nPT:1/2\nK:Affinity:Artifact\nOracle:Text.";
const SPARK: &str = "Name:Test Hearth Spark\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STONE: &str = "Name:Test Amber Stone\nManaCost:0\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ W | SpellDescription$ Text.\nOracle:Text.";

fn setup(grant: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[grant, AURAS, CLOTH, STEEL, GOLEM, SPARK, STONE], &[]),
        942,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn cr_702_41b_printed_and_granted_instances_reduce_each_matching_spell_independently() {
    for (provider, can) in [(A, true), (B, false)] {
        let mut sc = setup(GRANT);
        let source = sc.card(provider, Field, "Test Quarry Guide");
        sc.cards(A, Field, &["Test Bright Steel"; 2]);
        sc.card(A, Field, "Plains");
        sc.cards(
            A,
            Hand,
            &[
                "Test Hearth Golem",
                "Test Bright Steel",
                "Test Spring Weaver",
            ],
        );
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("Artifact creature spells you cast have affinity for artifacts"),
            "{text}"
        );
        assert_eq!(s.can_cast("Test Hearth Golem"), can);
        assert!(!s.can_cast("Test Bright Steel"));
        assert!(!s.can_cast("Test Spring Weaver"));
        if can {
            s.cast("Test Hearth Golem").pay();
            let id = s.find(A, Stack, "Test Hearth Golem").unwrap();
            assert_eq!(
                abilities(&s.st, id)
                    .iter()
                    .filter(|(_, a)| matches!(a, AbilityDef::SelfCostReduction(_)))
                    .count(),
                2
            );
            assert_eq!(
                s.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
                1
            );
            s.pass_all();
            let id = s.find(A, Field, "Test Hearth Golem").unwrap();
            assert_eq!(
                abilities(&s.st, id)
                    .iter()
                    .filter(|(_, a)| matches!(a, AbilityDef::SelfCostReduction(_)))
                    .count(),
                1
            );
        }
    }
}

#[test]
fn cr_601_2f_the_locked_price_survives_sacrificing_an_artifact_for_mana() {
    let mut sc = setup(GRANT);
    sc.card(A, Field, "Test Quarry Guide");
    sc.card(A, Field, "Test Bright Steel");
    sc.card(A, Field, "Test Amber Stone");
    sc.card(A, Hand, "Test Hearth Golem");
    let mut s = Script::new(sc.build());
    s.cast("Test Hearth Golem");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay();
        assert_eq!(g.st.stack.len(), 1);
        assert!(g.find(A, Field, "Test Amber Stone").is_none());
        assert_eq!(
            g.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
            1
        );
    }
    assert_eq!(saved.st.state_hash(), s.st.state_hash());
}

#[test]
fn cr_702_41_generic_only_each_grant_counts_only_your_own_permanents() {
    for (yours, mana, can) in [
        (1, "Forest", true),
        (0, "Forest", false),
        (1, "Mountain", false),
    ] {
        let mut sc = setup(GRANT);
        let weaver = sc.card(A, Field, "Test Spring Weaver");
        let cloth = sc.card(if yours == 1 { A } else { B }, Field, "Test Sun Cloth");
        sc.attach(cloth, weaver);
        sc.card(A, Field, mana);
        sc.card(A, Hand, "Test Sun Cloth");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(weaver)).join(" ");
        assert!(
            text.contains("have affinity for Auras")
                && text.contains("modified permanent you control"),
            "{text}"
        );
        assert_eq!(s.can_cast("Test Sun Cloth"), can);
        if can {
            s.cast("Test Sun Cloth").target_object(weaver).pay();
            assert_eq!(s.st.stack.len(), 2);
            assert_eq!(
                s.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
                1
            );
        }
    }
}

#[test]
fn cr_700_9_modification_is_checked_at_cast_time_before_the_aura_attaches() {
    for (case, expected) in [
        ("own aura", true),
        ("opposing aura", false),
        ("opposing equipment", true),
        ("charge", true),
        ("other controller", false),
        ("none", false),
    ] {
        let mut sc = setup(GRANT);
        sc.card(A, Field, "Test Spring Weaver");
        let host = sc.card(
            if case == "other controller" { B } else { A },
            Field,
            "Test Quarry Guide",
        );
        match case {
            "own aura" | "opposing aura" => {
                let aura = sc.card(
                    if case == "own aura" { A } else { B },
                    Field,
                    "Test Sun Cloth",
                );
                sc.attach(aura, host);
            }
            "opposing equipment" => {
                let equipment = sc.card(B, Field, "Test Bright Steel");
                sc.attach(equipment, host);
            }
            "charge" | "other controller" => sc.counters(host, CounterKind::CHARGE, 1),
            _ => {}
        }
        sc.cards(A, Field, &["Forest"; 2]);
        sc.card(A, Hand, "Test Sun Cloth");
        let mut s = Script::new(sc.build());
        let life = s.st.player(A).life;
        s.cast("Test Sun Cloth").target_object(host).pay();
        assert_eq!(s.st.stack.len(), 1 + usize::from(expected), "{case}");
        if expected {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, life + if expected { 2 } else { 0 });
        s.pass_all();
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn cr_702_41_overlapping_grants_and_type_unions() {
    for (affected, eligible, creature) in [
        ("Card.wasCastByYou", true, true),
        ("Instant.wasCastByYou,Sorcery.wasCastByYou", true, false),
        (
            "Card.Creature+YouCtrl+wasCast,Card.Planeswalker+YouCtrl+wasCast",
            false,
            true,
        ),
    ] {
        let grant = GRANT.replace("Artifact.Creature+wasCastByYou", affected);
        let mut sc = setup(&grant);
        sc.cards(A, Field, &["Test Quarry Guide"; 2]);
        sc.card(A, Field, "Test Bright Steel");
        sc.cards(A, Hand, &["Test Hearth Spark", "Test Spring Weaver"]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Hearth Spark"), eligible);
        assert_eq!(s.can_cast("Test Spring Weaver"), creature);
        if eligible {
            s.cast("Test Hearth Spark").pay();
            assert_eq!(s.st.stack.len(), 1);
        }
    }
}

#[test]
fn unsupported_grants_and_ambiguous_target_filters_stay_blocked() {
    for card in [
        GRANT.replace("wasCastByYou", "wasCast"),
        GRANT.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        GRANT.replace("Affinity:Artifact", "Affinity:Artifact.YouCtrl"),
        GRANT.replace("Affinity:Artifact", "Affinity:Artifact | FutureGrant$ True"),
        AURAS.replace("Permanent.modified+YouCtrl", "Permanent.YouCtrl"),
        AURAS.replace(
            "Permanent.modified+YouCtrl",
            "Permanent.modified+YouCtrl+Mystery",
        ),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

// D-2737. The extra affinity and the one use belong to this permission.
use engine_core::{
    ObjectId, OptionDesc, Response,
    zones::Zone::{Exile, Library},
};
const FLIER: &str = "Test Ember Kite";
const KITE: &str = "Name:Test Ember Kite\nManaCost:2 R\nTypes:Creature Drake\nPT:2/2\nK:Flying\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Fly\n\
 SVar:Fly:DB$ Dig | Defined$ You | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant\n\
 SVar:Grant:DB$ Effect | StaticAbilities$ Cast,Offer | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ Erase\n\
 SVar:Cast:Mode$ Continuous | AffectedZone$ Exile,Stack | Affected$ Card.IsRemembered+Artifact+nonLand | MayPlay$ True | MayPlayLimit$ 1\n\
 SVar:Offer:Mode$ Continuous | AffectedZone$ Stack | AddKeyword$ Affinity:Artifact | Affected$ Card.CastSa Spell.MayPlaySource\n\
 SVar:Erase:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const STEAL: &str = "Name:Test Ember Lease\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature\nOracle:Text.";
const END: &str = "Name:Test Ember Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const LENS: &str = "Name:Test Ember Lens\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Ember Sage\nManaCost:0\nTypes:Creature Human\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gift | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Gift:DB$ Play | Valid$ Card.Legendary+YouOwn | ValidSA$ Spell | ValidZone$ Hand,Graveyard,Exile | WithoutManaCost$ True\nOracle:Text.";
const GEM: &str = "Name:Test Ember Gem\nManaCost:2\nTypes:Legendary Artifact\nOracle:Text.";
fn kite() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                KITE, STEEL, GOLEM, STONE, SPARK, STEAL, END, LENS, OTHER, GEM,
            ],
            &[],
        ),
        2737,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Field, FLIER);
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn fly(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let source = s.find(A, Field, FLIER).unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("affinity for artifacts") && text.contains("one artifact spell"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: source,
            defender: B,
        }
    });
    assert_eq!(s.st.stack.len(), 1);
    s
}
fn advance_to(s: &mut Script, step: Step) {
    for _ in 0..65 {
        if s.st.turn.step == step && s.st.turn.active == A && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missed step");
}
fn offers(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ZoneCast { card, .. } => Some(*card),
            _ => None,
        })
        .collect()
}
fn cast_offer(s: &mut Script, id: ObjectId) {
    s.pick(
        "one cast with affinity",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==id),
    );
}
#[test]
fn changing_control_and_leaving_before_resolution_preserves_the_grant_and_its_original_controller()
{
    for remove in [true, false] {
        let mut sc = kite();
        sc.cards(A, Field, &["Test Amber Stone", "Test Bright Steel"]);
        sc.cards(A, Library, &["Test Hearth Golem", "Test Bright Steel"]);
        let answer = if remove {
            "Test Ember Fall"
        } else {
            "Test Ember Lease"
        };
        sc.card(B, Hand, answer);
        let mut s = fly(sc);
        s.pass()
            .cast(answer)
            .target(FLIER)
            .pay()
            .pass_all()
            .pass_all();
        assert!(offers(&s).is_empty());
        advance_to(&mut s, Step::PostcombatMain);
        let id = s.find(A, Exile, "Test Hearth Golem").unwrap();
        assert_eq!(offers(&s).len(), 2);
        cast_offer(&mut s, id);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.pay();
            let spell = g.find(A, Stack, "Test Hearth Golem").unwrap();
            assert_eq!(
                abilities(&g.st, spell)
                    .into_iter()
                    .filter(|(_, a)| matches!(a, AbilityDef::SelfCostReduction(_)))
                    .count(),
                2
            );
            assert!(g.find(A, Field, "Test Amber Stone").is_none());
            g.pass_all();
            assert!(offers(g).is_empty());
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn copied_attack_triggers_have_separate_card_sets_and_cast_limits() {
    let mut sc = kite();
    sc.cards(A, Field, &["Test Amber Stone", "Test Ember Lens"]);
    sc.cards(A, Library, &["Test Bright Steel"; 4]);
    let mut s = fly(sc);
    let trigger = s.st.stack[0].id;
    s.activate("Test Ember Lens")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    advance_to(&mut s, Step::PostcombatMain);
    let cards = s.st.zones.exile.clone();
    assert_eq!(offers(&s).len(), 4);
    cast_offer(&mut s, cards[0]);
    s.pay().pass_all();
    assert_eq!(offers(&s), cards[2..]);
    cast_offer(&mut s, cards[3]);
    s.pay().pass_all();
    assert!(offers(&s).is_empty());
}
#[test]
fn casting_a_card_through_a_different_instruction_leaves_one_use_in_the_group() {
    let mut sc = kite();
    sc.cards(A, Library, &["Test Bright Steel", "Test Ember Gem"]);
    sc.card(A, Hand, "Test Ember Sage");
    sc.card(A, Field, "Test Amber Stone");
    let mut s = fly(sc);
    s.pass_all();
    advance_to(&mut s, Step::PostcombatMain);
    s.cast("Test Ember Sage").pay().pass_all().pass_all();
    assert!(
        matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }),
        "{:?}",
        s.kind()
    );
    s.respond(Response::Pick(vec![0])).pay();
    let spell = s.find(A, Stack, "Test Ember Gem").unwrap();
    assert!(
        !abilities(&s.st, spell)
            .iter()
            .any(|(_, a)| matches!(a, AbilityDef::SelfCostReduction(_)))
    );
    s.pass_all();
    let steel = s.find(A, Exile, "Test Bright Steel").unwrap();
    assert_eq!(offers(&s), vec![steel]);
    cast_offer(&mut s, steel);
    s.pay().pass_all();
}
#[test]
fn only_artifact_spells_qualify_and_the_permission_expires_in_cleanup() {
    let mut sc = kite();
    sc.cards(A, Field, &["Forest"; 4]);
    sc.cards(A, Library, &["Test Bright Steel", "Test Hearth Spark"]);
    let mut s = fly(sc);
    s.pass_all();
    advance_to(&mut s, Step::PostcombatMain);
    assert_eq!(
        offers(&s),
        vec![s.find(A, Exile, "Test Bright Steel").unwrap()]
    );
    advance_to(&mut s, Step::PrecombatMain);
    assert!(offers(&s).is_empty());
}
#[test]
fn reject_affinity_on_an_unlinked_spell_or_a_different_number_of_uses() {
    assert!(
        forge_test_blockers(KITE).is_empty(),
        "{:?}",
        forge_test_blockers(KITE)
    );
    for bad in [
        KITE.replace("Spell.MayPlaySource", "Spell"),
        KITE.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        KITE.replace("+Artifact+nonLand", "+nonLand"),
        KITE.replace("Affinity:Artifact", "Affinity:Creature"),
        KITE.replace("RememberChanged$ True", "RememberChanged$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
