//! D-915. CR 303.4f–g, 400.7f, 603.7. Invented scripts.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const AURA: &str = "Name:Test Winter Coil\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 2 | AddKeyword$ Deathtouch | AddToughness$ 1 | Goad$ True | Description$ Text.\n\
 T:Mode$ ChangesZone | ValidCard$ Card.EnchantedBy | Origin$ Battlefield | Destination$ Graveyard | Execute$ Wait | TriggerDescription$ Text.\n\
 SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End Of Turn | Execute$ Back | TriggerDescription$ Text.\n\
 SVar:Back:DB$ ChangeZone | Defined$ Self | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True\nOracle:Enchant creature\\nWhen enchanted creature dies, return Test Winter Coil to the battlefield at the beginning of the next end step.";
const NAME: &str = "Test Winter Coil";
const CRAB: &str = "Name:Test Winter Crab\nManaCost:2\nTypes:Creature Crab\nPT:1/4\nOracle:";
const BIRD: &str =
    "Name:Test Winter Bird\nManaCost:1\nTypes:Creature Bird\nPT:2/3\nK:Shroud\nOracle:Shroud";
const KILL: &str = "Name:Test Winter Mist\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Winter Sun\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[AURA, BIRD, CRAB, KILL, EXILE], &[]),
        915,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &["Test Winter Mist", "Test Winter Sun"]);
    let crab = sc.card(B, Battlefield, "Test Winter Crab");
    let aura = sc.card(A, Battlefield, NAME);
    sc.attach(aura, crab);
    (sc, crab, aura)
}
fn end(s: &mut Script) {
    for _ in 0..24 {
        match s.kind() {
            ChoiceKind::Priority if s.st.turn.step == Step::End => {
                assert_eq!(s.st.stack.len(), 1);
                return;
            }
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("missed next end step");
}
fn kill(sc: Scenario, crab: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Winter Mist").target_object(crab).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    s
}
#[test]
fn next_end_step_chooses_a_new_host_without_targeting_and_uses_the_trigger_controller() {
    for stolen in [false, true] {
        let (mut sc, crab, aura) = scene();
        let expected = if stolen { B } else { A };
        if stolen {
            sc.st.objects.get_mut(&aura).unwrap().controller = B;
        }
        let other = sc.card(A, Graveyard, NAME);
        let bird = sc.card(B, Battlefield, "Test Winter Bird");
        sc.card(A, Battlefield, "Test Winter Crab");
        let text = rules_text(sc.st.card_def(aura)).join(" ");
        assert!(
            text.contains("next end step") && text.contains("under your control"),
            "{text}"
        );
        let mut s = kill(sc, crab);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            end(g);
            assert_eq!(g.st.stack[0].controller, expected);
            g.pass_all();
            assert_eq!((g.kind(), g.who()), (ChoiceKind::AuraHost, expected));
            g.pick("shrouded host", |_, o| {
                *o == OptionDesc::Card { card: bird }
            });
            let returned = g.find(A, Battlefield, NAME).unwrap();
            assert_ne!(returned, aura);
            assert_eq!(chars(&g.st, returned).controller, expected);
            assert_eq!(g.st.object(returned).attached_to, Some(bird));
            assert_eq!(g.find(A, Graveyard, NAME), Some(other));
            let c = chars(&g.st, bird);
            assert_eq!((c.power, c.toughness), (Some(4), Some(4)));
            assert!(c.has(Keyword::Deathtouch));
            assert!(g.st.delayed.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn no_legal_host_or_departed_aura_means_no_return() {
    for exile in [false, true] {
        let (mut sc, crab, _) = scene();
        if exile {
            sc.card(B, Battlefield, "Test Winter Bird");
        }
        let mut s = kill(sc, crab);
        let grave = s.find(A, Graveyard, NAME).unwrap();
        end(&mut s);
        if exile {
            s.cast("Test Winter Sun").target_object(grave).pass_all();
        }
        s.pass_all();
        assert!(s.find(A, Battlefield, NAME).is_none());
        assert_eq!(s.find(A, Graveyard, NAME).is_none(), exile);
        assert!(s.st.delayed.is_empty());
    }
}
#[test]
fn delayed_return_needs_the_original_host_death_and_graveyard_link() {
    for bad in [
        AURA.replace("Defined$ Self", "Defined$ Self.YouOwn"),
        AURA.replace("GainControl$ True", "GainControl$ False"),
        AURA.replace("Card.EnchantedBy", "Creature"),
        AURA.replace("Phase$ End Of Turn", "Phase$ Upkeep"),
        AURA.replace(
            "to the battlefield at",
            "to the battlefield under its owner's control at",
        ),
        AURA.replace("GainControl$ True", "GainControl$ True | Tapped$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
