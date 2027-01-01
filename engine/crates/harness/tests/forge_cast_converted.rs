//! D-1387. See docs/rules-notes/d1387-cast-converted.md.
use card_model::{CardType, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRONT: &str = "Test Hill Courier";
const BACK: &str = "Test Kite Wagon";
const FACES: &str = "Name:Test Hill Courier\nManaCost:4 U\nTypes:Legendary Artifact Creature Scout\nPT:1/5\n\
K:More Than Meets the Eye:1 U\nAlternateMode:DoubleFaced\nOracle:More Than Meets the Eye {1}{U}\n\n\
ALTERNATE\n\nName:Test Kite Wagon\nManaCost:no cost\nColors:blue\nTypes:Legendary Artifact Vehicle\nPT:3/2\nK:Living metal\nK:Haste\nOracle:Living metal\\nHaste";
const GATE: &str = "Name:Test Forgotten Door\nManaCost:2\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Creature.YouOwn+nonLand | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | MayPlayText$ Creature | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Artifact.YouOwn+nonLand | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | MayPlayText$ Artifact | EffectZone$ Battlefield | AffectedZone$ Graveyard\nOracle:Text.";
const FREE: &str = "Name:Test Clear Skies\nManaCost:0\nTypes:Instant\n\
A:SP$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell | ValidZone$ Hand | WithoutManaCost$ True | Amount$ All | Controller$ You | Optional$ True | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Gate Breeze\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FACES, GATE, FREE, RETURN], &[]),
        1387,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &vec!["Island"; n]);
    sc
}
fn advance(s: &mut Script, p: PlayerId) {
    for _ in 0..30 {
        if s.st.turn.active == p && s.st.turn.step == Step::Upkeep {
            return;
        }
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(engine_core::Response::Pick(vec![]));
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            s.pass_all();
        }
    }
    panic!("missing upkeep");
}

#[test]
fn back_face_spell_is_an_artifact_and_living_metal_tracks_the_turn() {
    let mut sc = scene(2);
    let card = sc.card(A, Hand, FRONT);
    sc.card(A, Hand, "Test Gate Breeze");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(text.contains("More Than Meets the Eye {1}{U}"), "{text}");
    assert!(!s.can_cast(FRONT) && s.can_cast_with(BACK));
    s.cast_with(BACK).pay();
    let spell = s.st.stack[0].id;
    let c = chars(&s.st, spell);
    assert_eq!(c.name, BACK);
    assert_eq!(c.mana_value(), 5);
    assert!(c.mana_cost.is_none() && c.is(CardType::Artifact) && !c.is(CardType::Creature));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let id = g.find(A, Battlefield, BACK).unwrap();
        assert_eq!(g.st.object(id).transforms, 0);
        let c = chars(&g.st, id);
        assert!(c.is(CardType::Creature) && c.has_subtype("Vehicle") && c.has(Keyword::Haste));
        assert_eq!((c.power, c.toughness), (Some(3), Some(2)));
        advance(g, B);
        assert!(!chars(&g.st, id).is(CardType::Creature));
        advance(g, A);
        assert!(chars(&g.st, id).is(CardType::Creature));
        g.cast("Test Gate Breeze")
            .target_object(id)
            .pay()
            .pass_all();
        assert!(g.find(A, Hand, FRONT).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn require_a_zone_permission_and_match_the_spell_type_before_living_metal() {
    for grant in [false, true] {
        let mut sc = scene(5);
        if grant {
            sc.card(A, Battlefield, "Test Forgotten Door");
        }
        let card = sc.card(A, Graveyard, FRONT);
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast_with(BACK));
        let ways: Vec<_> = s
            .options()
            .iter()
            .filter_map(|o| match o {
                OptionDesc::GraveyardPlay {
                    card: id,
                    face: 1,
                    kind,
                    alt: Some(_),
                    ..
                } if *id == card => Some(*kind),
                _ => None,
            })
            .collect();
        if grant {
            assert_eq!(ways, [CardType::Artifact]);
            s.pick(
                "cast converted from graveyard",
                |_, o| matches!(o,OptionDesc::GraveyardPlay{card:id,face:1,..} if *id==card),
            )
            .pay()
            .pass_all();
            assert!(s.find(A, Battlefield, BACK).is_some());
        } else {
            assert!(ways.is_empty());
        }
    }
}
#[test]
fn commander_tax_applies_to_both_face_choices() {
    for n in [3, 4, 7] {
        let mut sc = scene(n);
        let card = sc.commander(A, Command, FRONT);
        let mut st = sc.build();
        let ci = st.object(card).card_instance;
        st.players[0].commander_casts.insert(ci, 1);
        let mut s = Script::new(st);
        assert_eq!(s.can_cast(FRONT), n >= 7);
        assert_eq!(s.can_cast_with(BACK), n >= 4);
        if n == 4 {
            s.cast_with(BACK).pay().pass_all();
            let id = s.find(A, Battlefield, BACK).unwrap();
            assert!(s.st.is_commander(id));
            assert_eq!(s.st.player(A).commander_casts[&ci], 2);
            assert!(
                s.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| s.name(id) == "Island")
                    .all(|&id| s.st.object(id).tapped)
            );
        }
    }
}
#[test]
fn free_cast_cannot_choose_the_nonmodal_back() {
    let mut sc = scene(6);
    let card = sc.card(A, Hand, FRONT);
    sc.card(A, Hand, "Test Clear Skies");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast(FRONT) && s.can_cast_with(BACK));
    s.cast("Test Clear Skies").pay().pass_all();
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o, OptionDesc::CastFace { .. } | OptionDesc::CastWith { .. }))
    );
    s.pick("free", |_, o| *o == OptionDesc::Card { card })
        .pay()
        .pass_all();
    assert!(s.find(A, Battlefield, FRONT).is_some());
}
#[test]
fn require_the_printed_price_and_supported_card_faces() {
    for bad in [
        FACES.replace("1 U\nAlternate", "2 U\nAlternate"),
        FACES
            .replace("1 U\nAlternate", "X U\nAlternate")
            .replace("{1}", "{X}"),
        FACES.replace("DoubleFaced", "Modal"),
        FACES.replace("Artifact Vehicle", "Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn joint_attack_converts_even_after_the_companion_leaves_combat() {
    const SCOUT: &str =
        "Name:Test Wayfinder\nManaCost:1\nTypes:Artifact Creature Scout\nPT:1/1\nOracle:";
    let faces=FACES.replace("Oracle:Living metal", "T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | IsPresent$ Scout.attacking+Other | NoResolvingCheck$ True | Execute$ Learn | TriggerDescription$ Text.\n\
SVar:Learn:DB$ Draw | SubAbility$ Turn\nSVar:Turn:DB$ SetState | Mode$ Transform\nOracle:Living metal");
    for companion in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&faces, SCOUT, RETURN], &[]),
            13871,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.cards(A, Battlefield, &["Island", "Island"]);
        sc.cards(A, Hand, &[FRONT, "Test Gate Breeze"]);
        let scout = companion.then(|| sc.card(A, Battlefield, "Test Wayfinder"));
        let mut s = Script::new(sc.build());
        s.cast_with(BACK).pay().pass_all();
        let id = s.find(A, Battlefield, BACK).unwrap();
        s.pass_all().pass_all();
        for _ in 0..=usize::from(companion) {
            s.pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            });
        }
        assert_eq!(s.st.stack.len(), usize::from(companion));
        if let Some(scout) = scout {
            s.cast("Test Gate Breeze")
                .target_object(scout)
                .pay()
                .pass_all()
                .pass_all();
            assert_eq!(s.st.zones.hands[A.index()].len(), 2);
            assert_eq!(s.st.object(id).transforms, 1);
            assert_eq!(chars(&s.st, id).name, FRONT);
        } else {
            assert_eq!(chars(&s.st, id).name, BACK);
        }
    }
}
