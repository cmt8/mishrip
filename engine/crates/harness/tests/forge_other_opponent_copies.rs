//! D-1645. See docs/rules-notes/d1645-other-opponent-copies.md.
use card_model::{CounterKind, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const RAIDER: &str = "Name:Test Frost Thief\nManaCost:2 U\nTypes:Legendary Creature Elf\nPT:3/2\n\
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Attacked$ Player | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ RepeatEach | RepeatPlayers$ OppNonTriggeredDefender | RepeatSubAbility$ Make | ChangeZoneTable$ True | SubAbility$ Later\n\
SVar:Make:DB$ CopyPermanent | Defined$ TriggeredAttackerLKICopy | TokenAttacking$ Remembered | TokenTapped$ True | ImprintTokens$ True | NonLegendary$ True\n\
SVar:Later:DB$ DelayedTrigger | Mode$ Phase | Phase$ EndCombat | Execute$ Offer | RememberObjects$ ImprintedLKI | TriggerDescription$ Text. | SubAbility$ Forget\n\
SVar:Offer:DB$ SacrificeAll | Defined$ DelayTriggerRememberedLKI\n\
SVar:Forget:DB$ Cleanup | ClearImprinted$ True\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Toll | TriggerDescription$ Text.\n\
SVar:Toll:DB$ LoseLife | Defined$ TriggeredTarget | LifeAmount$ N\nSVar:N:TriggeredTarget$LifeTotal/HalfUp\nOracle:Text.";
const DOUBLE: &str = "Name:Test Echo Field\nManaCost:2\nTypes:Artifact\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const WALKER: &str = "Name:Test Poet\nManaCost:3\nTypes:Legendary Planeswalker Poet\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Noon Siege\nManaCost:0\nTypes:Battle Siege\nDefense:4\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Noon Giant\nManaCost:no cost\nColors:red\nTypes:Creature Giant\nPT:5/5\nOracle:Text.";
const KILL: &str = "Name:Test Abyss\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(n: u8, doubled: bool) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[RAIDER, DOUBLE, WALKER, SIEGE, KILL], &[]),
        1645,
    );
    sc.turn(A, Step::PrecombatMain);
    let attacker = sc.card(A, Battlefield, "Test Frost Thief");
    let walker = sc.card(B, Battlefield, "Test Poet");
    sc.counters(walker, CounterKind::LOYALTY, 5);
    if doubled {
        sc.card(A, Battlefield, "Test Echo Field");
        sc.counters(attacker, CounterKind::PlusOne, 2);
    }
    sc.cards(A, Hand, &["Test Noon Siege", "Test Abyss"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    for part in [
        "for each other opponent",
        "attacking that opponent",
        "isn't legendary",
        "sacrifice those tokens",
    ] {
        assert!(text.to_lowercase().contains(part), "{text}");
    }
    s.cast("Test Noon Siege").pass_all();
    if n > 2 {
        s.pick("protect", |_, o| *o == OptionDesc::Player { player: B });
    }
    let battle = s.find(A, Battlefield, "Test Noon Siege").unwrap();
    s.pass_all().pass_all();
    (s, attacker, walker, battle)
}

fn finish(s: &mut Script) {
    for _ in 0..100 {
        if s.st.turn.step == Step::PostcombatMain {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()))
            }
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(Vec::new())),
            k => panic!("unexpected choice {k:?}"),
        };
    }
    panic!("combat did not finish");
}

#[test]
fn every_copy_hits_its_assigned_opponent_then_only_the_copies_are_sacrificed() {
    let (mut s, attacker, ..) = scene(4, false);
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: C,
        }
    })
    .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    let attacks = &s.st.combat.as_ref().unwrap().attackers;
    assert_eq!(attacks.len(), 3);
    let mut copies = Vec::new();
    for defender in [B, D] {
        let id = attacks
            .iter()
            .find(|a| a.defender == defender)
            .unwrap()
            .attacker;
        assert!(s.st.object(id).tapped);
        assert!(!chars(&s.st, id).supertypes.contains(&Supertype::Legendary));
        copies.push(id);
    }
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects, copies);
    let again = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(again.state_hash(), s.st.state_hash());
    finish(&mut s);
    for p in [B, C, D] {
        assert_eq!(s.st.player(p).life, 18);
    }
    assert!(s.st.zones.battlefield.contains(&attacker));
    assert!(copies.iter().all(|id| !s.st.objects.contains_key(id)));
    assert_eq!(
        s.count(|e| matches!(e, Event::Sacrificed { player: A, .. })),
        2
    );
}

#[test]
fn removed_source_still_produces_a_full_doubled_group_without_its_counters() {
    let (mut s, attacker, ..) = scene(4, true);
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: D,
        }
    });
    s.cast("Test Abyss")
        .target_object(attacker)
        .pass_all()
        .pass_all();
    let attacks = &s.st.combat.as_ref().unwrap().attackers;
    assert_eq!(attacks.len(), 4);
    for p in [B, C] {
        assert_eq!(attacks.iter().filter(|a| a.defender == p).count(), 2);
    }
    for a in attacks {
        assert_eq!(chars(&s.st, a.attacker).power, Some(3));
    }
    assert_eq!(s.st.delayed[0].objects.len(), 4);
    finish(&mut s);
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 4);
    assert_eq!(s.st.player(D).life, 40);
}

#[test]
fn attacking_a_permanent_never_triggers_and_a_duel_has_no_other_opponents() {
    for option in 0..3 {
        let (mut s, attacker, planeswalker, battle) = scene(if option == 2 { 2 } else { 3 }, false);
        let attack = match option {
            0 => OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker,
            },
            1 => OptionDesc::AttackBattle { attacker, battle },
            _ => OptionDesc::Attack {
                attacker,
                defender: B,
            },
        };
        s.pick("attack", |_, o| *o == attack);
        assert_eq!(s.st.stack.len(), usize::from(option == 2));
        if option == 2 {
            s.pass_all();
        }
        assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
        assert!(s.st.delayed.iter().all(|d| d.objects.is_empty()));
    }
}

#[test]
fn reject_unsupported_repeat_assignment_and_tracking() {
    for (before, after) in [
        ("Attacked$ Player", "Attacked$ Player,Planeswalker"),
        ("OppNonTriggeredDefender", "Opponent"),
        ("TokenTapped$ True", "TokenTapped$ False"),
        ("TokenAttacking$ Remembered", "TokenAttacking$ True"),
        ("ImprintTokens$ True", "ImprintTokens$ False"),
        ("NonLegendary$ True", "NonLegendary$ True | Optional$ True"),
        ("Phase$ EndCombat", "Phase$ End of Turn"),
        ("DelayTriggerRememberedLKI", "Self"),
        ("ClearImprinted$ True", "ClearImprinted$ False"),
    ] {
        assert!(
            !forge_test_blockers(&RAIDER.replace(before, after)).is_empty(),
            "{before}"
        );
    }
}
