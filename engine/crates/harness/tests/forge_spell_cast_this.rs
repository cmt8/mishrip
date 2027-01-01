//! D-341. Invented games. See docs/rules-notes/d341-spell-cast-this.md.
use card_model::OptionalCostKind::Kicker;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Roving Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
const GROW: &str = "Name:Test Roving Fox\nManaCost:X U\nTypes:Creature Fox\nPT:2/2\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Reward | TriggerZones$ Stack | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ Half | SubAbility$ Bonus\n\
 SVar:Bonus:DB$ Draw | NumCards$ Half\nSVar:X:Count$xPaid\nSVar:Half:Count$xPaid/HalfDown\nOracle:Text.";
const EXILE: &str = "Name:Test Roving Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Banish | TriggerDescription$ Text.\n\
 SVar:Banish:DB$ ChangeZone | ValidTgts$ Artifact | TargetMin$ 2 | TargetMax$ 2 | Origin$ Battlefield | Destination$ Exile\nOracle:Text.";
const KICKED: &str = "Name:Test Roving Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nK:Kicker:U\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self+kicked | Execute$ Banish | TriggerDescription$ Text.\n\
 SVar:Banish:DB$ ChangeZone | ValidTgts$ Artifact | Origin$ Battlefield | Destination$ Exile\nOracle:Text.";
const STOP: &str = "Name:Test Detour\nManaCost:0\nTypes:Instant\n\
 A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Twin Fox\nManaCost:0\nTypes:Instant\n\
 A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const CHARM: &str = "Name:Test Fox Charm\nManaCost:0\nTypes:Artifact\nOracle:";

fn setup(fox: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[fox, STOP, ECHO, CHARM], &[]),
        341,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    for _ in 0..6 {
        sc.card(A, Battlefield, "Island");
    }
    sc.cards(A, Hand, &["Test Roving Fox", "Test Twin Fox"]);
    sc.card(B, Hand, "Test Detour");
    sc
}

#[test]
fn a_permanent_spell_triggers_on_cast_and_never_on_copy_or_entry() {
    let mut sc = setup(WATCH);
    sc.card(A, Battlefield, "Test Roving Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Roving Fox").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.cast("Test Twin Fox")
        .target("Test Roving Fox")
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 45);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Test Roving Fox")
            .count(),
        3
    );
}

#[test]
fn the_trigger_keeps_announced_x_even_after_a_counter_and_a_reload() {
    for x in [0, 3, 4] {
        let mut s = Script::new(setup(GROW).build());
        s.cast("Test Roving Fox").x(x).pay();
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(s.st.stack.last().unwrap().x, x);
        s.pass()
            .cast("Test Detour")
            .target("Test Roving Fox")
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let i = s.events.len();
        s.pass_all();
        saved.pass_all();
        assert_eq!(s.events[i..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(s.st.player(A).life, 40 + (x / 2) as i32);
        assert_eq!(s.st.zones.hands[A.index()].len(), 1 + (x / 2) as usize);
        assert!(s.find(A, Graveyard, "Test Roving Fox").is_some());
    }
}

#[test]
fn the_trigger_chooses_its_own_targets_or_is_removed_without_affecting_the_spell() {
    for enough in [true, false] {
        let mut sc = setup(EXILE);
        let one = sc.card(A, Battlefield, "Test Fox Charm");
        let two = enough.then(|| sc.card(B, Battlefield, "Test Fox Charm"));
        let mut s = Script::new(sc.build());
        s.cast("Test Roving Fox").pay();
        if let Some(two) = two {
            s.target_object(one).target_object(two);
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all();
            assert!(s.find(A, Exile, "Test Fox Charm").is_some());
            assert!(s.find(B, Exile, "Test Fox Charm").is_some());
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(s.find(A, Battlefield, "Test Roving Fox").is_some());
    }
}

#[test]
fn a_kicked_cast_requires_a_target_only_when_linked_cost_was_paid() {
    for paid in [false, true] {
        let mut sc = setup(KICKED);
        let target = sc.card(B, Battlefield, "Test Fox Charm");
        let mut s = Script::new(sc.build());
        s.cast("Test Roving Fox");
        assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Kicker));
        s.pick("kicker", |_, o| {
            if paid {
                matches!(o, OptionDesc::PayCost { .. })
            } else {
                *o == OptionDesc::Decline
            }
        })
        .pay();
        if paid {
            s.target_object(target).pass_all();
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.find(B, Exile, "Test Fox Charm").is_some(), paid);
    }
}

#[test]
fn actual_payment_survives_a_counter() {
    for (amount, life) in [("CastTotalManaSpent", 43), ("Converge", 41)] {
        let fox = WATCH.replace("ManaCost:0", "ManaCost:3").replace(
            "LifeAmount$ 5",
            &format!("LifeAmount$ X\nSVar:X:Count${amount}"),
        );
        let mut s = Script::new(setup(&fox).build());
        s.cast("Test Roving Fox")
            .pay()
            .pass()
            .cast("Test Detour")
            .target("Test Roving Fox")
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(A).life, life);
    }
}

#[test]
fn unrelated_cast_events_zones_and_unlinked_kickers_stay_blocked() {
    for bad in [
        WATCH.replace("SpellCast", "SpellCastOrCopy"),
        WATCH.replace(
            "GainLife | LifeAmount$ 5",
            "Animate | Defined$ Self | Power$ 2 | Toughness$ 2 | Duration$ Permanent",
        ),
        WATCH.replace("Card.Self", "Card.Self+kicked"),
        WATCH.replace("Card.Self", "Card.Self | TriggerZones$ Battlefield"),
        WATCH.replace("Card.Self", "Card.Self | ValidActivatingPlayer$ Opponent"),
        WATCH.replace("Card.Self", "Card.Self | ActivationLimit$ 1"),
        KICKED.replace("Self+kicked", "Self+kicked 1"),
        GROW.replace("Card.Self", "Creature")
            .replace("Zones$ Stack", "Zones$ Battlefield"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
