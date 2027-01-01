//! D-133. Fight and one-way damage from a targeted permanent. Rules and
//! sources in docs/rules-notes/d133-fight.md. All scripts are invented.

use card_model::describe::rules_text;
use engine_core::events::DamageTarget;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:1\nTypes:{types}\n{body}\nOracle:Text.")
}

fn spell(name: &str, body: &str) -> String {
    let text = card(name, "Instant", &format!("A:SP$ {body}"));
    if body.contains("YouCtrl") {
        text.replace("Oracle:Text.", "Oracle:Target creature you control.")
    } else {
        text
    }
}

fn setup(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(cards, &[]),
        133,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
    sc
}

fn damage(s: &Script, by: ObjectId, to: DamageTarget, n: u32) -> usize {
    s.count(|e| {
        matches!(
            e,
            Event::DamageDealt { source, target, amount, combat: false }
                if (*source, *target, *amount) == (by, to, n)
        )
    })
}

fn no_damage(s: &Script) {
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
}

// CR 115.3, 701.14a,d, 702.2b, 702.15b. One "target" group requires two
// different creatures. Both deal damage, even the one killed by deathtouch.
#[test]
fn two_distinct_creatures_fight_in_a_fog() {
    let duel = spell(
        "Test Clash",
        "Fight | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | SpellDescription$ Text.",
    );
    let small = card("Test Fang", "Creature Snake", "PT:1/2\nK:Deathtouch");
    let large = card(
        "Test Hillside Giant",
        "Creature Giant",
        "PT:4/7\nK:Lifelink",
    );
    let fog = spell("Test Haze", "Fog | SpellDescription$ Text.");
    let mut sc = setup(&[&duel, &small, &large, &fog]);
    let a = sc.card(P0, Zone::Battlefield, "Test Fang");
    let id = sc.card(P0, Zone::Hand, "Test Clash");
    sc.card(P0, Zone::Hand, "Test Haze");
    let b = sc.card(P1, Zone::Battlefield, "Test Hillside Giant");
    let mut s = Script::new(sc.build());
    assert_eq!(
        rules_text(s.st.card_def(id)),
        ["Two target creatures fight each other."]
    );
    s.cast("Test Haze").pay().pass_all();
    s.cast("Test Clash").target_object(a);
    assert_eq!(s.options().len(), 1);
    s.target_object(b).pay().pass_all();
    assert_eq!(damage(&s, a, DamageTarget::Object(b), 1), 1);
    assert_eq!(damage(&s, b, DamageTarget::Object(a), 4), 1);
    assert!(s.find(P0, Zone::Graveyard, "Test Fang").is_some());
    assert!(s.find(P1, Zone::Graveyard, "Test Hillside Giant").is_some());
    assert_eq!(s.st.player(P1).life, 24);
}

// CR 115.3, 701.14c. The same creature is legal for two independent
// instances of "target". Exactly one event triggers its ability once.
#[test]
fn fighting_itself_deals_twice_its_power_once() {
    let mirror = spell(
        "Test Mirror",
        "Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Pair | SpellDescription$ Text.\n\
         SVar:Pair:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature",
    );
    let giant = card(
        "Test Crag Watcher",
        "Creature Giant",
        "PT:3/8\nK:Lifelink\n\
         T:Mode$ DamageDone | ValidSource$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
         SVar:Gain:DB$ GainLife | LifeAmount$ 1",
    );
    let mut sc = setup(&[&mirror, &giant]);
    let a = sc.card(P0, Zone::Battlefield, "Test Crag Watcher");
    sc.card(P0, Zone::Hand, "Test Mirror");
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror")
        .target_object(a)
        .target_object(a)
        .pay();
    let hash = s.st.state_hash();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), hash);
    s.pass_all();
    assert_eq!(damage(&s, a, DamageTarget::Object(a), 6), 1);
    assert_eq!(s.st.object(a).damage_marked, 6);
    assert_eq!(s.st.player(P0).life, 26);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 27);
}

// CR 608.2b,c,h, 701.14b. A shrouded fighter at the start stops the fight,
// but the legal target still gets the pump and the final gain still happens.
// Shroud gained from the pump itself doesn't invalidate the first target.
#[test]
fn check_legality_at_the_start_and_power_at_the_fight() {
    let duel = spell(
        "Test Stand",
        "Pump | ValidTgts$ Creature.YouCtrl | NumAtt$ +2 | KW$ Shroud | SubAbility$ Pair | SpellDescription$ Text.\n\
         SVar:Pair:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature.OppCtrl | SubAbility$ Gain\n\
         SVar:Gain:DB$ GainLife | LifeAmount$ 2",
    );
    let hide = spell(
        "Test Low Cover",
        "Pump | ValidTgts$ Creature | KW$ Shroud | SpellDescription$ Text.",
    );
    let giant = card("Test Crag Watcher", "Creature Giant", "PT:2/8");
    for hidden in [None, Some(P0), Some(P1)] {
        let mut sc = setup(&[&duel, &hide, &giant]);
        let a = sc.card(P0, Zone::Battlefield, "Test Crag Watcher");
        let b = sc.card(P1, Zone::Battlefield, "Test Crag Watcher");
        sc.cards(P0, Zone::Hand, &["Test Stand", "Test Low Cover"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Stand").target_object(a).target_object(b).pay();
        if let Some(p) = hidden {
            s.cast("Test Low Cover")
                .target_object(if p == P0 { a } else { b })
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(P0).life, 22);
        assert_eq!(
            chars(&s.st, a).power,
            Some(if hidden == Some(P0) { 2 } else { 4 })
        );
        if hidden.is_some() {
            no_damage(&s);
        } else {
            assert_eq!(s.st.object(a).damage_marked, 2);
            assert_eq!(s.st.object(b).damage_marked, 4);
        }
    }
}

// CR 701.14b. A fighter that has lost its creature type remains on the
// battlefield but cannot participate. Phasing it out also stops the fight.
#[test]
fn neither_fights_without_two_live_creatures() {
    for lose_type in [false, true] {
        let line = if lose_type {
            "S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.tapped | RemoveType$ Creature | Description$ Text."
        } else {
            ""
        };
        let golem = card(
            "Test Steel",
            "Artifact Creature Golem",
            &format!(
                "PT:4/7\nA:AB$ Fight | Cost$ T | Defined$ Self | ValidTgts$ Creature.Other | SpellDescription$ Text.\n{line}"
            ),
        );
        let phase = spell(
            "Test Mist",
            "Phases | ValidTgts$ Creature | SpellDescription$ Text.",
        );
        let mut sc = setup(&[&golem, &phase]);
        let a = sc.card(P0, Zone::Battlefield, "Test Steel");
        let b = sc.card(P1, Zone::Battlefield, "Test Golem");
        sc.card(P0, Zone::Hand, "Test Mist");
        let mut s = Script::new(sc.build());
        s.activate("Test Steel").target_object(b);
        if lose_type {
            assert!(!chars(&s.st, a).is(card_model::CardType::Creature));
        } else {
            s.cast("Test Mist").target_object(a).pay().pass_all();
            assert_eq!(s.st.object(a).zone, Zone::PhasedOut);
        }
        s.pass_all();
        no_damage(&s);
    }
}

// CR 608.2d, 701.14b. Optional targeting and declining the fight on
// resolution are independent choices. No prompt for an impossible fight.
#[test]
fn optional_fight_with_a_triggering_creature() {
    let cub = card(
        "Test Cub",
        "Creature Bear",
        "PT:2/6\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Pair | TriggerDescription$ Text.\n\
         SVar:Pair:DB$ Fight | Defined$ TriggeredCardLKICopy | ValidTgts$ Creature.YouDontCtrl | Optional$ True | TargetMin$ 0 | TargetMax$ 1",
    );
    let cut = spell(
        "Test Cut",
        "Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    for choice in ["skip", "accept", "decline", "removed"] {
        let mut sc = setup(&[&cub, &cut]);
        let b = sc.card(P1, Zone::Battlefield, "Test Golem");
        sc.cards(P0, Zone::Hand, &["Test Cub", "Test Cut"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Cub").pay().pass_all();
        let a = s.find(P0, Zone::Battlefield, "Test Cub").unwrap();
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        if choice == "skip" {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(b);
        }
        if choice == "removed" {
            s.cast("Test Cut").target_object(a).pay().pass_all();
        }
        s.pass_all();
        match choice {
            "accept" | "decline" => {
                assert_eq!(s.kind(), ChoiceKind::MayAbility);
                s.pick(choice, |_, o| {
                    matches!(o, OptionDesc::Accept) == (choice == "accept")
                });
            }
            _ => assert_ne!(s.kind(), ChoiceKind::MayAbility),
        }
        if choice == "accept" {
            assert_eq!(damage(&s, a, DamageTarget::Object(b), 2), 1);
        } else {
            no_damage(&s);
        }
    }
}

// CR 608.2b,h, 702.15b. DamageSource$ ParentTarget uses the source's current
// power and lifelink. There is no return damage. Losing either target prevents
// the damage but doesn't stop an independent put-counter instruction.
#[test]
fn the_target_deals_its_own_damage_after_counters() {
    let strike = spell(
        "Test Strike",
        "PutCounter | CounterType$ P1P1 | CounterNum$ 2 | ValidTgts$ Creature.YouCtrl | SubAbility$ Hit | SpellDescription$ Text.\n\
         SVar:Hit:DB$ DealDamage | DamageSource$ ParentTarget | ValidTgts$ Creature.OppCtrl | NumDmg$ X\n\
         SVar:X:ParentTargeted$CardPower",
    ).replace("Oracle:Target creature you control.", "Oracle:Put two +1/+1 counters on target creature you control. Then that creature deals damage equal to its power to target creature an opponent controls.");
    let a_card = card("Test Brook Healer", "Creature Cleric", "PT:1/4\nK:Lifelink");
    let b_card = card("Test High Sentry", "Creature Soldier", "PT:4/6");
    let cut = spell(
        "Test Cut",
        "Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    for gone in [None, Some(P0), Some(P1)] {
        let mut sc = setup(&[&strike, &a_card, &b_card, &cut]);
        let a = sc.card(P0, Zone::Battlefield, "Test Brook Healer");
        let b = sc.card(P1, Zone::Battlefield, "Test High Sentry");
        let id = sc.card(P0, Zone::Hand, "Test Strike");
        sc.card(P0, Zone::Hand, "Test Cut");
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(id))[0].contains("Then it deals damage equal to its power")
        );
        s.cast("Test Strike")
            .target_object(a)
            .target_object(b)
            .pay();
        if let Some(p) = gone {
            s.cast("Test Cut")
                .target_object(if p == P0 { a } else { b })
                .pay()
                .pass_all();
        }
        s.pass_all();
        if gone != Some(P0) {
            assert_eq!(chars(&s.st, a).power, Some(3));
            assert_eq!(s.st.object(a).damage_marked, 0);
        }
        if gone.is_some() {
            no_damage(&s);
            assert_eq!(s.st.player(P0).life, 20);
        } else {
            assert_eq!(damage(&s, a, DamageTarget::Object(b), 3), 1);
            assert_eq!(s.st.player(P0).life, 23);
        }
    }
}

// CR 115.3, 608.2b,h. The two slots can point at the same permanent.
// A pump that makes both illegal for a new spell doesn't undo this spell.
#[test]
fn one_creature_as_source_and_recipient_or_another_player() {
    let strike = spell(
        "Test Barrage",
        "Pump | KW$ Shroud | ValidTgts$ Creature.YouCtrl | SubAbility$ Hit | SpellDescription$ Text.\n\
         SVar:Hit:DB$ DealDamage | DamageSource$ ParentTarget | ValidTgts$ Any | NumDmg$ X\n\
         SVar:X:ParentTargeted$CardPower/Twice",
    );
    let healer = card("Test Medic", "Creature Cleric", "PT:2/6\nK:Lifelink");
    for self_hit in [true, false] {
        let mut sc = setup(&[&strike, &healer]);
        let a = sc.card(P0, Zone::Battlefield, "Test Medic");
        sc.card(P0, Zone::Hand, "Test Barrage");
        let mut s = Script::new(sc.build());
        s.cast("Test Barrage").target_object(a);
        if self_hit {
            s.target_object(a);
        } else {
            s.target_player(P1);
        }
        s.pay().pass_all();
        assert_eq!(s.st.player(P0).life, 24);
        assert_eq!(s.st.player(P1).life, if self_hit { 20 } else { 16 });
        assert_eq!(s.st.object(a).damage_marked, if self_hit { 4 } else { 0 });
    }
}

// CR 608.2b,c. The tap changes the property tested at the start. The legal
// creature still deals damage, but one already tapped does not.
#[test]
fn tap_then_deal_damage_if_it_happened() {
    let strike = spell(
        "Test Sling",
        "Tap | ValidTgts$ Creature.untapped+YouCtrl | SubAbility$ Hit | SpellDescription$ Tap target untapped creature you control. If you do, it deals damage to target player.\n\
         SVar:Hit:DB$ DealDamage | DamageSource$ ParentTarget | ValidTgts$ Player | NumDmg$ X\n\
         SVar:X:ParentTargeted$CardPower",
    ).replace("Oracle:Target creature you control.", "Oracle:Tap target untapped creature you control. If you do, it deals damage to target player.");
    let tap = spell(
        "Test Exhaust",
        "Tap | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    let thrower = card("Test Thrower", "Creature Scout", "PT:3/4");
    for early in [true, false] {
        let mut sc = setup(&[&strike, &thrower, &tap]);
        let a = sc.card(P0, Zone::Battlefield, "Test Thrower");
        let id = sc.card(P0, Zone::Hand, "Test Sling");
        sc.card(P0, Zone::Hand, "Test Exhaust");
        let mut s = Script::new(sc.build());
        assert!(rules_text(s.st.card_def(id))[0].contains("If you do, it deals damage"));
        s.cast("Test Sling")
            .target_object(a)
            .target_player(P1)
            .pay();
        if early {
            s.cast("Test Exhaust").target_object(a).pay().pass_all();
        }
        s.pass_all();
        assert!(s.st.object(a).tapped);
        assert_eq!(s.st.player(P1).life, if early { 20 } else { 17 });
    }
}

// A single link's condition refers to that link's target. The second target
// added by the fight neither changes the condition nor depends on the result.
#[test]
fn condition_checks_only_the_fighter_getting_a_bonus() {
    let duel = spell(
        "Test Muster",
        "Pump | ValidTgts$ Creature.YouCtrl | NumAtt$ +2 | ConditionDefined$ ThisTargetedCard | ConditionPresent$ Knight | SubAbility$ Pair | SpellDescription$ Text.\n\
         SVar:Pair:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature.OppCtrl",
    );
    let knight = card("Test Rider", "Creature Knight", "PT:2/7");
    let scout = card("Test Scout", "Creature Scout", "PT:1/8");
    for (first, second, hit) in [
        ("Test Rider", "Test Scout", 4),
        ("Test Scout", "Test Rider", 1),
    ] {
        let mut sc = setup(&[&duel, &knight, &scout]);
        let a = sc.card(P0, Zone::Battlefield, first);
        let b = sc.card(P1, Zone::Battlefield, second);
        sc.card(P0, Zone::Hand, "Test Muster");
        let mut s = Script::new(sc.build());
        s.cast("Test Muster")
            .target_object(a)
            .target_object(b)
            .pay()
            .pass_all();
        assert_eq!(damage(&s, a, DamageTarget::Object(b), hit), 1);
    }
}

#[test]
fn unsupported_fighters_and_damage_riders_still_block() {
    for (body, why) in [
        ("Fight | ValidTgts$ Creature", "Fight:needs two creatures"),
        (
            "Fight | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2",
            "Fight:needs two creatures",
        ),
        (
            "Fight | ValidTgts$ Creature | Defined$ Self",
            "Fight:Self outside the battlefield",
        ),
        ("Fight | Defined$ Remembered", "Fight:without targets"),
        (
            "Fight | ValidTgts$ Player | TargetMin$ 2 | TargetMax$ 2",
            "Fight:nonpermanent target",
        ),
        (
            "Fight | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | TargetsWithoutSameCreatureType$ True",
            "param:Fight.TargetsWithoutSameCreatureType",
        ),
        (
            "Fight | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | TargetsAtRandom$ True",
            "param:Fight.TargetsAtRandom",
        ),
        (
            "Fight | ValidTgts$ Creature | Defined$ ParentTarget",
            "defined:ParentTarget needs one previous permanent target",
        ),
        (
            "Pump | ValidTgts$ Creature | SubAbility$ Pair\nSVar:Pair:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature | TargetUnique$ True | TargetMin$ 0",
            "param:target.TargetUnique",
        ),
        (
            "Pump | ValidTgts$ Creature | SubAbility$ Pair\nSVar:Pair:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature | ReplaceDyingDefined$ Targeted",
            "Fight:ReplaceDyingDefined Targeted",
        ),
        (
            "Pump | ValidTgts$ Creature | SubAbility$ Pair\nSVar:Pair:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2",
            "Fight:needs two creatures",
        ),
        (
            "Pump | ValidTgts$ Creature | NumAtt$ 1 | TargetMin$ 2 | TargetMax$ 2 | SubAbility$ Pair\nSVar:Pair:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature",
            "defined:ParentTarget needs one previous permanent target",
        ),
        (
            "Pump | ValidTgts$ Creature | SubAbility$ Pair\nSVar:Pair:DB$ DealDamage | DamageSource$ ParentTarget | ValidTgts$ Creature | NumDmg$ 1 | ExcessDamage$ ThisTargetedController",
            "param:DealDamage.ExcessDamage",
        ),
        (
            "DealDamage | DamageSource$ ParentTarget | ValidTgts$ Creature | NumDmg$ 1",
            "defined:ParentTarget needs one previous permanent target",
        ),
        (
            "DealDamage | ValidTgts$ Creature | NumDmg$ X\nSVar:X:ParentTargeted$CardPower",
            "expr:ParentTargeted$CardPower",
        ),
        (
            "Pump | ValidTgts$ Creature | SpellDescription$ Text.",
            "Pump:nothing",
        ),
    ] {
        let blockers = forge_test_blockers(&spell("Test Invalid", body));
        assert!(
            blockers.iter().any(|s| s == why),
            "{body}: {why}: {blockers:?}"
        );
    }
}

// D-133. The agent should select a strong damage source and point it at
// an opposing creature, even though the opening pump benefits its target.
#[test]
fn choose_a_source_then_a_recipient() {
    for follow in [
        "Fight | Defined$ ParentTarget | ValidTgts$ Creature",
        "DealDamage | DamageSource$ ParentTarget | ValidTgts$ Creature | NumDmg$ X\nSVar:X:ParentTargeted$CardPower",
    ] {
        let strike = spell(
            "Test Aim",
            &format!(
                "Pump | NumAtt$ 1 | ValidTgts$ Creature.YouCtrl | SubAbility$ Hit | SpellDescription$ Text.\nSVar:Hit:DB$ {follow}"
            ),
        );
        let strong = card("Test Highlander", "Creature Warrior", "PT:6/8");
        let mut sc = setup(&[&strike, &strong]);
        sc.card(P0, Zone::Battlefield, "Test Elf");
        let a = sc.card(P0, Zone::Battlefield, "Test Highlander");
        let b = sc.card(P1, Zone::Battlefield, "Test Golem");
        sc.card(P0, Zone::Hand, "Test Aim");
        let mut s = Script::new(sc.build());
        let mut ai = ai::HeuristicAgent::new(1, s.st.catalog.clone());
        s.cast("Test Aim");
        for expected in [a, b] {
            let r = ai.decide(&player_view(&s.st, P0), s.decision());
            let Response::Pick(ref picked) = r else {
                panic!("expected targets")
            };
            assert!(
                matches!(s.options()[picked[0]], OptionDesc::Target { target: engine_core::stack::Target::Object(id) } if id == expected)
            );
            s.respond(r);
        }
        s.pay().pass_all();
        assert_eq!(damage(&s, a, DamageTarget::Object(b), 7), 1);
    }
}

// CR 701.14a, 120.3d. Wither changes the other creature's power, but it
// deals its damage in the same batch and so uses its original power.
#[test]
fn wither_cannot_shrink_the_return_hit() {
    let duel = spell(
        "Test Contest",
        "Fight | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | SpellDescription$ Text.",
    );
    let rot = card("Test Shriveler", "Creature Imp", "PT:2/6\nK:Wither");
    let giant = card("Test Ridge Walker", "Creature Giant", "PT:3/6");
    let mut sc = setup(&[&duel, &rot, &giant]);
    let a = sc.card(P0, Zone::Battlefield, "Test Shriveler");
    let b = sc.card(P1, Zone::Battlefield, "Test Ridge Walker");
    sc.card(P0, Zone::Hand, "Test Contest");
    let mut s = Script::new(sc.build());
    s.cast("Test Contest")
        .target_object(a)
        .target_object(b)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, b).power, Some(1));
    assert_eq!(s.st.object(b).damage_marked, 0);
    assert_eq!(s.st.object(a).damage_marked, 3);
}

// CR 303.4m, 608.2h, 701.14a. An Aura that left before its trigger resolved
// supplies the host's identity. The host fights at its current power.
#[test]
fn the_last_host_fights_without_the_auras_bonus() {
    let seal = card(
        "Test Contest Seal",
        "Enchantment Aura",
        "K:Enchant:Creature\n\
         S:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 3 | Description$ Text.\n\
         T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Pair | TriggerDescription$ Text.\n\
         SVar:Pair:DB$ Fight | Defined$ Enchanted | ValidTgts$ Creature.OppCtrl",
    );
    let break_seal = spell(
        "Test Unseal",
        "Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.",
    );
    let unit = card("Test Cloud Walker", "Creature Giant", "PT:2/7");
    let mut sc = setup(&[&seal, &break_seal, &unit]);
    let a = sc.card(P0, Zone::Battlefield, "Test Cloud Walker");
    let b = sc.card(P1, Zone::Battlefield, "Test Cloud Walker");
    sc.cards(P0, Zone::Hand, &["Test Contest Seal", "Test Unseal"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Contest Seal")
        .target_object(a)
        .pay()
        .pass_all()
        .target_object(b);
    assert_eq!(chars(&s.st, a).power, Some(5));
    s.cast("Test Unseal")
        .target("Test Contest Seal")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(damage(&s, a, DamageTarget::Object(b), 2), 1);
    assert_eq!(damage(&s, b, DamageTarget::Object(a), 2), 1);
}

// D-482. Trample alone does not redirect noncombat damage.
fn trample_spell() -> String {
    spell(
        "Test Surge",
        "Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Hit | SpellDescription$ Text.\n\
           SVar:Hit:DB$ DealDamage | DamageSource$ ParentTarget | ValidTgts$ Creature.YouDontCtrl | NumDmg$ X | ExcessDamage$ ThisTargetedController | ExcessDamageCondition$ Card.withTrample\n\
           SVar:X:ParentTargeted$CardPower",
    ).replace("Oracle:Target creature you control.","Oracle:Target creature you control deals damage equal to its power to target creature you don't control. If the first creature has trample, excess damage is dealt to that creature's controller instead.")
}

#[test]
fn cr_120_4a_trample_checks_the_lethal_threshold_before_prevention() {
    use card_model::CounterKind;
    for (skills, marked, shield, to_creature, to_player) in [
        ("", 0, false, 6, 0),
        ("K:Deathtouch", 0, false, 6, 0),
        ("K:Trample", 0, false, 4, 2),
        ("K:Trample", 2, false, 2, 4),
        ("K:Trample", 4, false, 0, 6),
        ("K:Trample\nK:Deathtouch", 0, false, 1, 5),
        ("K:Trample", 0, true, 0, 2),
    ] {
        let source = card(
            "Test Plainstrider",
            "Creature Beast",
            &format!("PT:6/6\nK:Lifelink\n{skills}"),
        );
        let victim = card("Test Marble", "Creature Wall", "PT:1/4\nK:Indestructible");
        let mut sc = setup(&[&trample_spell(), &source, &victim]);
        let a = sc.card(P0, Zone::Battlefield, "Test Plainstrider");
        let b = sc.card(P1, Zone::Battlefield, "Test Marble");
        if shield {
            sc.counters(b, CounterKind::SHIELD, 1);
        }
        sc.st.objects.get_mut(&b).unwrap().damage_marked = marked;
        let id = sc.card(P0, Zone::Hand, "Test Surge");
        let mut s = Script::new(sc.build());
        assert!(rules_text(s.st.card_def(id))[0].contains("excess damage"));
        s.cast("Test Surge")
            .target_object(a)
            .target_object(b)
            .pay()
            .pass_all();
        assert_eq!(
            damage(&s, a, DamageTarget::Object(b), to_creature),
            usize::from(to_creature > 0)
        );
        assert_eq!(
            damage(&s, a, DamageTarget::Player(P1), to_player),
            usize::from(to_player > 0)
        );
        assert_eq!(s.st.object(b).damage_marked, marked + to_creature);
        assert_eq!(s.st.object(b).counters_of(CounterKind::SHIELD), 0);
        assert_eq!(s.st.player(P1).life, 20 - to_player as i32);
        assert_eq!(s.st.player(P0).life, 20 + (to_creature + to_player) as i32);
    }
}

#[test]
fn cr_608_2b_either_illegal_target_prevents_the_entire_hit() {
    let source = card("Test Bull", "Creature Ox", "PT:7/5\nK:Trample");
    let victim = card("Test Elm", "Creature Treefolk", "PT:1/2");
    let cut = spell(
        "Test Snap",
        "Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    for source_gone in [true, false] {
        let mut sc = setup(&[&trample_spell(), &source, &victim, &cut]);
        let a = sc.card(P0, Zone::Battlefield, "Test Bull");
        let b = sc.card(P1, Zone::Battlefield, "Test Elm");
        sc.cards(P0, Zone::Hand, &["Test Surge", "Test Snap"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Surge").target_object(a).target_object(b).pay();
        s.cast("Test Snap")
            .target_object(if source_gone { a } else { b })
            .pay()
            .pass_all()
            .pass_all();
        no_damage(&s);
    }
}

#[test]
fn cr_120_4a_use_the_source_as_the_instruction_resolves() {
    let source = card("Test Hound", "Creature Dog", "PT:2/2");
    let victim = card("Test Crane", "Creature Bird", "PT:1/3");
    let grow = spell(
        "Test Leap",
        "Pump | ValidTgts$ Creature | NumAtt$ +3 | KW$ Trample | SpellDescription$ Text.",
    );
    let mut sc = setup(&[&trample_spell(), &source, &victim, &grow]);
    let a = sc.card(P0, Zone::Battlefield, "Test Hound");
    let b = sc.card(P1, Zone::Battlefield, "Test Crane");
    sc.cards(P0, Zone::Hand, &["Test Surge", "Test Leap"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Surge").target_object(a).target_object(b).pay();
    s.cast("Test Leap")
        .target_object(a)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(damage(&s, a, DamageTarget::Object(b), 3), 1);
    assert_eq!(damage(&s, a, DamageTarget::Player(P1), 2), 1);
}

#[test]
fn conditional_excess_needs_both_clauses_and_matching_creatures() {
    let text = trample_spell();
    assert_eq!(forge_test_blockers(&text), Vec::<String>::new());
    for (a, b) in [
        (" | ExcessDamageCondition$ Card.withTrample", ""),
        (" | ExcessDamage$ ThisTargetedController", ""),
        ("Card.withTrample", "Card.withFlying"),
        ("Creature.YouDontCtrl", "Player"),
        ("ThisTargetedController", "You"),
        ("ParentTargeted$CardPower", "ParentTargeted$CardPower/Twice"),
    ] {
        assert!(!forge_test_blockers(&text.replace(a, b)).is_empty(), "{a}");
    }
}

// D-1101. Only the first slot specifies a controller.
const RING: &str = "Name:Test Duel Ring\nManaCost:2\nTypes:Artifact\n\
A:AB$ Pump | Cost$ T | ValidTgts$ Creature.YouCtrl | SubAbility$ Duel | SpellDescription$ Text.\n\
SVar:Duel:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature | TargetUnique$ True\n\
Oracle:{T}: Target creature you control challenges another target creature.";
#[test]
fn another_fighter_can_be_a_teammate_or_an_enemy_but_never_the_first_creature() {
    let small = card("Test Pupil", "Creature Human", "PT:1/4");
    let large = card("Test Rival", "Creature Giant", "PT:3/3");
    let hide = spell(
        "Test Dodge",
        "Pump | ValidTgts$ Creature | KW$ Shroud | SpellDescription$ Text.",
    );
    for owner in [P0, P1] {
        for hidden in [false, true] {
            let mut sc = setup(&[RING, &small, &large, &hide]);
            let ring = sc.card(P0, Zone::Battlefield, "Test Duel Ring");
            let a = sc.card(P0, Zone::Battlefield, "Test Pupil");
            let b = sc.card(owner, Zone::Battlefield, "Test Rival");
            sc.card(P0, Zone::Hand, "Test Dodge");
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(ring)).join(" ");
            assert!(
                text.contains("Target creature you control fights another target creature"),
                "{text}"
            );
            s.activate("Test Duel Ring");
            assert_eq!(s.options().len(), if owner == P0 { 2 } else { 1 });
            s.target_object(a);
            assert_eq!(
                s.options(),
                [OptionDesc::Target {
                    target: engine_core::stack::Target::Object(b)
                }]
            );
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.target_object(b);
            if hidden {
                s.cast("Test Dodge").target_object(b).pay().pass_all();
            }
            s.pass_all();
            if hidden {
                no_damage(&s);
            } else {
                assert_eq!(damage(&s, a, DamageTarget::Object(b), 1), 1);
                assert_eq!(damage(&s, b, DamageTarget::Object(a), 3), 1);
            }
        }
    }
}

#[test]
fn a_unique_fight_needs_a_complete_pair_even_with_identical_filters() {
    let small = card("Test Pupil", "Creature Human", "PT:1/4");
    let open = RING
        .replace("Creature.YouCtrl", "Creature")
        .replace("you control ", "");
    for ring in [RING, &open] {
        let mut sc = setup(&[ring, &small]);
        let id = sc.card(P0, Zone::Battlefield, "Test Duel Ring");
        sc.card(P0, Zone::Battlefield, "Test Pupil");
        let s = Script::new(sc.build());
        assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id)));
    }
    for bad in [
        RING.replace("TargetUnique$ True", "TargetUnique$ False"),
        RING.replace("TargetUnique$ True", "TargetUnique$ True | TargetMax$ 2"),
        RING.replace("Creature | TargetUnique", "Artifact | TargetUnique"),
        RING.replace("Creature.YouCtrl", "Creature.YouCtrl | TargetMin$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
