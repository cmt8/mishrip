//! D-931. CR 508.3, 603.2c, 609.4 and 611.2.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Cliff Refuge";
const WATCH: &str = "Name:Test Cliff Refuge\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ AttackersDeclared | AttackingPlayer$ Player.Opponent | AttackedTarget$ You,Planeswalker.YouCtrl | TriggerZones$ Battlefield | Execute$ Exile | TriggerDescription$ Text.\n\
 SVar:Exile:DB$ Dig | Defined$ TriggeredAttackingPlayer | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Permit\n\
 SVar:Permit:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Access | Duration$ Permanent | ExileOnMoved$ Exile | SubAbility$ End\n\
 SVar:Access:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreColor$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Whenever an opponent attacks you and/or one or more planeswalkers you control, exile the top card of that player's library. You may play that card for as long as it remains exiled, and you may spend mana as though it were mana of any color to cast it.";
const FOX: &str = "Name:Test Cliff Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/3\nOracle:";
const WALKER: &str = "Name:Test Cliff Sage\nManaCost:1\nTypes:Legendary Planeswalker Toy\nLoyalty:4\n\
 A:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TEA: &str = "Name:Test Cliff Tea\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:You gain 2 life.";
const KILL: &str = "Name:Test Cliff Removal\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(n: usize, top: &str) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, FOX, WALKER, TEA, KILL], &[]),
        931,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(B, Step::BeginningOfCombat);
    sc.cards(A, Battlefield, &[NAME, "Forest"]);
    let walker = sc.card(A, Battlefield, "Test Cliff Sage");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    sc.cards(B, Battlefield, &vec!["Test Cliff Fox"; n]);
    sc.card(B, Library, top);
    sc.card(B, Hand, "Test Cliff Removal");
    let mut s = Script::new(sc.build());
    s.pass_all();
    (s, walker)
}
#[test]
fn attacking_one_or_both_defenders_identifies_one_library_and_its_top_card() {
    for (direct, walker) in [(true, false), (false, true), (true, true)] {
        let (mut s, id) = scene(if direct && walker { 2 } else { 1 }, "Test Cliff Tea");
        let source = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(text.contains("mana of any color"), "{text}");
        if direct {
            s.pick("player", |_, o| {
                matches!(o, OptionDesc::Attack { defender: A, .. })
            });
        }
        if walker {
            s.pick("walker",|_,o|matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==id));
        }
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Cliff Removal")
            .target_object(source)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.exile.len(), 1);
        assert!(s.find(B, Exile, "Test Cliff Tea").is_some());
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            assert!(!g.can_cast("Test Cliff Tea"));
            g.pass().pass();
            assert_eq!(g.who(), A);
            g.cast("Test Cliff Tea").pay().pass_all();
            assert_eq!(g.st.player(A).life, 42);
            assert!(g.find(B, Graveyard, "Test Cliff Tea").is_some());
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn unrelated_attacks_leave_the_library_alone() {
    let (mut s, _) = scene(1, "Test Cliff Tea");
    s.pick("other", |_, o| {
        matches!(o, OptionDesc::Attack { defender: C, .. })
    });
    assert!(s.st.stack.is_empty());
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn the_land_permission_lasts_until_a_later_turn_but_respects_timing() {
    let (mut s, _) = scene(1, "Island");
    s.pick("player", |_, o| {
        matches!(o, OptionDesc::Attack { defender: A, .. })
    })
    .pass_all();
    let id = s.find(B, Exile, "Island").unwrap();
    let land = OptionDesc::PlayLand { card: id };
    for _ in 0..220 {
        match s.kind() {
            ChoiceKind::Priority
                if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain =>
            {
                s.pick("play", |_, o| *o == land);
                assert!(s.st.zones.exile.is_empty());
                assert!(!s.st.objects.contains_key(&id));
                return;
            }
            ChoiceKind::Priority => {
                assert!(!s.options().contains(&land));
                s.pass();
            }
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            k => panic!("{k:?}"),
        }
    }
    panic!("no opportunity for land play");
}
#[test]
fn reject_unbound_attack_participants_or_an_unsupported_group_permission() {
    for card in [
        WATCH.replace("TriggeredAttackingPlayer", "TriggeredDefendingPlayer"),
        WATCH.replace("You,Planeswalker.YouCtrl", "Player.EnchantedBy"),
        WATCH.replace("DigNum$ 1", "DigNum$ 2"),
        WATCH.replace("ExileOnMoved$ Exile", "ExileOnMoved$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn the_attacker_creates_one_token_for_a_declaration_against_several_opponents() {
    const SOURCE: &str = "Name:Test Cliff Market\nManaCost:2\nTypes:Enchantment\n\
    T:Mode$ AttackersDeclared | AttackedTarget$ Opponent | Execute$ Reward | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Reward:DB$ Token | TokenScript$ test_cliff_frog | TokenOwner$ TriggeredAttackingPlayer\nOracle:Text.";
    let token = (
        "test_cliff_frog",
        "Name:Test Cliff Frog\nManaCost:no cost\nColors:green\nTypes:Creature Frog\nPT:1/1\nOracle:",
    );
    for (attacker, one, two) in [(A, B, C), (B, A, C)] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[SOURCE, FOX], &[token]),
            931,
        );
        for p in [A, B, C] {
            sc.library(p, "Forest", 8);
        }
        sc.turn(attacker, Step::BeginningOfCombat);
        let source = sc.card(A, Battlefield, "Test Cliff Market");
        sc.cards(attacker, Battlefield, &["Test Cliff Fox"; 2]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("a player attacks one or more of your opponents")
                && text.contains("that attacking player creates"),
            "{text}"
        );
        s.pass_all();
        for defender in [one, two] {
            s.pick(
                "attack",
                |_, o| matches!(o,OptionDesc::Attack{defender:p,..} if *p==defender),
            );
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(s.find(attacker, Battlefield, "Test Cliff Frog").is_some());
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).is_token)
                .count(),
            1
        );
    }
}
