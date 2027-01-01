//! D-1810. See docs/rules-notes/d1810-death-after-damage.md.
use card_model::{CardType, CounterKind, Keyword, Supertype, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCHER: &str = "Name:Test Cellar Keeper\nManaCost:0\nTypes:Creature Beast\nPT:1/4\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.Other+DamagedBySpider.YouCtrl | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ CopyPermanent | Defined$ TriggeredCardLKICopy | AddAbilities$ Meal | AddTypes$ Artifact & Food | RemoveCardTypes$ True | RemoveSubTypes$ True\n\
SVar:Meal:AB$ GainLife | Cost$ 2 T Sac<1/CARDNAME/this creature> | Defined$ You | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const HUNTER: &str = "Name:Test Tin Archer\nManaCost:1\nTypes:Creature Archer\nPT:1/2\n\
A:AB$ DealDamage | Cost$ T | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.DamagedBy | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
const PING: &str = "Name:Test Web Caster\nManaCost:1\nTypes:Creature Spider\nPT:1/3\n\
A:AB$ DealDamage | Cost$ T | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const VICTIM: &str = "Name:Test Snow Moth\nManaCost:1\nTypes:Snow Artifact Creature Equipment Insect\nPT:1/5\nK:Flying\nOracle:Flying";
const KILL: &str = "Name:Test Frost Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Snow Star\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CLONE: &str = "Name:Test Jar Mold\nManaCost:0\nTypes:Artifact\nK:ETBReplacement:Copy:Cast:Optional\nSVar:Cast:DB$ Clone | Choices$ Artifact.Other | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Web Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ALL: &str = "Name:Test Web Storm\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(source: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                WATCHER, HUNTER, source, VICTIM, KILL, SHIELD, CLONE, TAKE, ALL,
            ],
            &[],
        ),
        1810,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Frost Fall");
    let id = sc.card(B, Battlefield, "Test Snow Moth");
    (sc, id)
}

#[test]
fn record_the_dealer_before_the_watcher_arrives_and_copy_the_dead_creature() {
    let (mut sc, victim) = scene(PING);
    sc.cards(A, Battlefield, &["Test Web Caster", "Forest", "Island"]);
    sc.cards(A, Hand, &["Test Cellar Keeper", "Test Jar Mold"]);
    sc.counters(victim, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.activate("Test Web Caster")
        .target_object(victim)
        .pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.cast("Test Cellar Keeper").pass_all();
        let keeper = g.find(A, Battlefield, "Test Cellar Keeper").unwrap();
        let text = rules_text(g.st.card_def(keeper)).join(" ");
        assert!(
            text.contains("Spider you controlled") && text.contains("Food artifact"),
            "{text}"
        );
        g.cast("Test Frost Fall").target_object(victim).pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        let food = *g
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| chars(&g.st, id).name == "Test Snow Moth")
            .unwrap();
        assert!(g.st.object(food).is_token);
        g.cast("Test Jar Mold")
            .pass_all()
            .pick("copy", |_, o| *o == OptionDesc::Card { card: food });
        let mold = g.find(A, Battlefield, "Test Jar Mold").unwrap();
        for id in [food, mold] {
            let c = chars(&g.st, id);
            assert_eq!(c.card_types, [CardType::Artifact]);
            assert_eq!(c.subtypes, ["Food"]);
            assert_eq!(c.controller, A);
            assert!(c.supertypes.contains(&Supertype::Snow) && c.has(Keyword::Flying));
            assert_eq!((c.power, c.toughness), (None, None));
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 0);
            assert!(
                g.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
            );
        }
        g.pick(
            "eat",
            |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==food),
        )
        .pay()
        .pass_all();
        assert!(!g.st.still_there(food));
        assert_eq!(g.st.player(A).life, 23);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn last_known_types_and_changeling_count_but_other_types_and_controllers_do_not() {
    let sacrificed = PING.replace("Cost$ T", "Cost$ Sac<1/CARDNAME>");
    let all = PING
        .replace("Creature Spider", "Creature Shapeshifter")
        .replace("A:AB$", "K:Changeling\nA:AB$");
    let wrong = PING.replace("Creature Spider", "Creature Cat");
    for (source, owner, expected) in [
        (sacrificed.as_str(), A, 1),
        (all.as_str(), A, 1),
        (wrong.as_str(), A, 0),
        (PING, B, 0),
    ] {
        let (mut sc, victim) = scene(source);
        sc.card(A, Battlefield, "Test Cellar Keeper");
        sc.card(owner, Battlefield, "Test Web Caster");
        let mut s = Script::new(sc.build());
        if owner == B {
            s.pass();
        }
        s.activate("Test Web Caster")
            .target_object(victim)
            .pass_all();
        s.cast("Test Frost Fall").target_object(victim).pass_all();
        assert_eq!(s.st.stack.len(), expected, "{source}, {owner:?}");
    }
}

#[test]
fn the_specific_dealer_matters_and_prevented_or_old_damage_does_not_count() {
    for (prevent, next_turn, expected) in [(false, false, 1), (true, false, 0), (false, true, 0)] {
        let (mut sc, victim) = scene(PING);
        let shooter = sc.card(A, Battlefield, "Test Tin Archer");
        let other = sc.card(A, Battlefield, "Test Tin Archer");
        sc.card(A, Hand, "Test Snow Star");
        let mut s = Script::new(sc.build());
        if prevent {
            s.cast("Test Snow Star").target_object(victim).pass_all();
        }
        s.pick(
            "shoot",
            |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==shooter),
        )
        .target_object(victim)
        .pass_all();
        if next_turn {
            for _ in 0..8 {
                if s.st.turn.active == B {
                    break;
                }
                s.pass_all();
            }
            assert_eq!(s.st.turn.active, B);
            if s.who() == B {
                s.pass();
            }
        }
        s.cast("Test Frost Fall").target_object(victim).pass_all();
        assert_eq!(s.st.stack.len(), expected);
        if expected > 0 {
            s.pass_all();
        }
        assert_eq!(
            s.st.object(shooter).counters_of(CounterKind::PlusOne),
            expected as u32
        );
        assert_eq!(s.st.object(other).counters_of(CounterKind::PlusOne), 0);
    }
}

#[test]
fn use_the_damage_time_controller_even_when_the_watcher_dies_with_the_victim() {
    for who in [A, B] {
        let (mut sc, victim) = scene(PING);
        let next = if who == A { B } else { A };
        sc.card(A, Battlefield, "Test Cellar Keeper");
        let shooter = sc.card(who, Battlefield, "Test Web Caster");
        sc.card(next, Hand, "Test Web Theft");
        sc.card(A, Hand, "Test Web Storm");
        let mut s = Script::new(sc.build());
        if who == B {
            s.pass();
        }
        s.activate("Test Web Caster")
            .target_object(victim)
            .pass_all();
        if next == B {
            s.pass();
        }
        s.cast("Test Web Theft").target_object(shooter).pass_all();
        assert_eq!(chars(&s.st, shooter).controller, next);
        s.cast("Test Web Storm").pass_all().keep_graveyard_order();
        assert_eq!(s.st.stack.len(), usize::from(who == A));
        if who == A {
            s.pass_all();
            assert_eq!(s.st.zones.battlefield.len(), 1);
            let food = chars(&s.st, s.st.zones.battlefield[0]);
            assert!(food.has_subtype("Food"));
            assert_eq!(food.controller, A);
        }
    }
}

#[test]
fn reject_unproven_damage_and_copy_qualifications() {
    for bad in [
        WATCHER.replace("Spider.YouCtrl", "Spider.OppCtrl"),
        WATCHER.replace("Spider.YouCtrl", "Boom.YouCtrl"),
        WATCHER.replace("Spider.YouCtrl", "Spider.YouCtrl+tapped"),
        WATCHER.replace("RemoveSubTypes$ True", "RemoveSubTypes$ False"),
        WATCHER.replace("Artifact & Food", "Artifact & Treasure"),
        HUNTER.replace("Destination$ Graveyard", "Destination$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
