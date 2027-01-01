//! D-2418. CR 118.3b, 118.5, 608.2b,h, 701.3b, 702.21a.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Peak Sentinel";
const WARD: &str = "Name:Test Peak Sentinel\nManaCost:4\nTypes:Creature Human\nPT:3/4\n\
 K:Ward:PayLife<X/life equal to NICKNAME's power>\nSVar:X:Count$CardPower\nOracle:Text.";
const ATTACK: &str = "T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Arm | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Arm:DB$ Pump | ValidTgts$ Equipment.YouCtrl | TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Attach\n\
 SVar:Attach:DB$ Attach | Object$ ParentTarget | ValidTgts$ Creature.attacking\n\
 Oracle:Whenever this creature attacks, attach up to one target Equipment you control to target attacking creature.";
const HELM: &str =
    "Name:Test Peak Helm\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Equip {1}";
const BEAR: &str = "Name:Test Peak Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const LIFT: &str = "Name:Test Peak Wind\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +2 | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Peak Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

const TAKE: &str = "Name:Test Peak Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, HELM, BEAR, LIFT, DROP, TAKE], &[]),
        2418,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}

#[test]
fn the_opponent_pays_life_for_the_sources_current_or_last_power() {
    for gone in [false, true] {
        let mut sc = scene(WARD);
        let id = sc.card(B, Battlefield, NAME);
        sc.card(A, Hand, "Test Peak Fall");
        sc.cards(B, Hand, &["Test Peak Fall", "Test Peak Wind"]);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(words.contains("Ward") && words.contains("power"), "{words}");
        s.cast("Test Peak Fall").target_object(id);
        assert_eq!(s.st.stack.len(), 2);
        s.pass().cast("Test Peak Wind").target_object(id).pass_all();
        if gone {
            s.pass().cast("Test Peak Fall").target_object(id).pass_all();
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PayToSave { .. }));
        s.pick(
            "power price",
            |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.life==5),
        );
        assert_eq!(s.st.player(A).life, 35);
        assert_eq!(s.st.player(B).life, 40);
    }
}

#[test]
fn even_a_zero_life_price_can_be_declined() {
    for power in [0, -1] {
        let mut sc = scene(&WARD.replace("PT:3/4", &format!("PT:{power}/4")));
        let id = sc.card(B, Battlefield, NAME);
        sc.card(A, Hand, "Test Peak Fall");
        let mut s = Script::new(sc.build());
        s.cast("Test Peak Fall").target_object(id).pass_all();
        assert!(s.has(|_, o| matches!(o,OptionDesc::PayCost{cost} if cost.life==0)));
        s.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
        assert!(s.st.stack.is_empty());
        assert!(s.st.objects.contains_key(&id));
    }
}

#[test]
fn insufficient_life_counters_the_spell_without_prompting() {
    let mut sc = scene(WARD);
    sc.life(A, 2);
    let id = sc.card(B, Battlefield, NAME);
    sc.card(A, Hand, "Test Peak Fall");
    let mut s = Script::new(sc.build());
    s.cast("Test Peak Fall").target_object(id).pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.objects.contains_key(&id));
    assert_eq!(s.st.player(A).life, 2);
}

fn target(s: &Script, id: ObjectId) -> bool {
    s.options().contains(&OptionDesc::Target {
        target: Target::Object(id),
    })
}

#[test]
fn optional_equipment_and_required_attacker_keep_separate_slots() {
    for (choose, remove, steal) in [
        (false, false, false),
        (true, false, false),
        (true, true, false),
        (true, false, true),
    ] {
        let mut sc = scene(&WARD.replace("Oracle:Text.", ATTACK));
        let attacker = sc.card(A, Battlefield, NAME);
        let prior = sc.card(A, Battlefield, "Test Peak Bear");
        sc.card(A, Hand, "Test Peak Fall");
        sc.card(B, Hand, "Test Peak Claim");
        let mine = sc.card(A, Battlefield, "Test Peak Helm");
        let theirs = sc.card(B, Battlefield, "Test Peak Helm");
        sc.attach(mine, prior);
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        let send = OptionDesc::Attack {
            attacker,
            defender: B,
        };
        while s.kind() == ChoiceKind::DeclareAttackers && !s.options().contains(&send) {
            s.respond(Response::Pick(vec![]));
        }
        s.pick("attack", |_, o| *o == send);
        while s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(Response::Pick(vec![]));
        }
        assert!(target(&s, mine) && !target(&s, theirs));
        if choose {
            s.target_object(mine);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        assert!(target(&s, attacker) && !target(&s, prior));
        s.target_object(attacker);
        if remove {
            s.cast("Test Peak Fall").target_object(attacker).pass_all();
        }
        if steal {
            s.pass()
                .cast("Test Peak Claim")
                .target_object(mine)
                .pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.st.object(mine).attached_to,
            Some(if choose && !remove && !steal {
                attacker
            } else {
                prior
            })
        );
    }
}

#[test]
fn an_unbound_or_mismatched_life_formula_is_rejected() {
    for bad in [
        WARD.replace("Count$CardPower", "Count$CardToughness"),
        WARD.replace("SVar:X:Count$CardPower\n", ""),
        WARD.replace("NICKNAME", "Targeted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_prototype_uses_its_own_power() {
    let ward = WARD
        .replace("NICKNAME", "CARDNAME")
        .replace("Types:Creature Human", "Types:Artifact Creature Construct")
        .replace("K:Ward", "K:Prototype:G:1:2\nK:Ward")
        .replace("Oracle:Text.", "Oracle:Prototype {G} — 1/2");
    let mut sc = scene(&ward);
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Hand, "Test Peak Fall");
    let mut s = Script::new(sc.build());
    s.cast_face(NAME).pay().pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    s.pass().cast("Test Peak Fall").target_object(id).pass_all();
    s.pick(
        "pay one",
        |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.life==1),
    );
    assert_eq!(s.st.player(B).life, 39);
}
