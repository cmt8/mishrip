//! D-922. CR 114.4, 120.9, 603.2c and 608.2h.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Reed Watcher\nManaCost:0\nTypes:Creature Wizard\nPT:1/4\n\
 T:Mode$ DamageDone | ValidSource$ Card.YouCtrl,Emblem.YouCtrl | ValidTarget$ Opponent | CombatDamage$ False | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.\n\
 SVar:Read:DB$ Draw | NumCards$ N\nSVar:N:TriggerCount$DamageAmount\nOracle:Text.";
const HIT: &str = "Name:Test Hot Wind\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const STORM: &str = "Name:Test Gusts\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | Defined$ Opponent | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Cool Air\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FUSE: &str = "Name:Test Clay Pot\nManaCost:0\nTypes:Artifact\nA:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Any | NumDmg$ 4 | SpellDescription$ Text.\nOracle:Text.";
const EMBLEM: &str = "Name:Test Dawn Sign\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Effect | Name$ Emblem — Test Dawn | Triggers$ Spark | Duration$ Permanent | SpellDescription$ Text.\n\
 SVar:Spark:Mode$ SpellCast | ValidActivatingPlayer$ You | TriggerZones$ Command | Execute$ Deal | TriggerDescription$ Text.\n\
 SVar:Deal:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 2\nOracle:Text.";
const FOX: &str = "Name:Test Reed Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/3\nOracle:";
fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, HIT, STORM, WARD, FUSE, EMBLEM, FOX], &[]),
        922,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 14);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Reed Watcher");
    sc
}
fn draws(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Drew { player: A, .. }))
}
#[test]
fn source_and_recipient_are_checked_separately_including_a_sacrificed_source() {
    for (dealer, recipient, expected) in [(A, B, 4), (A, C, 4), (A, A, 0), (B, C, 0), (B, A, 0)] {
        let mut sc = scene(WATCH);
        sc.turn(dealer, Step::PrecombatMain);
        sc.card(dealer, Battlefield, "Test Clay Pot");
        let mut s = Script::new(sc.build());
        let id = s.find(A, Battlefield, "Test Reed Watcher").unwrap();
        assert!(
            rules_text(s.st.card_def(id))
                .join(" ")
                .contains("a source you control deals noncombat damage")
        );
        s.activate("Test Clay Pot").target_player(recipient).pay();
        assert!(s.find(dealer, Graveyard, "Test Clay Pot").is_some());
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        if expected != 0 {
            s.pass_all();
        }
        assert_eq!(draws(&s), expected);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn one_trigger_per_opponent_uses_only_the_amount_dealt_to_that_player() {
    let mut sc = scene(WATCH);
    sc.cards(A, Hand, &["Test Cool Air", "Test Gusts"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Cool Air").target_player(B).pay().pass_all();
    s.cast("Test Gusts").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (39, 38));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
        assert_eq!(draws(g), 3);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn a_command_zone_emblem_and_a_spell_are_distinct_damage_sources() {
    let mut sc = scene(WATCH);
    sc.cards(A, Hand, &["Test Dawn Sign", "Test Hot Wind"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Sign").pay().pass_all();
    s.cast("Test Hot Wind")
        .target_player(B)
        .pay()
        .target_player(C)
        .pass_all();
    assert_eq!(s.st.player(C).life, 38);
    s.pass_all();
    assert_eq!(draws(&s), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(draws(&s), 5);
}
#[test]
fn compare_damage_from_the_individual_source_after_prevention() {
    for (condition, expected) in [("GE3", 0), ("EQ2", 2), ("LT3", 2), ("EQ1", 0)] {
        let watcher = WATCH.replace("CombatDamage$ False", &format!("DamageAmount$ {condition}"));
        let mut sc = scene(&watcher);
        sc.cards(A, Hand, &["Test Cool Air", "Test Hot Wind"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Cool Air").target_player(B).pay().pass_all();
        s.cast("Test Hot Wind").target_player(B).pay().pass_all();
        if expected > 0 {
            s.pass_all();
        }
        assert_eq!(draws(&s), expected);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn noncombat_filter_rejects_normal_attack_damage() {
    for (watcher, expected) in [
        (WATCH.to_owned(), 0),
        (
            WATCH.replace("CombatDamage$ False", "CombatDamage$ True"),
            3,
        ),
    ] {
        let mut sc = scene(&watcher);
        let fox = sc.card(A, Battlefield, "Test Reed Fox");
        let mut s = Script::new(sc.build());
        for _ in 0..55 {
            match s.kind() {
                ChoiceKind::Priority if s.st.turn.step==Step::EndOfCombat=>break,
                ChoiceKind::Priority=>s.pass(),
                ChoiceKind::DeclareAttackers if s.has(|_,o|matches!(o,OptionDesc::Attack{attacker,defender:B} if *attacker==fox)) =>s.pick("attack",|_,o|matches!(o,OptionDesc::Attack{attacker,defender:B} if *attacker==fox)),
                ChoiceKind::DeclareAttackers=>s.respond(Response::Pick(vec![])),
                k=>panic!("{k:?}"),
            };
        }
        assert_eq!(s.st.player(B).life, 37);
        assert_eq!(draws(&s), expected);
    }
}
#[test]
fn optional_exile_counts_the_same_damage() {
    let watcher=WATCH.replace("Execute$ Read","OptionalDecider$ You | Execute$ Read")
        .replace("DB$ Draw | NumCards$ N","DB$ Dig | Defined$ You | DigNum$ N | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant\n\
        SVar:Grant:DB$ Effect | StaticAbilities$ Play | ForgetOnMoved$ Exile | RememberObjects$ RememberedCard | SubAbility$ Done\n\
        SVar:Play:Mode$ Continuous | Affected$ Card.IsRemembered | MayPlay$ True | AffectedZone$ Exile | Description$ Text.\n\
        SVar:Done:DB$ Cleanup | ClearRemembered$ True");
    for (choice, expected) in [(OptionDesc::Decline, 0), (OptionDesc::Accept, 3)] {
        let mut sc = scene(&watcher);
        sc.card(A, Hand, "Test Hot Wind");
        let mut s = Script::new(sc.build());
        s.cast("Test Hot Wind")
            .target_player(B)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("exile", |_, o| *o == choice);
        assert_eq!(s.st.zones.list(Exile, A).len(), expected);
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })),
            expected > 0
        );
    }
}
#[test]
fn do_not_assume_a_controller_or_an_amount_for_unsupported_filters() {
    for card in [
        WATCH.replace("Emblem.YouCtrl", "Emblem.OppCtrl"),
        WATCH.replace("Emblem.YouCtrl", "Emblem"),
        WATCH.replace("Card.YouCtrl,Emblem.YouCtrl", "Emblem.YouCtrl"),
        WATCH.replace("CombatDamage$ False", "DamageAmount$ EQTargetToughness"),
        WATCH.replace("CombatDamage$ False", "CombatDamage$ Unknown"),
        WATCH.replace("DamageDone", "DamageDoneOnce"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn unrestricted_and_opposing_sources_respect_the_priority_players_role() {
    for (source, caster, expected) in [
        ("Card,Emblem", A, 3),
        ("Card,Emblem", B, 3),
        ("Card.OppCtrl,Emblem.OppCtrl", A, 0),
        ("Card.OppCtrl,Emblem.OppCtrl", B, 3),
    ] {
        let watcher = WATCH
            .replace("Card.YouCtrl,Emblem.YouCtrl", source)
            .replace("ValidTarget$ Opponent", "ValidTarget$ You");
        let mut sc = scene(&watcher);
        sc.turn(caster, Step::PrecombatMain);
        sc.card(caster, Hand, "Test Hot Wind");
        let mut s = Script::new(sc.build());
        s.cast("Test Hot Wind").target_player(A).pay().pass_all();
        if expected > 0 {
            s.pass_all();
        }
        assert_eq!(draws(&s), expected);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn unrestricted_damage_can_be_grouped_by_recipient_when_both_texts_say_so() {
    let watch = WATCH
        .replace("Card.YouCtrl,Emblem.YouCtrl", "Card,Emblem")
        .replace(
            "Text.",
            "Whenever an opponent is dealt noncombat damage, draw a card.",
        )
        .replace("NumCards$ N", "NumCards$ 1");
    let swarm = "Name:Test Thicket Rain\nManaCost:0\nTypes:Instant\n\
     A:SP$ RepeatEach | RepeatCards$ Creature | RepeatSubAbility$ Sting | DamageMap$ True | SpellDescription$ Text.\n\
     SVar:Sting:DB$ DealDamage | Defined$ RememberedController | DamageSource$ Remembered | NumDmg$ 1\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&watch, FOX, swarm], &[]),
        922,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, "Test Reed Watcher");
    sc.cards(B, Battlefield, &["Test Reed Fox"; 2]);
    sc.card(C, Battlefield, "Test Reed Fox");
    sc.card(A, Hand, "Test Thicket Rain");
    let mut s = Script::new(sc.build());
    s.cast("Test Thicket Rain").pay().pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.player(C).life, 39);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![0, 1])).pass_all().pass_all();
    assert_eq!(draws(&s), 2);
}
