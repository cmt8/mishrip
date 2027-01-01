//! D-2606. See docs/rules-notes/d2606-counter-combat.md.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Promise";
const SPELL:&str="Name:Test Promise
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Creature.OppOwn | Origin$ Graveyard | Destination$ Battlefield | WithCountersType$ DUTY | RememberChanged$ True | SubAbility$ Promise | SpellDescription$ Text.
SVar:Promise:DB$ Effect | Duration$ Permanent | RememberObjects$ Remembered | ForgetOnMoved$ Battlefield | ForgetCounter$ DUTY | StaticAbilities$ Compel,Evade,Shield
SVar:Compel:Mode$ Continuous | Affected$ Creature.IsRemembered | Goad$ True
SVar:Evade:Mode$ CantBlockBy | ValidAttacker$ Creature.YouCtrl | ValidBlocker$ Creature.IsRemembered | Secondary$ True
SVar:Shield:Mode$ CantAttack | ValidCard$ Card.IsRemembered | Target$ You,Permanent.YouCtrl | Secondary$ True
Oracle:Text.";
const FOX: &str = "Name:Test Dust Fox
ManaCost:2
Types:Creature Fox
PT:2/2
Oracle:Text.";
const SEAL: &str = "Name:Test Seal
ManaCost:2
Types:Enchantment
S:Mode$ CantPutCounter | ValidCard$ Creature | Description$ Text.
Oracle:Text.";
const REMOVE:&str="Name:Test Renew
ManaCost:0
Types:Instant
A:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ DUTY | CounterNum$ 1 | SubAbility$ Restore | SpellDescription$ Text.
SVar:Restore:DB$ PutCounter | Defined$ Targeted | CounterType$ DUTY | CounterNum$ 1
Oracle:Text.";
const ADD: &str = "Name:Test Pledge
ManaCost:0
Types:Instant
A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ DUTY | CounterNum$ 1 | SpellDescription$ Text.
Oracle:Text.";
const TAKE: &str = "Name:Test Guest
ManaCost:0
Types:Instant
A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.
Oracle:Text.";
const WALKER:&str="Name:Test Sun Guide
ManaCost:2
Types:Legendary Planeswalker Jace
Loyalty:3
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";
const BATTLE: &str = "Name:Test Hill Fort
ManaCost:3
Types:Battle Siege
Defense:5
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Tree
ManaCost:no cost
Colors:green
Types:Creature Treefolk
PT:3/4
Oracle:Text.";
const LOCK: &str = "Name:Test Haven
ManaCost:3
Types:Enchantment
S:Mode$ CantAttack | ValidCard$ Creature | Target$ You | Description$ Text.
Oracle:Text.";
const KILL: &str = "Name:Test Forget
ManaCost:0
Types:Instant
A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.
Oracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                SPELL, FOX, SEAL, REMOVE, ADD, TAKE, WALKER, BATTLE, KILL, LOCK,
            ],
            &[],
        ),
        2606,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn duty() -> CounterKind {
    CounterKind::Named(CounterName::new("duty").unwrap())
}
fn return_card(s: &mut Script, card: ObjectId) -> ObjectId {
    s.cast(NAME).target_object(card).pay().pass_all();
    s.find(B, Battlefield, "Test Dust Fox").unwrap()
}
fn goaded(s: &Script, id: ObjectId) -> Vec<PlayerId> {
    player_view(&s.st, C)
        .battlefield
        .into_iter()
        .find(|p| p.id == id)
        .unwrap()
        .goaded
}
fn attackers(s: &mut Script, p: PlayerId) {
    for _ in 0..110 {
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass_all();
            }
            ChoiceKind::DeclareAttackers if s.who() == p => return,
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            _ => panic!("unexpected {:?}", s.decision()),
        }
    }
    panic!("no attackers")
}

#[test]
fn return_an_opponents_creature_and_protect_the_spell_controller_and_their_permanents() {
    for (battle_owner, locked) in [(A, true), (C, true), (C, false)] {
        let mut sc = setup();
        let card = sc.card(B, Graveyard, "Test Dust Fox");
        let own = sc.card(A, Graveyard, "Test Dust Fox");
        let alternative = sc.card(C, Graveyard, "Test Dust Fox");
        let walker = sc.card(A, Battlefield, "Test Sun Guide");
        sc.counters(walker, CounterKind::LOYALTY, 3);
        let other = sc.card(C, Battlefield, "Test Sun Guide");
        sc.counters(other, CounterKind::LOYALTY, 3);
        // CR 508.1d. With C available, the attack on a player
        // satisfies more requirements than an attack on a permanent.
        if locked {
            sc.card(C, Battlefield, "Test Haven");
        }
        let battle = sc.card(battle_owner, Battlefield, "Test Hill Fort");
        sc.counters(battle, CounterKind::DEFENSE, 5);
        let mut s = Script::new(sc.build());
        let protector = if battle_owner == A { C } else { A };
        s.pick("protector", |_, o| {
            *o == OptionDesc::Player { player: protector }
        });
        let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            words.contains("duty counter")
                && words.contains("goaded")
                && words.contains("can't block"),
            "{words}"
        );
        s.cast(NAME);
        for (id, available) in [(card, true), (alternative, true), (own, false)] {
            assert_eq!(
                s.options().contains(&OptionDesc::Target {
                    target: Target::Object(id)
                }),
                available
            );
        }
        s.target_object(card).pay().pass_all();
        let id = s.find(B, Battlefield, "Test Dust Fox").unwrap();
        assert_ne!(id, card);
        assert_eq!(s.st.object(id).controller, B);
        assert_eq!(s.st.object(id).counters_of(duty()), 1);
        assert_eq!(goaded(&s, id), [A]);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            attackers(g, B);
            assert!(!g.options().contains(&OptionDesc::Attack {
                attacker: id,
                defender: A
            }));
            assert!(!g.options().contains(&OptionDesc::AttackPlaneswalker {
                attacker: id,
                planeswalker: walker
            }));
            assert_eq!(
                g.options().contains(&OptionDesc::AttackBattle {
                    attacker: id,
                    battle
                }),
                locked && battle_owner != A
            );
            let attack = if locked {
                OptionDesc::AttackPlaneswalker {
                    attacker: id,
                    planeswalker: other,
                }
            } else {
                OptionDesc::Attack {
                    attacker: id,
                    defender: C,
                }
            };
            g.pick("attack", |_, o| *o == attack);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn only_a_counter_present_after_entry_starts_the_duration() {
    for stopped in [false, true] {
        let mut sc = setup();
        let card = sc.card(B, Graveyard, "Test Dust Fox");
        if stopped {
            sc.card(C, Battlefield, "Test Seal");
        }
        let mut s = Script::new(sc.build());
        let id = return_card(&mut s, card);
        assert_eq!(s.st.object(id).counters_of(duty()), u32::from(!stopped));
        assert_eq!(s.st.lasting.len(), usize::from(!stopped));
        assert_eq!(goaded(&s, id).is_empty(), stopped);
    }
}

#[test]
fn losing_the_last_counter_ends_the_rules_even_if_replaced_or_returned() {
    for second in [false, true] {
        let mut sc = setup();
        let card = sc.card(B, Graveyard, "Test Dust Fox");
        sc.cards(A, Hand, &["Test Pledge", "Test Renew", "Test Forget"]);
        let mut s = Script::new(sc.build());
        let id = return_card(&mut s, card);
        if second {
            s.cast("Test Pledge").target_object(id).pay().pass_all();
        }
        s.cast("Test Renew").target_object(id).pay().pass_all();
        assert_eq!(s.st.object(id).counters_of(duty()), 1 + u32::from(second));
        assert_eq!(s.st.lasting.len(), usize::from(second));
        assert_eq!(goaded(&s, id).is_empty(), !second);
        s.cast("Test Forget").target_object(id).pay().pass_all();
        assert!(s.st.lasting.is_empty());
    }
}

#[test]
fn controller_changes_preserve_the_spell_controllers_restrictions() {
    let mut sc = setup();
    let card = sc.card(B, Graveyard, "Test Dust Fox");
    sc.card(C, Hand, "Test Guest");
    let mut s = Script::new(sc.build());
    let id = return_card(&mut s, card);
    s.pass()
        .pass()
        .cast("Test Guest")
        .target_object(id)
        .pay()
        .pass_all();
    attackers(&mut s, C);
    assert_eq!(goaded(&s, id), [A]);
    assert!(!s.options().contains(&OptionDesc::Attack {
        attacker: id,
        defender: A
    }));
    assert!(s.options().contains(&OptionDesc::Attack {
        attacker: id,
        defender: B
    }));
}

#[test]
fn the_returned_blocker_can_block_other_players_creatures_only() {
    for p in [A, C] {
        let mut sc = setup();
        sc.turn(p, Step::PrecombatMain);
        let card = sc.card(B, Graveyard, "Test Dust Fox");
        let attacker = sc.card(p, Battlefield, "Test Dust Fox");
        let mut s = Script::new(sc.build());
        if p == C {
            s.pass();
        }
        let blocker = return_card(&mut s, card);
        attackers(&mut s, p);
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        s.pass_all();
        let may_block = s.kind() == ChoiceKind::DeclareBlockers
            && s.options()
                .contains(&OptionDesc::Block { blocker, attacker });
        assert_eq!(may_block, p != A);
    }
}
#[test]
fn reject_mismatched_expiry_and_different_restrictions() {
    for bad in [
        SPELL.replace("ForgetCounter$ DUTY", "ForgetCounter$ CHARGE"),
        SPELL.replace("Creature.OppOwn", "Creature.YouOwn"),
        SPELL.replace("Goad$ True", "Goad$ False"),
        SPELL.replace("Permanent.YouCtrl", "Planeswalker.YouCtrl"),
        SPELL.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        SPELL.replace("Duration$ Permanent", "Duration$ EndOfTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_prevented_move_does_not_mark_or_restrict_the_graveyard_card() {
    let cage="Name:Test Closed Gate
ManaCost:1
Types:Artifact
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen | Description$ Text.
Oracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, FOX, cage], &[]),
        2606,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.card(C, Battlefield, "Test Closed Gate");
    let id = sc.card(B, Graveyard, "Test Dust Fox");
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(id).pay().pass_all();
    assert_eq!(s.st.object(id).zone, Graveyard);
    assert_eq!(s.st.object(id).counters_of(duty()), 0);
    assert!(s.st.lasting.is_empty());
}

#[test]
fn a_catalog_cannot_substitute_a_different_rule_for_one_of_the_restrictions() {
    use card_model::CardScript;
    let catalog = forge_test_catalog(&[SPELL], &[]);
    let mut script = CardScript {
        verified: true,
        tests: vec!["rules".into()],
        card: catalog.get(catalog.find(NAME).unwrap()).clone(),
    };
    assert!(card_db::validate(&script, card_db::Strictness::Strict).is_empty());
    script.card.granted.swap(0, 1);
    assert!(
        card_db::validate(&script, card_db::Strictness::Strict)
            .iter()
            .any(|gap| gap.contains("remembered combat rules"))
    );
}
