//! D-2600. See docs/rules-notes/d2600-borrowed-creatures.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Twilight Truce";
const TRUCE: &str = "Name:Test Twilight Truce
ManaCost:0
Types:Sorcery
A:SP$ GainControl | ValidTgts$ Opponent | AllValid$ Creature.TargetedPlayerCtrl | AddKWs$ Haste | Untap$ True | NewController$ You | LoseControl$ EOT | RememberControlled$ True | SubAbility$ Bind
SVar:Bind:DB$ Effect | RememberObjects$ TargetedPlayer & RememberedCard | StaticAbilities$ Keep,Spare | SubAbility$ Clear
SVar:Keep:Mode$ CantSacrifice | ValidCard$ Card.IsRemembered+YouCtrl | Description$ Text.
SVar:Spare:Mode$ CantAttack | ValidCard$ Creature.YouCtrl | Target$ Player.IsRemembered | Description$ Text.
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Borrow an opponent's creatures. You can't attack that player this turn. You can't sacrifice those creatures this turn.";
const FOX: &str = "Name:Test Twilight Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const OWL: &str =
    "Name:Test Twilight Owl\nManaCost:0\nTypes:Creature Bird\nPT:2/1\nK:Shroud\nOracle:Shroud";
const RUSH: &str =
    "Name:Test Twilight Runner\nManaCost:0\nTypes:Creature Scout\nPT:2/1\nK:Haste\nOracle:Haste";
const ALTAR: &str = "Name:Test Twilight Mill\nManaCost:1\nTypes:Artifact\nA:AB$ Draw | Cost$ Sac<1/Creature> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const EDICT: &str = "Name:Test Twilight Toll\nManaCost:0\nTypes:Instant\nA:SP$ Sacrifice | Defined$ You | SacValid$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Twilight Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Twilight Ward\nManaCost:0\nTypes:Instant\nA:SP$ Pump | Defined$ Player | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Twilight Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const WALKER: &str = "Name:Test Tidal Guide\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BATTLE: &str = "Name:Test Tidal Siege\nManaCost:2\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Surge\nManaCost:no cost\nColors:blue\nTypes:Creature Fish\nPT:2/3\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                TRUCE, FOX, OWL, RUSH, ALTAR, EDICT, TAKE, WARD, KILL, WALKER, BATTLE,
            ],
            &[],
        ),
        2600,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 9);
    }
    let spell = sc.card(A, Hand, NAME);
    (sc, spell)
}
fn borrow(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_player(B).pass_all();
    s
}
#[test]
fn only_the_opponent_is_targeted_and_the_original_group_gets_haste_and_untaps() {
    let (mut sc, spell) = scene();
    sc.turn(A, Step::PostcombatMain);
    let owl = sc.card(B, Battlefield, "Test Twilight Owl");
    let fox = sc.card(B, Battlefield, "Test Twilight Fox");
    let other = sc.card(C, Battlefield, "Test Twilight Fox");
    for id in [owl, fox, other] {
        sc.tapped(id);
    }
    sc.counters(fox, CounterKind::STUN, 1);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("target opponent")
            && text.contains("can't attack that player")
            && text.contains("can't sacrifice those creatures"),
        "{text}"
    );
    s.cast(NAME).target_player(B).pass_all();
    for id in [owl, fox] {
        let c = chars(&s.st, id);
        assert_eq!(c.controller, A);
        assert!(c.has(Keyword::Haste));
    }
    assert!(!s.st.object(owl).tapped);
    assert!(s.st.object(fox).tapped);
    assert_eq!(chars(&s.st, other).controller, C);
    assert!(s.st.object(other).tapped);
    assert!(!chars(&s.st, other).has(Keyword::Haste));
    for _ in 0..18 {
        if s.st.turn.active != A {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    for id in [owl, fox] {
        let c = chars(&s.st, id);
        assert_eq!(c.controller, B);
        assert!(!c.has(Keyword::Haste));
    }
    assert!(s.st.lasting.is_empty());
}

#[test]
fn attack_restriction_tracks_the_player_but_not_their_planeswalker_or_a_battle() {
    let (mut sc, _) = scene();
    let own = sc.card(A, Battlefield, "Test Twilight Fox");
    let fox = sc.card(B, Battlefield, "Test Twilight Fox");
    let walker = sc.card(B, Battlefield, "Test Tidal Guide");
    sc.counters(walker, CounterKind::LOYALTY, 3);
    let battle = sc.card(C, Battlefield, "Test Tidal Siege");
    sc.counters(battle, CounterKind::DEFENSE, 5);
    let mut s = Script::new(sc.build());
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
    s.cast(NAME).target_player(B).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all();
        assert_eq!(g.kind(), ChoiceKind::DeclareAttackers);
        // The declaration asks about one attacker at a time.
        let mut options = Vec::new();
        while g.kind() == ChoiceKind::DeclareAttackers {
            options.extend_from_slice(g.options());
            g.pick("planeswalker", |_, o| matches!(o, OptionDesc::AttackPlaneswalker { planeswalker,.. } if *planeswalker == walker));
        }
        for attacker in [own, fox] {
            assert!(!options.contains(&OptionDesc::Attack {
                attacker,
                defender: B
            }));
            assert!(options.contains(&OptionDesc::Attack {
                attacker,
                defender: C
            }));
            assert!(options.contains(&OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: walker
            }));
            assert!(options.contains(&OptionDesc::AttackBattle { attacker, battle }));
        }
    }
}

#[test]
fn new_attackers_still_cannot_attack_the_player_when_no_borrowed_creatures_remain() {
    for empty in [true, false] {
        let (mut sc, _) = scene();
        sc.card(A, Hand, "Test Twilight Runner");
        sc.card(A, Hand, "Test Twilight Storm");
        let fox = (!empty).then(|| sc.card(B, Battlefield, "Test Twilight Fox"));
        let mut s = borrow(sc);
        if let Some(id) = fox {
            s.cast("Test Twilight Storm").target_object(id).pass_all();
            assert!(!s.st.still_there(id));
        }
        s.cast("Test Twilight Runner")
            .pass_all()
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
        assert!(!s.has(|_, o| matches!(o, OptionDesc::Attack { defender: B, .. })));
        assert!(s.has(|_, o| matches!(o, OptionDesc::Attack { defender: C, .. })));
    }
}

fn can_pay(s: &Script) -> bool {
    s.has(|s,o|matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)=="Test Twilight Mill"))
}

#[test]
fn ignore_the_borrowed_group_for_costs_and_forced_sacrifices() {
    let (mut sc, _) = scene();
    let own = sc.card(A, Battlefield, "Test Twilight Fox");
    let fox = sc.card(B, Battlefield, "Test Twilight Fox");
    let owl = sc.card(B, Battlefield, "Test Twilight Owl");
    sc.card(A, Battlefield, "Test Twilight Mill");
    sc.cards(A, Hand, &["Test Twilight Toll", "Test Twilight Toll"]);
    let mut s = borrow(sc);
    assert!(can_pay(&s));
    s.cast("Test Twilight Toll").pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: own }]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert!(!g.st.still_there(own));
        assert!(!can_pay(g));
        g.cast("Test Twilight Toll").pass_all();
        assert!(g.st.still_there(fox) && g.st.still_there(owl));
        assert_eq!(g.kind(), ChoiceKind::Priority);
    }
}

#[test]
fn the_prohibition_binds_only_the_borrowing_player() {
    let (mut sc, _) = scene();
    let fox = sc.card(B, Battlefield, "Test Twilight Fox");
    sc.card(A, Battlefield, "Test Twilight Mill");
    sc.card(B, Battlefield, "Test Twilight Mill");
    sc.cards(B, Hand, &["Test Twilight Theft", "Test Twilight Toll"]);
    let mut s = borrow(sc);
    assert!(!can_pay(&s));
    s.pass()
        .cast("Test Twilight Theft")
        .target_object(fox)
        .pass_all()
        .pass();
    assert_eq!(chars(&s.st, fox).controller, B);
    assert!(can_pay(&s));
    s.cast("Test Twilight Toll")
        .pass_all()
        .pick("reclaimed creature", |_, o| {
            *o == OptionDesc::Card { card: fox }
        });
    assert!(!s.st.still_there(fox));
}

#[test]
fn an_illegal_player_target_prevents_both_control_and_the_attack_restriction() {
    let (mut sc, _) = scene();
    let fox = sc.card(B, Battlefield, "Test Twilight Fox");
    sc.card(A, Battlefield, "Test Twilight Owl");
    sc.card(A, Hand, "Test Twilight Ward");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .target_player(B)
        .cast("Test Twilight Ward")
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, fox).controller, B);
    s.pass_all().pass_all();
    assert!(s.has(|_, o| matches!(o, OptionDesc::Attack { defender: B, .. })));
}

#[test]
fn reject_different_durations_recipient_groups_or_extra_instructions() {
    for (from, to) in [
        ("Player.IsRemembered", "Player.Opponent"),
        ("Creature.YouCtrl", "Creature.IsRemembered"),
        ("Card.IsRemembered+YouCtrl", "Card.IsRemembered"),
        ("TargetedPlayer & RememberedCard", "RememberedCard"),
        ("Untap$ True", "Untap$ False"),
        (
            "sacrifice those creatures this turn",
            "sacrifice those creatures during combat",
        ),
        (
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ Unknown",
        ),
    ] {
        assert!(
            !forge_test_blockers(&TRUCE.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
