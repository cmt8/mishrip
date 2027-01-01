//! D-1215. See docs/rules-notes/d1215-private-creature.md.
mod knowledge;
use card_model::{CardDefId, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Dusk Lens";
const OWL: &str = "Test Silver Owl";
const LENS: &str = "Name:Test Dusk Lens\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ CastWithFlash | ValidCard$ Creature | ValidSA$ Spell | Caster$ You | Description$ Text.\n\
 A:AB$ Dig | Cost$ T | Defined$ You | DigNum$ 3 | DestinationZone$ Exile | WithMayLook$ True | ExileFaceDown$ True | RememberChanged$ True | SubAbility$ Permit | SpellDescription$ Text.\n\
 SVar:Permit:DB$ Effect | RememberObjects$ Remembered | Duration$ Permanent | ForgetOnMoved$ Exile | StaticAbilities$ Use | SubAbility$ Forget\n\
 SVar:Use:Mode$ Continuous | Affected$ Creature.IsRemembered | MayPlay$ True | AffectedZone$ Exile | Secondary$ Text.\n\
 SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const CARD: &str = "Name:Test Silver Owl\nManaCost:W\nTypes:Creature Bird\nPT:1/2\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Sky Lake\nManaCost:no cost\nTypes:Land\nOracle:";
const OTHER: &str = "Name:Test Tin Scope\nManaCost:0\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Tin Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/1\nOracle:";
const REMOVE: &str = "Name:Test Break Lens\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact\nOracle:Destroy target artifact.";
const LIFE: &str = "Name:Test Dewdrop\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:You gain 1 life.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[LENS, CARD, OTHER, REMOVE, LIFE], &[]),
        1215,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 8);
    sc.card(A, Battlefield, NAME);
    sc
}
fn exile(s: &mut Script, id: ObjectId) {
    if s.kind() == ChoiceKind::Priority {
        assert!(!s.st.objects.contains_key(&id));
        assert_eq!(s.st.zones.exile.len(), 1);
        return;
    }
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    s.pick("exile one", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn cr_401_4_and_406_3_the_card_and_the_bottom_order_are_private() {
    let mut sc = scene();
    let base = sc.card(A, Library, "Swamp");
    let cards = sc.cards(A, Library, &[OWL, "Test Dewdrop", "Mountain"]);
    let start = sc.build();
    let mut previous = None;
    for id in cards.iter().copied() {
        let mut orders = Vec::new();
        for order in [vec![0, 1], vec![1, 0]] {
            let mut s = Script::new(start.clone());
            let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
            assert!(
                text.contains("bottom in any order") && text.contains("if it's a creature spell"),
                "{text}"
            );
            s.activate(NAME).pass_all();
            assert_eq!(s.options().len(), 3);
            assert_eq!(player_view(&s.st, A).revealed.len(), 3);
            assert!(player_view(&s.st, B).revealed.is_empty());
            exile(&mut s, id);
            assert_eq!(s.kind(), ChoiceKind::OrderBottom);
            assert!(player_view(&s.st, A).exile[0].underneath.is_some());
            assert!(player_view(&s.st, B).exile[0].underneath.is_none());
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.respond(Response::Order(order));
            let lib = &s.st.zones.libraries[A.index()];
            assert_eq!(lib.len(), 3);
            assert_eq!(lib[2], base);
            orders.push(lib.clone());
            assert!(player_view(&s.st, A).exile[0].underneath.is_some());
            assert_eq!(
                s.count(|e| matches!(e, Event::Shuffled { .. } | Event::Revealed { .. })),
                0
            );
            let mut observations = Vec::new();
            for seat in [Seat::Player(B), Seat::Spectator] {
                let mut stream = EventView::new(&start, seat);
                let mut model = knowledge::Model::new(&start, seat);
                let mut log = Vec::new();
                for event in &s.events {
                    let sent = stream.redact(std::slice::from_ref(event));
                    model.check(event, &sent);
                    log.extend(sent);
                }
                let view = seat_view(&s.st, seat);
                model.check_view(&s.st, &view);
                assert_eq!(view.exile[0].card, CardDefId::FORETOLD);
                assert!(view.exile[0].underneath.is_none());
                observations.push((view, log));
            }
            if let Some(prior) = &previous {
                assert_eq!(prior, &observations);
            }
            previous = Some(observations);
        }
        assert_ne!(orders[0], orders[1]);
    }
}

#[test]
fn cr_601_3e_only_a_creature_spell_face_and_only_at_normal_cost() {
    for (name, ok) in [
        (OWL, false),
        ("Test Dewdrop", false),
        ("Mountain", false),
        ("Test Tin Scope", true),
    ] {
        let mut sc = scene();
        let card = sc.card(A, Library, name);
        let mut s = Script::new(sc.build());
        s.activate(NAME).pass_all();
        exile(&mut s, card);
        let result = s.st.zones.exile[0];
        assert!(
            !s.options()
                .contains(&OptionDesc::CastSpell { card: result })
        );
        assert!(!s.has(|_, o| matches!(
            o,
            OptionDesc::PlayLand { .. } | OptionDesc::PlayLandFace { .. }
        )));
        assert_eq!(
            s.has(|_, o| *o
                == OptionDesc::CastFace {
                    card: result,
                    face: 1
                }),
            ok
        );
        if ok {
            s.pick("creature face", |_, o| {
                *o == OptionDesc::CastFace {
                    card: result,
                    face: 1,
                }
            })
            .pass_all();
            assert!(s.st.zones.exile.is_empty());
        }
    }
}

#[test]
fn cr_611_2a_a_lasting_grant_survives_the_loss_of_flash() {
    let mut sc = scene();
    let card = sc.card(A, Library, OWL);
    sc.cards(A, Hand, &["Test Break Lens", "Test Dewdrop"]);
    sc.card(A, Battlefield, "Plains");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pass_all();
    exile(&mut s, card);
    let cast = OptionDesc::CastSpell {
        card: s.st.zones.exile[0],
    };
    assert!(
        s.options().contains(&cast),
        "before removal {:?}",
        s.options()
    );
    s.cast("Test Break Lens").target(NAME);
    assert!(s.options().contains(&cast), "in response {:?}", s.options());
    s.pass_all().cast("Test Dewdrop");
    assert!(!s.options().contains(&cast));
    s.pass_all()
        .pick("private creature", |_, o| o == &cast)
        .pay()
        .pass_all();
    assert!(s.find(A, Battlefield, OWL).is_some());
    assert!(s.st.zones.exile.is_empty());
}

#[test]
fn reject_different_permissions_and_orders() {
    for bad in [
        LENS.replace("WithMayLook$ True", "WithMayLook$ False"),
        LENS.replace("DigNum$ 3", "DigNum$ 3 | RestRandomOrder$ True"),
        LENS.replace("Defined$ You", "Defined$ Opponent"),
        LENS.replace("Creature.IsRemembered", "Creature.IsRemembered+Green"),
        LENS.replace("MayPlay$ True", "MayPlay$ True | MayPlayIgnoreType$ True"),
        LENS.replace("Duration$ Permanent", "Duration$ UntilHostLeavesPlay"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cr_606_4_the_grant_survives_its_last_loyalty_cost() {
    let walker = LENS
        .replace(
            "Types:Artifact",
            "Types:Legendary Planeswalker Jace\nLoyalty:2",
        )
        .replace(
            "Cost$ T",
            "Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True",
        );
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&walker, CARD], &[]),
        1215,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 8);
    sc.card(A, Library, OWL);
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &["Plains", "Plains"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all().activate(NAME).pay();
    assert!(s.find(A, Battlefield, NAME).is_none());
    s.pass_all();
    let card = s.st.zones.exile[0];
    s.pick("creature", |_, o| *o == OptionDesc::CastSpell { card })
        .pay()
        .pass_all();
    assert!(s.find(A, Battlefield, OWL).is_some());
}
