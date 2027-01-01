//! D-774. See docs/rules-notes/d774-owner-attacks.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LYNX: &str = "Name:Test Roaming Lynx\nManaCost:3\nTypes:Creature Cat\nPT:2/3\n\
S:Mode$ CantAttack | ValidCard$ Card.Self | Target$ Player.CardOwner | Description$ Text.\n\
S:Mode$ MustAttack | ValidCreature$ Card.Self | Secondary$ True | Description$ Text.\n\
S:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Player | TriggerZones$ Battlefield | Execute$ Take | TriggerDescription$ Text.\n\
SVar:Take:DB$ GainControl | Defined$ Self | NewController$ TriggeredPlayer | Untap$ True | SubAbility$ Grow\n\
SVar:Grow:DB$ PutCounter | Defined$ Self | Placer$ TriggeredPlayer | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Run\n\
SVar:Run:DB$ Pump | Defined$ Self | KW$ Haste\nOracle:Text.";
const EXTRA: &str = "Name:Test Moss Circle\nManaCost:1\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ You | ValidObject$ Creature.YouCtrl+inZoneBattlefield,Planeswalker.YouCtrl+inZoneBattlefield,You | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Plus.1\nOracle:Text.";
const WALKER: &str = "Name:Test Moss Sage\nManaCost:1 W W\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const OUT: &str = "Name:Test Moss Burn\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
fn start(extra: PlayerId, walker: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LYNX, EXTRA, WALKER, OUT], &[]),
        774,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::End);
    let lynx = sc.card(A, Battlefield, "Test Roaming Lynx");
    sc.tapped(lynx);
    sc.card(B, Hand, "Test Moss Burn");
    sc.card(extra, Battlefield, "Test Moss Circle");
    if walker {
        let walker = sc.card(A, Battlefield, "Test Moss Sage");
        sc.counters(walker, card_model::CounterKind::LOYALTY, 5);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(lynx)).join(" ");
    assert!(
        text.contains("can't attack its owner")
            && text.contains("that player puts a +1/+1 counter"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.stack[0].controller, A);
    (s, lynx)
}
#[test]
fn the_upkeep_player_gains_control_and_places_the_counter() {
    for extra in [A, B] {
        let (mut s, id) = start(extra, true);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(chars(&g.st, id).controller, B);
            assert_eq!(
                g.st.object(id).counters_of(CounterKind::PlusOne),
                if extra == B { 2 } else { 1 }
            );
            assert!(!g.st.object(id).tapped && chars(&g.st, id).has(Keyword::Haste));
            while g.kind() == ChoiceKind::Priority {
                g.pass_all();
            }
            assert_eq!(g.kind(), ChoiceKind::DeclareAttackers);
            assert!(!g.has(|_, o| matches!(o, OptionDesc::Attack { defender: A, .. })));
            assert!(g.has(|_, o| matches!(o, OptionDesc::AttackPlaneswalker { .. })));
            assert_eq!(
                player_view(&g.st, B)
                    .declaration_rules
                    .unwrap()
                    .rules
                    .best(&[]),
                Some(1)
            );
            g.pick("third player", |_, o| {
                matches!(o, OptionDesc::Attack { defender: C, .. })
            });
            for _ in 0..36 {
                if g.st.turn.active == C {
                    break;
                }
                g.pass_all();
            }
            assert_eq!(g.st.turn.active, C);
            assert_eq!(g.st.stack[0].controller, B);
            assert_eq!(chars(&g.st, id).controller, B);
            assert!(!chars(&g.st, id).has(Keyword::Haste));
            g.pass_all();
            assert_eq!(chars(&g.st, id).controller, C);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn removing_the_same_permanent_stops_all_follow_up_instructions() {
    let (mut s, id) = start(B, false);
    s.cast("Test Moss Burn")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(!s.st.still_there(id));
    let other = s.find(A, Graveyard, "Test Roaming Lynx").unwrap();
    assert_eq!(s.st.object(other).counters_of(CounterKind::PlusOne), 0);
}
#[test]
fn unknown_players_and_unrelated_attack_destinations_remain_blocked() {
    for text in [
        LYNX.replace("Player.CardOwner", "Player.CardController"),
        LYNX.replace("Placer$ TriggeredPlayer", "Placer$ Opponent"),
        LYNX.replace("CounterNum$ 1", "CounterNum$ X"),
        LYNX.replace(
            "NewController$ TriggeredPlayer",
            "NewController$ TriggeredActivator",
        ),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
