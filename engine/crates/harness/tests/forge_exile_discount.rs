//! D-872. CR 107.3, 118.8 and 601.2. Invented scripts only.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view, step,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const VEIL: &str = "Name:Test Crimson Veil\nManaCost:X R\nTypes:Instant\n\
    A:SP$ Phases | Announce$ Exiled | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ X\n\
    S:Mode$ RaiseCost | Type$ Spell | EffectZone$ All | ValidCard$ Card.Self | Cost$ ExileFromHand<P/Card.Red/offering>\n\
    S:Mode$ ReduceCost | Type$ Spell | EffectZone$ All | ValidCard$ Card.Self | Relative$ True | Secondary$ True | Amount$ Cut\n\
    SVar:X:Count$xPaid\nSVar:P:SVar$Exiled\nSVar:Cut:SVar$P/Times.3\nSVar:Exiled:Number$0\nOracle:Text.";
const RED: &str = "Name:Test Summer Imp\nManaCost:R\nTypes:Creature Imp\nPT:2/1\nOracle:";
const OTHER: &str = "Name:Test Cloud Imp\nManaCost:U\nTypes:Creature Imp\nPT:1/2\nOracle:";
const TAX: &str = "Name:Test Tollgate\nManaCost:2\nTypes:Artifact\n\
    S:Mode$ RaiseCost | Activator$ Opponent | Type$ Spell | Amount$ 1\nOracle:Text.";

fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, RED, OTHER, TAX], &[]),
        872,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Crimson Veil");
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc
}

fn offer(s: &mut Script, n: u32) {
    assert_eq!(s.kind(), ChoiceKind::ChooseAdditionalCost);
    s.pick("additional price", |_, o| match o {
        OptionDesc::Decline => n == 0,
        OptionDesc::PayCost { cost } => cost.exile_from_hand.as_ref().is_some_and(|p| p.count == n),
        _ => false,
    });
}

fn rejected(s: &mut Script, r: Response) {
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, r).is_err());
    assert_eq!(hash, s.st.state_hash());
}

#[test]
fn counts_precede_x_then_choose_the_cards_when_paying_and_restore() {
    let mut sc = scene(VEIL);
    sc.card(A, Battlefield, "Mountain");
    sc.cards(
        A,
        Hand,
        &["Test Summer Imp", "Test Summer Imp", "Test Cloud Imp"],
    );
    let bodies = sc.cards(
        B,
        Battlefield,
        &["Test Summer Imp", "Test Cloud Imp", "Test Summer Imp"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Crimson Veil");
    assert_eq!(s.options().len(), 3);
    let text = harness::text::option_line(&player_view(&s.st, A), &s.options()[2]);
    assert!(text.contains("two red cards"), "{text}");
    rejected(&mut s, Response::Pick(vec![3]));
    offer(&mut s, 1);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
    rejected(&mut s, Response::Number(4));
    s.x(2);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    rejected(&mut s, Response::Pick(vec![0, 0]));
    s.respond(Response::Pick(vec![0, 2])).pay();
    assert_eq!(s.kind(), ChoiceKind::ExileFromHand);
    assert_eq!(s.options().len(), 2);
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Summer Imp"))
    );
    assert!(s.st.zones.exile.is_empty());
    let mut other = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut other] {
        g.respond(Response::Pick(vec![1]));
        assert_eq!(g.st.stack[0].x, 2);
        assert_eq!(g.st.zones.exile.len(), 1);
        assert!(g.find(A, Hand, "Test Cloud Imp").is_some());
        g.pass_all();
        for (i, id) in bodies.iter().enumerate() {
            assert_eq!(
                g.st.object(*id).zone,
                if i == 1 { Battlefield } else { PhasedOut }
            );
        }
    }
    assert_eq!(s.st.state_hash(), other.st.state_hash());
    assert_eq!(&s.events[mark..], other.events);
}

#[test]
fn a_tax_can_require_exiles_and_x_still_does_not_count_them() {
    let mut sc = scene(VEIL);
    sc.card(B, Battlefield, "Test Tollgate");
    sc.card(A, Battlefield, "Mountain");
    sc.cards(A, Hand, &["Test Summer Imp", "Test Summer Imp"]);
    sc.card(B, Battlefield, "Test Cloud Imp");
    let mut s = Script::new(sc.build());
    s.cast("Test Crimson Veil");
    assert!(!s.has(|_, o| *o == OptionDesc::Decline));
    assert_eq!(s.options().len(), 2);
    offer(&mut s, 2);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 5 });
    s.x(0).pay();
    assert_eq!(s.kind(), ChoiceKind::ExileFromHand);
    rejected(&mut s, Response::Pick(vec![0, 0]));
    s.respond(Response::Pick(vec![0, 1])).pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.st.zones.phased_out.is_empty());
}

#[test]
fn declining_is_independent_of_having_eligible_cards() {
    for more in ["Test Summer Imp", "Test Cloud Imp"] {
        let mut sc = scene(VEIL);
        sc.cards(A, Battlefield, &["Mountain", "Island"]);
        sc.card(A, Hand, more);
        let mut s = Script::new(sc.build());
        s.cast("Test Crimson Veil");
        assert_eq!(
            s.options().len(),
            if more == "Test Summer Imp" { 2 } else { 1 }
        );
        offer(&mut s, 0);
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
        s.x(0).pay().pass_all();
        assert_eq!(s.st.zones.list(Hand, A).len(), 1);
        assert_eq!(
            s.count(|e| matches!(e, Event::AdditionalCostChosen { .. })),
            0
        );
    }
}

#[test]
fn no_amount_can_replace_the_colored_symbol_or_reuse_the_spell_itself() {
    let mut sc = scene(VEIL);
    sc.card(A, Battlefield, "Island");
    sc.cards(A, Hand, &["Test Summer Imp", "Test Summer Imp"]);
    assert!(!Script::new(sc.build()).can_cast("Test Crimson Veil"));
    let mut sc = scene(VEIL);
    sc.card(A, Battlefield, "Mountain");
    sc.card(B, Battlefield, "Test Tollgate");
    assert!(!Script::new(sc.build()).can_cast("Test Crimson Veil"));
}

#[test]
fn a_different_spell_keeps_its_own_x_and_requires_a_legal_target() {
    let spell = VEIL
        .replace("Phases", "DealDamage")
        .replace("TargetMin$ 0 | TargetMax$ X", "NumDmg$ X")
        .replace("Times.3", "Times.2");
    let mut sc = scene(&spell);
    sc.card(A, Battlefield, "Mountain");
    sc.card(A, Hand, "Test Summer Imp");
    assert!(!Script::new(sc.build()).can_cast("Test Crimson Veil"));
    let mut sc = scene(&spell);
    sc.card(A, Battlefield, "Mountain");
    sc.card(A, Hand, "Test Summer Imp");
    let target = sc.card(B, Battlefield, "Test Cloud Imp");
    let mut s = Script::new(sc.build());
    s.cast("Test Crimson Veil");
    offer(&mut s, 1);
    s.x(1)
        .target_object(target)
        .pay()
        .respond(Response::Pick(vec![0]))
        .pass_all();
    assert_eq!(s.st.object(target).damage_marked, 1);
}

#[test]
fn generated_text_and_unpaired_or_malformed_static_lines() {
    let cat = forge_test_catalog(&[VEIL], &[]);
    let text =
        card_model::describe::rules_text(cat.get(cat.find("Test Crimson Veil").unwrap())).join(" ");
    assert!(
        text.contains("any number of red cards")
            && text.contains("{3} less")
            && text.contains("X target creatures"),
        "{text}"
    );
    for invalid in [
        VEIL.replace("Announce$ Exiled", "Announce$ Another"),
        VEIL.replace("SVar$P/Times.3", "SVar$X/Times.3"),
        VEIL.replace("Times.3", "Times.0"),
        VEIL.replace("Relative$ True", "Relative$ False"),
        VEIL.replace("Card.Red", "Card.Red+Creature"),
        VEIL.replace("offering>", "offering> PayLife<3>"),
        VEIL.replace("Number$0", "Number$2"),
        VEIL.replace("EffectZone$ All", "EffectZone$ Battlefield"),
        VEIL.replace("TargetMax$ X", "TargetMax$ Exiled"),
        VEIL.replace("Types:Instant", "Types:Instant\nK:Kicker:R"),
        VEIL.replace("Secondary$ True", "Secondary$ True | Condition$ PlayerTurn"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}

#[test]
fn the_only_source_of_red_cannot_also_pay_the_announced_exiles() {
    const SPIRIT: &str = "Name:Test Ember Mist\nManaCost:R\nTypes:Creature Spirit\nPT:1/1\n\
        A:AB$ Mana | Cost$ ExileFromHand<1/CARDNAME> | Produced$ R | ActivationZone$ Hand\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[VEIL, RED, SPIRIT, TAX], &[]),
        872,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &["Test Crimson Veil", "Test Ember Mist", "Test Summer Imp"],
    );
    sc.card(B, Battlefield, "Test Tollgate");
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Crimson Veil");
    assert_eq!(s.options().len(), 1);
    offer(&mut s, 1);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    s.x(0).pay();
    assert_eq!(s.kind(), ChoiceKind::ExileFromHand);
    assert!(matches!(s.options(), [OptionDesc::Card{card}] if s.name(*card)=="Test Summer Imp"));
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
}
