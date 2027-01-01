//! D-1844. The damage event fixes an individual mana-value cap.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HIT: &str = "Name:Test Mist Courier\nManaCost:2\nTypes:Creature Bird\nPT:3/2\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Top | TriggerDescription$ Text.\n\
 SVar:Top:DB$ Dig | Defined$ TriggeredTarget | DigNum$ Limit | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Borrow\n\
 SVar:Borrow:DB$ Play | Valid$ Card.nonLand+IsRemembered+cmcLELimit | ValidSA$ Spell | ValidZone$ Exile | WithoutManaCost$ True | Amount$ All | Controller$ You | Optional$ True | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:Limit:TriggerCount$DamageAmount\nOracle:Text.";
const LOW: &str = "Name:Test Bronze Key\nManaCost:2\nTypes:Artifact\nOracle:";
const EXACT: &str = "Name:Test Silver Key\nManaCost:3\nTypes:Artifact\nOracle:";
const HIGH: &str = "Name:Test Gold Key\nManaCost:4\nTypes:Artifact\nOracle:";
const MODAL: &str = "Name:Test Great Bell\nManaCost:5\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Small Bell\nManaCost:1\nTypes:Artifact\nOracle:";
const LIFT: &str = "Name:Test Mist Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn hit(cards: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HIT, LOW, EXACT, HIGH, MODAL, LIFT], &[]),
        1844,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let attacker = sc.card(A, Battlefield, "Test Mist Courier");
    sc.card(A, Hand, "Test Mist Lift");
    sc.card(C, Exile, "Test Silver Key");
    sc.cards(C, Library, cards);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("any number of spells") && text.contains("damage dealt"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: C,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all().pass_all();
    assert_eq!(s.st.player(C).life, 37);
    s.cast("Test Mist Lift")
        .target_object(attacker)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.list(Library, B).len(), 8);
    assert_eq!(s.st.zones.list(Library, C).len(), 8);
    s
}
#[test]
fn the_price_cap_is_per_spell_and_only_cards_from_this_damage_event_count() {
    let mut s = hit(&["Test Bronze Key", "Test Silver Key", "Test Gold Key"]);
    assert_eq!(s.who(), A);
    assert!(player_view(&s.st, C).decision.is_none());
    assert_eq!(s.options().len(), 2);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        for name in ["Test Silver Key", "Test Bronze Key"] {
            assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }));
            g.pick(
                name,
                |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
            )
            .pay();
        }
        assert_eq!(g.st.stack.len(), 2);
        assert_eq!(g.st.zones.exile.len(), 2);
        g.pass_all().pass_all();
        for name in ["Test Silver Key", "Test Bronze Key"] {
            let id = g.find(C, Battlefield, name).unwrap();
            assert_eq!(g.st.object(id).controller, A);
        }
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn check_the_proposed_face_and_allow_declining_every_spell() {
    for accept in [true, false] {
        let mut s = hit(&["Test Great Bell", "Forest", "Test Gold Key"]);
        assert!(matches!(
            s.options(),
            [OptionDesc::CastFace { face: 1, .. }]
        ));
        if accept {
            s.respond(Response::Pick(vec![0])).pay().pass_all();
            let id = s.find(C, Battlefield, "Test Small Bell").unwrap();
            assert_eq!(s.st.object(id).controller, A);
        } else {
            s.respond(Response::Pick(Vec::new()));
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.zones.exile.len(), 4);
        }
    }
}
#[test]
fn mismatched_damage_or_free_cast_parameters_are_not_ignored() {
    for bad in [
        HIT.replace("cmcLELimit", "cmcLTLimit"),
        HIT.replace("DigNum$ Limit", "DigNum$ 2"),
        HIT.replace("Defined$ TriggeredTarget", "Defined$ You"),
        HIT.replace("ValidZone$ Exile", "ValidZone$ Graveyard"),
        HIT.replace("Optional$ True", "Optional$ False"),
        HIT.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
