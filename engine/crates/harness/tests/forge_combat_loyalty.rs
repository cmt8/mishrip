//! D-2490. CR 118.11–12, 400.7, 510.2, 603.2c, 606.3, 903.9b.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WALKER: &str = "Test Dune Guide";
const OTHER: &str = "Test Dune Visitor";
const CAT: &str = "Test Dune Cat";
const GUIDE: &str = "Name:Test Dune Guide\nManaCost:1\nTypes:Planeswalker Guide\nLoyalty:3\n\
T:Mode$ DamageDoneOnce | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Offer | TriggerDescription$ Text.\n\
SVar:Offer:AB$ Effect | Cost$ Return<1/Card.TriggeredSources> | StaticAbilities$ Increase\n\
SVar:Increase:Mode$ NumLoyaltyAct | ValidCard$ Card.EffectSource | Twice$ True\n\
A:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | SpellDescription$ Text.\nOracle:Text.";
const VISITOR: &str = "Name:Test Dune Visitor\nManaCost:1\nTypes:Planeswalker Visitor\nLoyalty:3\n\
A:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | SpellDescription$ Text.\nOracle:Text.";
const DEALER: &str = "Name:Test Dune Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
const STEAL: &str = "Name:Test Dune Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BLINK: &str = "Name:Test Dune Blink\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Permanent | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GUIDE, VISITOR, DEALER, STEAL, BLINK], &[]),
        2490,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    for name in [WALKER, OTHER] {
        let o = sc.card(A, Battlefield, name);
        sc.counters(o, CounterKind::LOYALTY, 3);
    }
    sc.cards(B, Hand, &["Test Dune Claim", "Test Dune Blink"]);
    sc
}
fn attack(sc: Scenario, attackers: &[(ObjectId, PlayerId)]) -> Script {
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Battlefield, WALKER).unwrap())).join(" ");
    assert!(
        words.contains("one or more")
            && words.contains("return one of them to its owner's hand")
            && words.contains("twice")
            && !words.contains("each turn"),
        "{words}"
    );
    s.pass_all();
    for &(attacker, defender) in attackers {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all().pass_all();
    s
}
fn available(s: &Script, name: &str) -> bool {
    let id = s.find(A, Battlefield, name).unwrap();
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn check_uses(s: &mut Script, twice: bool) {
    for _ in 0..4 {
        if s.st.turn.step == Step::PostcombatMain {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.step, Step::PostcombatMain);
    s.activate(OTHER).pass_all();
    assert!(!available(s, OTHER));
    s.activate(WALKER).pass_all();
    assert_eq!(available(s, WALKER), twice);
    if twice {
        s.activate(WALKER).pass_all();
        assert!(!available(s, WALKER));
    }
}
#[test]
fn different_recipients_have_disjoint_choices_and_twice_is_a_limit() {
    let mut sc = scene();
    let dealers = sc.cards(A, Battlefield, &[CAT; 4]);
    let mut s = attack(sc, &[(dealers[0], B), (dealers[1], B), (dealers[2], C)]);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1])).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let mut sizes = vec![];
        for i in 0..2 {
            if i > 0 {
                g.pass_all();
            }
            assert_eq!((g.kind(), g.who()), (ChoiceKind::ReturnToHand, A));
            assert_eq!(g.decision().prim, Primitive::PickN { min: 0, max: 1 });
            let choices = g.options();
            sizes.push(choices.len());
            assert!(!choices.contains(&OptionDesc::Card { card: dealers[3] }));
            assert_eq!(
                choices.contains(&OptionDesc::Card { card: dealers[2] }),
                choices.len() == 1
            );
            assert!(g.decision().validate(&Response::Pick(vec![0, 1])).is_err());
            g.respond(Response::Pick(vec![0]));
        }
        sizes.sort();
        assert_eq!(sizes, [1, 2]);
        assert_eq!(g.st.zones.hands[0].len(), 2);
        check_uses(g, true);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn decline_or_a_blinked_dealer_grants_nothing_but_control_changes_do_not_matter() {
    for action in [None, Some("Test Dune Blink"), Some("Test Dune Claim")] {
        let mut sc = scene();
        let cat = sc.card(A, Battlefield, CAT);
        let mut s = attack(sc, &[(cat, B)]);
        if let Some(spell) = action {
            s.pass().cast(spell).target_object(cat).pass_all();
        }
        s.pass_all();
        if action == Some("Test Dune Blink") {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_ne!(s.find(A, Battlefield, CAT).unwrap(), cat);
        } else {
            assert_eq!(s.options(), [OptionDesc::Card { card: cat }]);
            s.respond(Response::Pick(if action.is_some() {
                vec![0]
            } else {
                vec![]
            }));
        }
        let returned = action == Some("Test Dune Claim");
        assert_eq!(s.find(A, Hand, CAT).is_some(), returned);
        check_uses(&mut s, returned);
    }
}
#[test]
fn a_replacement_does_not_undo_payment_and_a_fresh_source_cannot_reuse_permission() {
    for blink in [false, true] {
        let mut sc = scene();
        let cat = sc.commander(A, Battlefield, CAT);
        let mut s = attack(sc, &[(cat, B)]);
        s.pass_all().respond(Response::Pick(vec![0]));
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        s.pick("command", |_, o| *o == OptionDesc::Accept);
        assert!(s.find(A, Command, CAT).is_some());
        if blink {
            let old = s.find(A, Battlefield, WALKER).unwrap();
            s.pass()
                .cast("Test Dune Blink")
                .target_object(old)
                .pass_all();
            assert_ne!(s.find(A, Battlefield, WALKER).unwrap(), old);
        }
        check_uses(&mut s, !blink);
    }
}
#[test]
fn other_groups_costs_and_scopes_are_blocked() {
    for bad in [
        GUIDE.replace("Return<1/", "Return<2/"),
        GUIDE.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        GUIDE.replace("CombatDamage$ True", "CombatDamage$ False"),
        GUIDE.replace("Card.EffectSource", "Planeswalker.YouCtrl"),
        GUIDE.replace("Twice$ True", "Additional$ 1"),
        GUIDE.replace(
            "StaticAbilities$ Increase",
            "StaticAbilities$ Increase | Duration$ Permanent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2626. CR 510.2, 603.2c, 603.7a–c,e.
const WATCH: &str = "Name:Test Dune Sentry
ManaCost:1
Types:Planeswalker Sentry
Loyalty:3
A:AB$ Animate | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | Defined$ Self | Triggers$ Watch | Duration$ UntilYourNextTurn | SpellDescription$ Text.
SVar:Watch:Mode$ DamageDone | ValidSource$ Creature | ValidTarget$ Card.Self | TriggerZones$ Battlefield | CombatDamage$ True | Execute$ End
SVar:End:DB$ Destroy | Defined$ TriggeredSourceLKICopy
Oracle:Until your next turn, whenever a creature deals combat damage to this planeswalker, destroy that creature.";
const SENTRY: &str = "Test Dune Sentry";

fn watch(loyalty: u32, attackers: usize) -> (Script, ObjectId, Vec<ObjectId>) {
    let take = STEAL.replace("ValidTgts$ Creature", "ValidTgts$ Planeswalker");
    let cat = DEALER.replace("Oracle:", "A:AB$ DealDamage | Cost$ 0 | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.");
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, &cat, &take, BLINK], &[]),
        2626,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    let walker = sc.card(A, Battlefield, SENTRY);
    sc.counters(walker, CounterKind::LOYALTY, loyalty);
    sc.cards(B, Hand, &["Test Dune Claim", "Test Dune Blink"]);
    let ids = sc.cards(B, Battlefield, &vec![CAT; attackers]);
    sc.card(C, Battlefield, CAT);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(walker)).join(" ").to_lowercase();
    for phrase in [
        "until your next turn, whenever a creature deals combat damage to this planeswalker",
        "destroy that creature",
    ] {
        assert!(words.contains(phrase), "{words}");
    }
    s.activate(SENTRY).pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    s = Script::new(load_json(&save_json(&s.st)).unwrap());
    advance(&mut s, B, Step::PrecombatMain);
    (s, walker, ids)
}
fn advance(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..120 {
        if (s.st.turn.active, s.st.turn.step) == (player, step) {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass_all();
            }
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    panic!("did not reach {step:?}");
}
fn strike(s: &mut Script, walker: ObjectId, attackers: &[ObjectId]) {
    let active = s.st.turn.active;
    advance(s, active, Step::BeginningOfCombat);
    s.pass_all();
    for &attacker in attackers {
        s.pick("attack", |_, o| {
            *o == OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: walker,
            }
        });
    }
    advance(s, active, Step::CombatDamage);
}
#[test]
fn simultaneous_combat_damage_triggers_for_each_dealer_even_when_the_walker_dies() {
    let (mut s, walker, ids) = watch(1, 2);
    strike(&mut s, walker, &ids);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderTriggers, A));
    s.respond(Response::Order(vec![1, 0]));
    assert!(s.find(A, Graveyard, SENTRY).is_some());
    assert_eq!(s.st.stack.len(), 2);
    for id in ids {
        assert!(s.st.stack.iter().any(|obj| obj.subject == Some(id)));
    }
    s.pass_all().pass_all();
    assert!(s.find(B, Battlefield, CAT).is_none());
}
#[test]
fn noncombat_damage_and_new_objects_skip_the_watch() {
    let (mut s, walker, ids) = watch(4, 1);
    s.activate(CAT).target_object(walker).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), 4);
    strike(&mut s, walker, &ids);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Dune Blink")
        .target_object(ids[0])
        .pass_all()
        .pass_all();
    assert_ne!(s.find(B, Battlefield, CAT).unwrap(), ids[0]);
    assert!(s.find(B, Graveyard, CAT).is_none());
    let (mut s, old, ids) = watch(4, 1);
    s.cast("Test Dune Blink").target_object(old).pass_all();
    let walker = s.find(A, Battlefield, SENTRY).unwrap();
    assert_ne!(old, walker);
    strike(&mut s, walker, &ids);
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_change_of_control_does_not_shift_the_watcher_or_its_expiration() {
    let (mut s, walker, _) = watch(4, 1);
    s.cast("Test Dune Claim").target_object(walker).pass_all();
    assert_eq!(engine_core::layers::controller_of(&s.st, walker), B);
    advance(&mut s, C, Step::PrecombatMain);
    let cat = s.find(C, Battlefield, CAT).unwrap();
    strike(&mut s, walker, &[cat]);
    assert_eq!(s.st.stack.last().unwrap().controller, A);
    s.pass_all();
    assert!(s.find(C, Graveyard, CAT).is_some());
    assert_eq!(s.st.delayed.len(), 1);
    advance(&mut s, A, Step::Upkeep);
    assert!(s.st.delayed.is_empty());
}
#[test]
fn the_delayed_watch_requires_one_receiver_and_exact_combat_source() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for bad in [
        WATCH.replace("ValidTarget$ Card.Self", "ValidTarget$ Planeswalker"),
        WATCH.replace("CombatDamage$ True", "CombatDamage$ False"),
        WATCH.replace(
            "Defined$ TriggeredSourceLKICopy",
            "Defined$ TriggeredTarget",
        ),
        WATCH.replace("ValidSource$ Creature", "ValidSource$ Creature.OppCtrl"),
        WATCH.replace("Until your next turn, whenever", "At end of turn, if"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_fixed_group_of_tokens_has_its_own_quoted_trigger() {
    const FOX: &str = "Name:Fox Token
ManaCost:no cost
Colors:white
Types:Creature Fox
PT:2/1
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Loss | TriggerDescription$ Text.
SVar:Loss:DB$ LosesGame | Defined$ TriggeredTarget
Oracle:Text.";
    let walker=WATCH.replace("A:AB$ Animate","A:AB$ Token | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | TokenScript$ test_watching_fox | TokenAmount$ 2 | TokenOwner$ You | SpellDescription$ Text.\nA:AB$ Animate")
        + r#"\nCreate two 2/1 white Fox creature tokens with "Whenever this token deals combat damage to a player, that player loses the game.""#;
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&walker], &[("test_watching_fox", FOX)]),
        2626,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    let sentry = sc.card(A, Battlefield, SENTRY);
    sc.counters(sentry, CounterKind::LOYALTY, 4);
    let mut s = Script::new(sc.build());
    s.activate(SENTRY).pass_all();
    let foxes: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.st.object(id).is_token)
            .collect();
    assert_eq!(foxes.len(), 2);
    advance(&mut s, B, Step::Upkeep);
    advance(&mut s, A, Step::BeginningOfCombat);
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: foxes[0],
            defender: B,
        }
    });
    advance(&mut s, A, Step::CombatDamage);
    assert!(s.st.in_game(B));
    s.pass_all();
    assert!(!s.st.in_game(B));
    assert!(s.st.in_game(C));
    for bad in [
        walker.replace("TokenAmount$ 2", "TokenAmount$ 3"),
        walker.replace("white Fox", "red Fox"),
        walker.replace("combat damage to a player,", "damage to a player,"),
        walker.clone()
            + r#" Another effect grants "Whenever this creature deals damage, draw a card.""#,
    ] {
        let lib = card_db::forge::Library::build(
            &[("test".into(), bad)],
            &[("test_watching_fox".into(), FOX.into())],
            None,
        );
        assert!(
            lib.blocked
                .values()
                .any(|b| b.contains("oracle:says damage")),
            "{:?}",
            lib.blocked
        );
    }
}
