//! D-550. See docs/rules-notes/d550-sacrificed-permanent.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HAWK: &str = "Test Foil Hawk";
const THIEF:&str="Name:Test Magpie
ManaCost:3
Types:Creature Bird
PT:2/2
T:Mode$ Sacrificed | ValidCard$ Permanent.!token+OppCtrl | Execute$ Take | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Take:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | Defined$ TriggeredCard
Oracle:Whenever an opponent sacrifices a nontoken permanent, put that card onto the battlefield under your control.";
const OFFER: &str = "Name:Test Foil Hawk\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nA:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Sacrifice this creature: You gain 1 life.";
const GATE:&str="Name:Test Empty Gate
ManaCost:1
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Exile | Description$ Text.
SVar:Exile:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.";
const REMOVE: &str = "Name:Test Banish\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Exile target creature card from a graveyard.";
const MAKE: &str = "Name:Test Call\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_tern | SpellDescription$ Text.\nOracle:Text.";
const TERN: &str = "Name:Test Tern\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nA:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CLOAK: &str = "Name:Test Magpie Cloak\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nA:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Enchant creature\\nSacrifice this Aura: You gain 1 life.";
const SHADE: &str =
    "Name:Test Veiled Kite\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nK:Shroud\nOracle:Shroud";
fn setup(pay: bool) -> Scenario {
    let theft = if pay {
        THIEF.replace("Types:Creature Bird\nPT:2/2\nT:Mode$", "Types:Artifact Equipment\nK:Equip:2\nS:Mode$ Continuous | AddTrigger$ Steal | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Annihilator:1 | Description$ Text.\nSVar:Steal:Mode$")
            .replace("Oracle:Whenever","Oracle:Equipped creature has annihilator 1 and \"Whenever")
            .replace("under your control.","under your control unless that player pays 3 life.\"")
            .replace("Defined$ TriggeredCard","Defined$ TriggeredCard | UnlessCost$ PayLife<3> | UnlessPayer$ TriggeredCardController")
    } else {
        THIEF.into()
    };
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[&theft, OFFER, GATE, REMOVE, MAKE, CLOAK, SHADE],
            &[("test_tern", TERN)],
        ),
        550,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(B, Step::PrecombatMain);
    let source = sc.card(A, Battlefield, "Test Magpie");
    if pay {
        let holder = sc.card(A, Battlefield, "Test Veiled Kite");
        sc.attach(source, holder);
    }
    sc
}
#[test]
fn cr_400_7e_cost_returns_the_card_from_its_first_public_destination() {
    for exile in [true, false] {
        let mut sc = setup(false);
        let before = sc.card(B, Battlefield, HAWK);
        if exile {
            sc.card(B, Battlefield, "Test Empty Gate");
        }
        let mut s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(A, Battlefield, "Test Magpie").unwrap())).join(" ");
        assert!(text.contains("under your control"), "{text}");
        s.activate(HAWK).pay();
        assert_eq!(s.st.stack.len(), 2);
        assert!(!s.st.objects.contains_key(&before));
        assert!(
            s.find(B, if exile { Exile } else { Graveyard }, HAWK)
                .is_some()
        );
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pass_all();
            let id = g.find(B, Battlefield, HAWK).unwrap();
            assert_eq!(chars(&g.st, id).controller, A);
            assert_eq!(g.st.player(B).life, 40);
            g.pass_all();
            assert_eq!(g.st.player(B).life, 41);
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn cr_400_7_moving_the_card_in_response_breaks_the_link() {
    let mut sc = setup(false);
    sc.card(B, Battlefield, HAWK);
    sc.card(B, Hand, "Test Banish");
    let mut s = Script::new(sc.build());
    s.activate(HAWK)
        .pay()
        .cast("Test Banish")
        .target(HAWK)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(B, Exile, HAWK).is_some());
}
#[test]
fn cr_603_10a_the_sacrificing_opponent_can_pay_life() {
    for pay in [true, false] {
        let mut sc = setup(true);
        sc.card(B, Battlefield, HAWK);
        let mut s = Script::new(sc.build());
        s.activate(HAWK).pay().pass_all();
        assert_eq!((s.who(), s.kind()), (B, ChoiceKind::PayUnlessCost));
        let choice = if pay {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        };
        s.pick("pay life", |_, o| *o == choice);
        assert_eq!(s.st.player(B).life, if pay { 37 } else { 40 });
        assert!(
            s.find(B, if pay { Graveyard } else { Battlefield }, HAWK)
                .is_some()
        );
    }
}
#[test]
fn cr_603_10a_ignores_tokens_and_your_own_sacrifices() {
    let mut sc = setup(false);
    sc.card(B, Hand, "Test Call");
    sc.card(A, Battlefield, HAWK);
    let mut s = Script::new(sc.build());
    s.cast("Test Call")
        .pay()
        .pass_all()
        .activate("Test Tern")
        .pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass().activate(HAWK).pay();
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn cr_303_4f_the_new_controller_chooses_a_legal_host_without_targeting() {
    let mut sc = setup(false);
    let cloak = sc.card(B, Battlefield, "Test Magpie Cloak");
    let original = sc.card(B, Battlefield, HAWK);
    let shade = sc.card(A, Battlefield, "Test Veiled Kite");
    sc.attach(cloak, original);
    let mut s = Script::new(sc.build());
    s.activate("Test Magpie Cloak").pay().pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::AuraHost));
    s.pick("shrouded host", |_, o| {
        *o == OptionDesc::Card { card: shade }
    });
    let id = s.find(B, Battlefield, "Test Magpie Cloak").unwrap();
    assert_eq!(s.st.object(id).attached_to, Some(shade));
    assert_eq!(chars(&s.st, id).controller, A);
}
#[test]
fn other_origins_or_triggered_objects_remain_blocked() {
    for bad in [
        THIEF.replace("Origin$ Graveyard", "Origin$ Hand"),
        THIEF.replace("Defined$ TriggeredCard", "Defined$ TriggeredCardLKICopy"),
        THIEF.replace("Mode$ Sacrificed", "Mode$ Attacks"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
