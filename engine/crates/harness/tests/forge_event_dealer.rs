//! D-1633. See docs/rules-notes/d1633-event-dealer.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId, events::DamageTarget, layers::controller_of,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Ember Shepherd\nManaCost:4\nTypes:Creature Human\nPT:2/2\nK:Undying\n\
T:Mode$ ChangesZone | Origin$ Graveyard | Destination$ Battlefield | TriggerZones$ Battlefield | ValidCard$ Card.Self+YouOwn,Creature.YouOwn+Other | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ DealDamage | ValidTgts$ Any | DamageSource$ TriggeredCardLKICopy | NumDmg$ P\n\
SVar:P:TriggeredCard$CardPower\nOracle:Undying\\nWhenever Test Ember Shepherd or another creature enters from your graveyard, that creature deals damage equal to its power to any target.";
const DEATH: &str = "Name:Test Ember Shepherd\nManaCost:4\nTypes:Creature Human\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | ValidCard$ Creature.Other+YouCtrl | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ DealDamage | ValidTgts$ Player,Planeswalker | DamageSource$ TriggeredCardLKICopy | NumDmg$ P\n\
SVar:P:TriggeredCard$CardPower\nOracle:Whenever another creature you control dies, it deals damage equal to its power to target player or planeswalker.";
const FOX: &str =
    "Name:Test Ember Fox\nManaCost:0\nTypes:Creature Fox\nPT:4/2\nK:Lifelink\nOracle:Lifelink";
const KILL: &str = "Name:Test Ember Wave\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RISE: &str = "Name:Test Ember Rise\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature | GainControl$ True | SpellDescription$ Text.\nOracle:Put target creature card from a graveyard onto the battlefield under your control.";
fn scene(text: &str, active: PlayerId) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[text, FOX, KILL, RISE], &[]),
        1633,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        active,
        Hand,
        &["Test Ember Rise", "Test Ember Wave", "Test Ember Fox"],
    );
    let watch = sc.card(A, Battlefield, "Test Ember Shepherd");
    (sc, watch)
}
#[test]
fn use_the_graveyard_owner_and_let_the_entering_creature_deal_damage_even_if_stolen() {
    for owner in [A, B] {
        for caster in [A, B] {
            let (mut sc, watch) = scene(WATCH, caster);
            let victim = sc.card(owner, Graveyard, "Test Ember Fox");
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(watch)).join(" ");
            assert!(
                text.contains("from your graveyard")
                    && text.contains("it deals damage equal to its power"),
                "{text}"
            );
            s.cast("Test Ember Rise")
                .target_object(victim)
                .pay()
                .pass_all();
            let fox = s.find(owner, Battlefield, "Test Ember Fox").unwrap();
            assert_eq!(controller_of(&s.st, fox), caster);
            if owner != A {
                assert!(s.st.stack.is_empty());
                continue;
            }
            assert_eq!(s.who(), A);
            s.target_player(C);
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            let mark = s.events.len();
            for g in [&mut s, &mut replay] {
                g.cast("Test Ember Wave")
                    .target_object(fox)
                    .pay()
                    .pass_all()
                    .pass_all();
                assert_eq!(g.st.player(caster).life, 44);
                assert_eq!(g.st.player(C).life, 36);
                assert_eq!(g.count(|e|matches!(e,Event::DamageDealt{source,target:DamageTarget::Player(C),amount:4,combat:false} if *source==fox)),1);
            }
            assert_eq!(s.events[mark..], replay.events);
            assert_eq!(s.st.state_hash(), replay.st.state_hash());
            assert_eq!(player_view(&s.st, C), player_view(&replay.st, C));
        }
    }
}
#[test]
fn undying_uses_the_returning_source_and_normal_casting_does_not_qualify() {
    let (sc, host) = scene(WATCH, A);
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Fox").pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Ember Wave")
        .target_object(host)
        .pay()
        .pass_all()
        .pass_all();
    let returned = s.find(A, Battlefield, "Test Ember Shepherd").unwrap();
    assert_ne!(returned, host);
    s.target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(
        s.count(|e| matches!(e,Event::DamageDealt{source,..} if *source==returned)),
        1
    );
}
#[test]
fn a_departure_trigger_uses_the_creature_before_it_died() {
    let (mut sc, _) = scene(DEATH, A);
    let fox = sc.card(A, Battlefield, "Test Ember Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Wave")
        .target_object(fox)
        .pay()
        .pass_all()
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.player(B).life, 36);
    assert_eq!(s.st.player(A).life, 44);
    assert_eq!(
        s.count(|e| matches!(e,Event::DamageDealt{source,..} if *source==fox)),
        1
    );
}
#[test]
fn tapping_an_equipped_creature_keeps_that_creature_as_the_dealer() {
    let watch = "Name:Test Ember Shepherd\nManaCost:1\nTypes:Artifact Equipment\n\
    T:Mode$ Taps | ValidCard$ Creature.EquippedBy | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
    SVar:Echo:DB$ DealDamage | Defined$ Opponent | NumDmg$ 1 | DamageSource$ TriggeredCardLKICopy\n\
    K:Equip:1\nOracle:Whenever equipped creature becomes tapped, it deals 1 damage to each opponent.\\nEquip {1}";
    let tap = "Name:Test Ember Sleep\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, tap, FOX], &[]),
        1633,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let fox = sc.card(A, Battlefield, "Test Ember Fox");
    let gear = sc.card(A, Battlefield, "Test Ember Shepherd");
    sc.attach(gear, fox);
    sc.card(A, Hand, "Test Ember Sleep");
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Sleep")
        .target_object(fox)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(s.st.player(B).life, 39);
    assert_eq!(s.st.player(C).life, 39);
    assert_eq!(
        s.count(|e| matches!(e,Event::DamageDealt{source,..} if *source==fox)),
        2
    );
}

#[test]
fn optional_damage_uses_the_entrant_as_the_dealer() {
    let watch = "Name:Test Ember Shepherd\nManaCost:2\nTypes:Enchantment\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Fox.YouCtrl | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Echo | TriggerDescription$ Text.\n\
    SVar:Echo:DB$ DealDamage | ValidTgts$ Opponent,Planeswalker | DamageSource$ TriggeredCardLKICopy | NumDmg$ 3\n\
    Oracle:Whenever a Fox you control enters, you may have it deal 3 damage to target opponent or planeswalker.";
    for accept in [false, true] {
        let (sc, source) = scene(watch, A);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(text.contains("you may have it deal 3 damage"), "{text}");
        s.cast("Test Ember Fox")
            .pay()
            .pass_all()
            .target_player(B)
            .pass_all();
        let choice = if accept {
            engine_core::OptionDesc::Accept
        } else {
            engine_core::OptionDesc::Decline
        };
        s.pick("deal damage", |_, o| *o == choice);
        assert_eq!(s.st.player(A).life, if accept { 43 } else { 40 });
        assert_eq!(s.st.player(B).life, if accept { 37 } else { 40 });
    }
}

#[test]
fn reject_unknown_owners_zones_and_dealers() {
    for bad in [
        WATCH.replace("Card.Self+YouOwn", "Card.Self+OppOwn"),
        WATCH.replace("Origin$ Graveyard", "Origin$ Exile"),
        WATCH.replace("TriggeredCardLKICopy", "TriggeredSourceLKICopy"),
        DEATH
            .replace("ChangesZone |", "ChangesZoneAll |")
            .replace("ValidCard$", "ValidCards$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
