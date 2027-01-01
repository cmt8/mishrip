//! D-1789. Discard an independent card to cast a spell during resolution.
use card_model::{OptionalCostKind::Kicker, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, step, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SCOUT:&str="Name:Test Diving Kite
ManaCost:1 U
Types:Creature Bird
PT:2/1
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Dive | TriggerDescription$ Text.
SVar:Dive:DB$ DigUntil | Valid$ Card.nonLand | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | SubAbility$ Perch
SVar:Perch:DB$ Play | Defined$ Remembered | ValidSA$ Spell | PlayCost$ Discard<1/Card> | Optional$ True | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const SPELL: &str = "Name:Test Dawn Flight\nManaCost:7 W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 6 | SpellDescription$ Text.\nOracle:Text.";
const TWIN: &str = "Name:Test Dawn Flight\nManaCost:5\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Dusk Flight\nManaCost:4 W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const TAX: &str = "Name:Test Sky Toll\nManaCost:3\nTypes:Artifact\nS:Mode$ RaiseCost | Activator$ Opponent | Type$ Spell | Amount$ 1\nOracle:Text.";
const NAME: &str = "Test Dawn Flight";
fn start(spell: &str, hand: &[&str], tax: bool, mana: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SCOUT, spell, TAX], &[]),
        1789,
    );
    sc.turn(A, Step::BeginningOfCombat);
    let id = sc.card(A, Battlefield, "Test Diving Kite");
    if tax {
        sc.card(B, Battlefield, "Test Sky Toll");
    }
    if mana {
        sc.card(A, Battlefield, "Island");
    }
    sc.cards(A, Hand, hand);
    sc.card(B, Hand, "Mountain");
    sc.cards(A, Library, &["Plains", NAME, "Forest"]);
    sc.library(B, "Forest", 8);
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(id))
            .join(" ")
            .contains("by discarding a card")
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    for _ in 0..16 {
        if !s.st.stack.is_empty() {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            _ => panic!("{:?}", s.decision()),
        };
    }
    assert_eq!(s.st.player(B).life, 38);
    s.pass_all();
    assert_eq!(s.st.zones.libraries[0].len(), 1);
    assert!(s.find(A, Exile, "Forest").is_some());
    assert!(s.find(A, Exile, NAME).is_some());
    s
}
#[test]
fn immediate_sorcery_discard_is_paid_after_announcement_and_resumes() {
    let mut s = start(SPELL, &["Swamp", "Forest"], false, false);
    assert_eq!(s.kind(), ChoiceKind::CastForDiscard);
    assert!(matches!(s.options(), [OptionDesc::Card { .. }]));
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resumed] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.kind(), ChoiceKind::Discard);
        assert_eq!(g.options().len(), 2);
        assert_eq!(g.st.stack.len(), 2);
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let at = s.events.len();
    for g in [&mut s, &mut saved] {
        let swamp = g.find(A, Hand, "Swamp").unwrap();
        let hash = g.st.state_hash();
        assert!(step(&mut g.st, Response::Pick(vec![])).is_err());
        assert_eq!(g.st.state_hash(), hash);
        g.pick("discard", |_, o| *o == OptionDesc::Card { card: swamp });
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(
            g.count(|e| matches!(e, Event::CastWhileResolving { free: false, .. })),
            1
        );
        g.pass_all();
        assert_eq!(g.st.player(A).life, 46);
        assert!(g.find(A, Graveyard, NAME).is_some());
        assert!(g.find(A, Graveyard, "Swamp").is_some());
        assert!(g.find(A, Hand, "Forest").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[at..], saved.events);
}
#[test]
fn skipped_or_impossible_keeps_the_card_exiled_and_does_not_offer_another_price() {
    let spell=SPELL.replace("Oracle:", "S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | Description$ Text.\nOracle:");
    for hand in [&[][..], &["Forest"]] {
        let mut s = start(&spell, hand, false, false);
        if !hand.is_empty() {
            assert_eq!(s.kind(), ChoiceKind::CastForDiscard);
            assert!(matches!(s.options(), [OptionDesc::Card { .. }]));
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.exile.len(), 2);
        assert_eq!(s.st.zones.hands[0].len(), hand.len());
        assert!(!s.has(|_, o| matches!(
            o,
            OptionDesc::CastSpell { .. } | OptionDesc::CastWith { .. }
        )));
    }
}
#[test]
fn both_spell_faces_are_eligible_and_the_chosen_face_is_paid_for() {
    let mut s = start(TWIN, &["Swamp"], false, false);
    assert_eq!(s.options().len(), 2);
    s.cast_face("Test Dusk Flight");
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn an_additional_discard_requires_a_distinct_payment() {
    let spell = SPELL.replace("LifeAmount$ 6", "Cost$ 7 W Discard<1/Land> | LifeAmount$ 6");
    for hand in [&["Forest"][..], &["Forest", "Test Sky Toll"]] {
        let mut s = start(&spell, hand, false, false);
        if hand.len() == 1 {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            continue;
        }
        s.respond(Response::Pick(vec![0]));
        let spare = s.find(A, Hand, "Test Sky Toll").unwrap();
        assert_eq!(s.options(), [OptionDesc::Card { card: spare }]);
        s.respond(Response::Pick(vec![0]));
        assert_eq!(s.kind(), ChoiceKind::Discard);
        s.respond(Response::Pick(vec![0]))
            .keep_graveyard_order()
            .pass_all();
        assert_eq!(s.st.zones.hands[0].len(), 0);
        assert_eq!(s.st.player(A).life, 46);
    }
}
#[test]
fn x_in_mana_cost_is_zero_but_increases_still_apply() {
    let spell = SPELL
        .replace("7 W", "X W")
        .replace("LifeAmount$ 6", "LifeAmount$ X")
        .replace("Oracle:", "SVar:X:Count$xPaid\nOracle:");
    let denied = start(&spell, &["Island"], true, false);
    assert_eq!(denied.kind(), ChoiceKind::Priority);
    let mut s = start(&spell, &["Island"], true, true);
    s.respond(Response::Pick(vec![0])).pay();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(
        s.st.object(s.find(A, Battlefield, "Island").unwrap())
            .tapped
    );
}
#[test]
fn kicker_can_be_paid_on_top() {
    let spell = SPELL
        .replace("A:SP", "K:Kicker:1\nA:SP")
        .replace("LifeAmount$ 6", "LifeAmount$ More")
        .replace("Oracle:", "SVar:More:Count$Kicked.7.1\nOracle:");
    let mut s = start(&spell, &["Island"], false, true);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Kicker));
    s.pick("kicker", |_, o| matches!(o, OptionDesc::PayCost { .. }))
        .pay();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.player(A).life, 47);
}
#[test]
fn other_costs_and_unchecked_remainders_stay_blocked() {
    for bad in [
        SCOUT.replace("Discard<1/Card>", "Discard<2/Card>"),
        SCOUT.replace("Optional$ True", "Optional$ False"),
        SCOUT.replace("ValidSA$ Spell", "ValidSA$ Spell.Instant"),
        SCOUT.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SCOUT.replace(
            "RevealedDestination$ Exile",
            "RevealedDestination$ Graveyard",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
