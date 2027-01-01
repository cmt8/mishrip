//! D-2559. Decide whom a declared attacker is attacking at resolution.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HOST: &str = "Name:Test River Crane\nManaCost:1\nTypes:Creature Bird\nPT:2/3\nOracle:";
const WARD: &str = "Name:Test Raincoat\nManaCost:no cost\nColors:white\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
    T:Mode$ Attacks | ValidCard$ Card.AttachedBy | Execute$ Gift | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Gift:DB$ Pump | Defined$ TriggeredAttackerLKICopy | NumAtt$ +3 | ConditionCheckSVar$ X | SubAbility$ Price\n\
    SVar:Price:DB$ LoseLife | Defined$ TriggeredAttackerController | LifeAmount$ 1 | ConditionCheckSVar$ X | ConditionSVarCompare$ EQ0\n\
    SVar:X:TriggeredAttacker$Valid Card.attacking Opponent\nOracle:Text.";
const MAKER: &str = "Name:Test Cloud\nManaCost:0\nTypes:Creature Elemental\nPT:1/1\nK:Flash\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Make | TriggerDescription$ Text.\n\
    SVar:Make:DB$ Token | TokenScript$ test_raincoat | TokenOwner$ You | AttachedTo$ Targeted | ValidTgts$ Creature.OppCtrl | ValidTgtsDesc$ creature an opponent controls\nOracle:Text.";
const STEAL: &str = "Name:Test Adopt\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Migrate\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Keeper\nManaCost:4\nTypes:Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DETOUR: &str = "Name:Test Second Wind\nManaCost:0\nTypes:Artifact\nK:Flash\n\
    T:Mode$ ChangesZone | Phase$ Declare Attackers | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Change | OptionalDecider$ You | TriggerDescription$ Text.\n\
    SVar:Change:DB$ ChangeCombatants | ValidTgts$ Creature.attacking | TgtPrompt$ Choose an attacker | Attacking$ True\nOracle:Flash";

fn scene(host: &str) -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[host, MAKER, STEAL, RETURN, WALKER, DETOUR],
            &[("test_raincoat", WARD)],
        ),
        2559,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let attacker = sc.card(A, Battlefield, "Test River Crane");
    let walker = sc.card(C, Battlefield, "Test Keeper");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    sc.cards(B, Hand, &["Test Cloud", "Test Adopt", "Test Second Wind"]);
    sc.card(A, Hand, "Test Migrate");
    (sc, attacker, walker)
}
fn cast(s: &mut Script, attacker: ObjectId) {
    s.pass().cast("Test Cloud").pay().pass_all();
    s.target_object(attacker);
}
fn attack(s: &mut Script, to: OptionDesc) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s.pick("declare", |_, o| *o == to);
    assert_eq!(s.st.stack.len(), 1);
}
fn begin(dest: PlayerId, permanent: bool) -> (Script, ObjectId, ObjectId) {
    let (sc, attacker, walker) = scene(HOST);
    let mut s = Script::new(sc.build());
    cast(&mut s, attacker);
    s.pass_all();
    let token = s.find(B, Battlefield, "Test Raincoat").unwrap();
    assert!(s.st.object(token).is_token);
    assert_eq!(s.st.object(token).attached_to, Some(attacker));
    let to = if permanent {
        OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker: walker,
        }
    } else {
        OptionDesc::Attack {
            attacker,
            defender: dest,
        }
    };
    attack(&mut s, to);
    (s, attacker, walker)
}

#[test]
fn only_a_player_other_than_the_aura_controller_earns_the_bonus() {
    for (defender, walker, bonus) in [(B, false, false), (C, false, true), (C, true, false)] {
        let (mut s, attacker, _) = begin(defender, walker);
        s.pass_all();
        assert_eq!(
            chars(&s.st, attacker).power,
            Some(if bonus { 5 } else { 2 })
        );
        assert_eq!(s.st.player(A).life, if bonus { 40 } else { 39 });
        assert_eq!(s.st.player(B).life, 40);
    }
}

#[test]
fn removing_the_creature_from_combat_charges_its_current_controller() {
    let (mut s, attacker, _) = begin(C, false);
    s.pass()
        .cast("Test Adopt")
        .target_object(attacker)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(B).life, 39);
    assert_eq!(chars(&s.st, attacker).power, Some(2));
}

fn redirect_and_bounce(s: &mut Script, attacker: ObjectId, dest: OptionDesc) {
    s.pass()
        .cast("Test Second Wind")
        .pay()
        .pass_all()
        .target_object(attacker)
        .pass_all();
    s.pick("reselect", |_, o| matches!(o, OptionDesc::Accept));
    s.pick("new destination", |_, o| *o == dest);
    s.cast("Test Migrate").target_object(attacker).pass_all();
    assert!(!s.st.objects.contains_key(&attacker));
}

#[test]
fn an_attack_trigger_hits_the_last_player_or_permanent_after_its_source_leaves() {
    let watch=HOST.replace("Oracle:","T:Mode$ Attacks | ValidCard$ Creature.powerLE3+YouCtrl | TriggerZones$ Battlefield | Execute$ Aim | TriggerDescription$ Text.\nSVar:Aim:DB$ DealDamage | Defined$ TriggeredDefender.Opponent & Valid Planeswalker.TriggeredDefender | NumDmg$ 1\nOracle:Text.");
    for to_walker in [false, true] {
        let (sc, attacker, walker) = scene(&watch);
        let mut s = Script::new(sc.build());
        attack(
            &mut s,
            OptionDesc::Attack {
                attacker,
                defender: B,
            },
        );
        let to = if to_walker {
            OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: walker,
            }
        } else {
            OptionDesc::Attack {
                attacker,
                defender: C,
            }
        };
        redirect_and_bounce(&mut s, attacker, to);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        assert_eq!(restored.st.state_hash(), s.st.state_hash());
        restored.pass_all();
        assert_eq!(restored.st.player(B).life, 40);
        assert_eq!(restored.st.player(C).life, if to_walker { 40 } else { 39 });
        assert_eq!(
            restored.st.object(walker).counters_of(CounterKind::LOYALTY),
            if to_walker { 3 } else { 4 }
        );
    }
}

#[test]
fn the_departing_creature_keeps_its_last_destination_even_after_a_change() {
    for start_on_walker in [false, true] {
        let (mut s, attacker, walker) = begin(C, start_on_walker);
        let dest = if start_on_walker {
            OptionDesc::Attack {
                attacker,
                defender: C,
            }
        } else {
            OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: walker,
            }
        };
        redirect_and_bounce(&mut s, attacker, dest);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for result in [&mut s, &mut restored] {
            result.pass_all();
            assert_eq!(
                result.st.player(A).life,
                if start_on_walker { 40 } else { 39 }
            );
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn an_illegal_target_or_impossible_attachment_never_creates_an_aura() {
    for bounce in [false, true] {
        let protected = HOST.replace("PT:2/3", "PT:2/3\nK:Protection from white");
        let (sc, attacker, _) = scene(if bounce { HOST } else { &protected });
        let mut s = Script::new(sc.build());
        cast(&mut s, attacker);
        if bounce {
            s.cast("Test Migrate").target_object(attacker).pass_all();
        }
        s.pass_all();
        assert_eq!(s.find(B, Battlefield, "Test Raincoat"), None);
        assert!(
            !s.events
                .iter()
                .any(|e| matches!(e, engine_core::Event::TokenCreated { .. }))
        );
    }
}
