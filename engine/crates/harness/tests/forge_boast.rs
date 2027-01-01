//! D-401. Invented scripts. See docs/rules-notes/d401-boast.md.
use engine_core::mana::ManaType::Red;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RAT: &str = "Name:Test Proud Rat\nManaCost:1 B\nTypes:Creature Rat\nPT:2/2\n\
    A:AB$ GainLife | Cost$ 0 | Boast$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TREASURE: &str = "Name:Test Story Weaver\nManaCost:0\nTypes:Creature Spider\nPT:0/4\n\
    T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | Execute$ Fire | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Fire:DB$ Mana | Produced$ R | PersistentMana$ True\n\
    S:Mode$ Activations | ValidCard$ Creature.YouCtrl | ValidSA$ Activated.Boast | ValidPlayer$ You | MinLimit$ 2 | PlayerTurn$ You | Description$ Text.\n\
    AlternateMode:Modal\nOracle:Text.\n\nALTERNATE\n\n\
    Name:Test Thread Cache\nManaCost:0\nTypes:Artifact\n\
    A:AB$ Dig | DigNum$ 2 | ChangeNum$ All | Defined$ You | DestinationZone$ Exile | Cost$ Discard<1/Card> | RememberChanged$ True | SubAbility$ Open | SpellDescription$ Text.\n\
    SVar:Open:DB$ Effect | StaticAbilities$ Play | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ End\n\
    SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
    SVar:Play:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Quench\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[RAT, TREASURE, KILL], &[]),
        401,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn attack(s: &mut Script) {
    go(s, A, Step::BeginningOfCombat);
    let attacker = s.find(A, Battlefield, "Test Proud Rat").unwrap();
    s.pass_all().pick("rat attacks", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(Vec::new()));
    }
}
fn can_boast(s: &Script) -> bool {
    s.has(|g,o|matches!(o,OptionDesc::ActivateAbility{source,..}if g.name(*source)=="Test Proud Rat"))
}

#[test]
fn cr_702_142_once_per_turn_after_declaring_an_attack() {
    let mut sc = setup();
    sc.cards(A, Battlefield, &["Test Proud Rat", "Test Proud Rat"]);
    sc.card(B, Battlefield, "Test Story Weaver");
    let mut s = Script::new(sc.build());
    assert!(!can_boast(&s));
    attack(&mut s);
    let attacker = s.find(A, Battlefield, "Test Proud Rat").unwrap();
    for o in s.options() {
        if let OptionDesc::ActivateAbility { source, .. } = o {
            assert_eq!(*source, attacker);
        }
    }
    s.activate("Test Proud Rat");
    assert_eq!(s.st.stack.len(), 1);
    assert!(!can_boast(&s));
    s.pass_all();
    assert_eq!(s.st.player(A).life, 21);
    go(&mut s, A, Step::PostcombatMain);
    assert!(!can_boast(&s));
    go(&mut s, B, Step::Upkeep);
    s.pass();
    assert_eq!(s.who(), A);
    assert!(!can_boast(&s));
    attack(&mut s);
    assert!(can_boast(&s));
}

#[test]
fn cr_611_3_twice_rechecked_on_the_battlefield_and_does_not_stack() {
    for destroy in [true, false] {
        let mut sc = setup();
        sc.card(A, Battlefield, "Test Proud Rat");
        sc.cards(A, Hand, &["Test Story Weaver", "Test Story Weaver"]);
        sc.card(B, Hand, "Test Quench");
        let mut s = Script::new(sc.build());
        attack(&mut s);
        s.activate("Test Proud Rat").pass_all();
        go(&mut s, A, Step::PostcombatMain);
        assert!(!can_boast(&s));
        s.cast("Test Story Weaver").pass_all();
        assert!(can_boast(&s));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            if destroy {
                g.pass()
                    .cast("Test Quench")
                    .target("Test Story Weaver")
                    .pass_all();
                assert!(!can_boast(g));
                assert_eq!(g.st.player(A).mana_pool.total(), 0);
            } else {
                g.cast("Test Story Weaver").pass_all().pass_all();
                go(g, A, Step::End);
                assert_eq!(g.st.player(A).mana_pool.amounts[Red.index()], 1);
                assert!(player_view(&g.st, B).players[0].carried_mana[0].persistent);
                g.activate("Test Proud Rat");
                assert!(!can_boast(g));
                g.pass_all();
                assert_eq!(g.st.player(A).life, 22);
                assert!(!can_boast(g));
            }
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}

#[test]
fn cr_712_8_the_other_face_discard_and_play_until_turn_ends() {
    let mut sc = setup();
    sc.cards(
        A,
        Hand,
        &["Test Story Weaver", "Test Quench", "Test Proud Rat"],
    );
    let mut s = Script::new(sc.build());
    s.cast_face("Test Thread Cache").pass_all();
    let id = s.find(A, Battlefield, "Test Thread Cache").unwrap();
    s.pick(
        "open cache",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id),
    );
    s.pick(
        "discard",
        |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Quench"),
    );
    assert!(s.find(A, Graveyard, "Test Quench").is_some());
    assert!(s.find(A, Exile, "Forest").is_none());
    s.pass_all();
    let plays = |g: &Script| {
        g.options()
            .iter()
            .filter(|o| matches!(o,OptionDesc::PlayLand{card}if g.st.object(*card).zone==Exile))
            .count()
    };
    assert_eq!(plays(&s), 2);
    go(&mut s, B, Step::Upkeep);
    go(&mut s, A, Step::PrecombatMain);
    assert_eq!(plays(&s), 0);
    assert!(s.find(A, Exile, "Forest").is_some());
}

#[test]
fn malformed_limits_and_other_static_filters_are_blocked() {
    for bad in [
        RAT.replace("Boast$ True", "Boast$ Maybe"),
        RAT.replace("Boast$ True", "Boast$ True | ActivationLimit$ 2"),
        TREASURE.replace("PlayerTurn$ You", "PlayerTurn$ Opponent"),
        TREASURE.replace("Creature.YouCtrl", "Creature"),
        TREASURE.replace("MinLimit$ 2", "MinLimit$ 3"),
        TREASURE.replace("Activated.Boast", "Activated.Cycling"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

fn go(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..80 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missed {step:?}");
}

#[test]
fn cr_508_4_arriving_attacking_never_counts_as_having_attacked() {
    let spell = "Name:Test Rat Parade\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ b_2_2_test_rat | TokenTapped$ True | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";
    let token = RAT.replace("ManaCost:1 B", "ManaCost:no cost\nColors:black");
    let awake = "Name:Test Parade Captain\nManaCost:0\nTypes:Creature Rat\nPT:2/2\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[spell, awake], &[("b_2_2_test_rat", &token)]),
        401,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Hand, "Test Rat Parade");
    let attacker = sc.card(A, Battlefield, "Test Parade Captain");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("parade", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    s.cast("Test Rat Parade").pass_all();
    if matches!(s.kind(), ChoiceKind::ChooseDefender { .. }) {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(
        s.count(|e| matches!(e, engine_core::Event::EnteredAttacking { .. })),
        1
    );
    assert!(s.find(A, Battlefield, "Test Proud Rat").is_some());
    assert!(!can_boast(&s));
}
