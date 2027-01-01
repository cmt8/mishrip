//! D-412. Invented scripts, see docs/rules-notes/d412-limited-graveyard-plays.md.
use card_model::CardType::{self, Artifact, Creature, Land};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GATE: &str = "Test Seasonal Gate";
const KEY: &str = "Test Key";
const GRANT: &str = "Name:Test Seasonal Gate\nManaCost:0\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Land.YouOwn | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | MayPlayText$ Land | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Creature.YouOwn+nonLand | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | MayPlayText$ Creature | EffectZone$ Battlefield | AffectedZone$ Graveyard\n\
S:Mode$ Continuous | Affected$ Artifact.YouOwn+nonLand | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | MayPlayText$ Artifact | EffectZone$ Battlefield | AffectedZone$ Graveyard\nOracle:Text.";
const BOTH: &str =
    "Name:Test Key\nManaCost:0\nTypes:Artifact Creature Construct\nPT:1/1\nK:Flash\nOracle:Flash";
const KNOT: &str = "Name:Test Tangle\nManaCost:0\nTypes:Creature Plant\nPT:1/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\n\
Name:Test Bramble\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const OPEN: &str = "Name:Test Open Door\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouOwn | MayPlay$ True | AffectedZone$ Graveyard | Description$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Second Path\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AdjustLandPlays$ 1 | Description$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Stuck\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const HILL: &str = "Name:Test Hill\nManaCost:no cost\nTypes:Land\nK:Morph:0\nOracle:Text.";
const EVOKE: &str = "Name:Test Fleeting Spark\nManaCost:5\nTypes:Creature Elemental\nPT:3/1\nK:Evoke:1\nOracle:Text.";
fn setup() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[GRANT, BOTH, KNOT, OPEN, EXTRA, STOP, LIFT, EVOKE, HILL],
            &[],
        ),
        412,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(A, Step::PrecombatMain);
    let gate = sc.card(A, Battlefield, GATE);
    (sc, gate)
}
fn ways(s: &Script, object: ObjectId) -> Vec<(ObjectId, CardType, u8)> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::GraveyardPlay {
                source,
                kind,
                card,
                face,
                ..
            } if *card == object => Some((*source, *kind, *face)),
            _ => None,
        })
        .collect()
}
fn play(s: &mut Script, via: ObjectId, id: ObjectId, chosen: CardType) {
    s.pick("use permission", |_, o| {
        matches!(o,OptionDesc::GraveyardPlay{source,kind,card,..}
        if *source==via&&*card==id&&*kind==chosen)
    })
    .pay();
}

#[test]
fn cr_110_4_select_one_permission_for_each_multitype_spell() {
    for (chosen, left) in [(Artifact, Creature), (Creature, Artifact)] {
        let (mut sc, gate) = setup();
        let first = sc.card(A, Graveyard, KEY);
        let second = sc.card(A, Graveyard, KEY);
        let third = sc.card(A, Graveyard, KEY);
        let theirs = sc.card(B, Graveyard, KEY);
        let mut s = Script::new(sc.build());
        assert_eq!(ways(&s, first).len(), 2);
        assert!(ways(&s, theirs).is_empty());
        assert!(player_view(&s.st, B).decision.is_none());
        let v = player_view(&s.st, A);
        let labels: Vec<_> = s
            .options()
            .iter()
            .filter(|o| matches!(o,OptionDesc::GraveyardPlay{card,..} if *card==first))
            .map(|o| harness::text::option_line(&v, o))
            .collect();
        assert!(
            labels
                .iter()
                .all(|label| label.contains(KEY) && label.contains(GATE))
        );
        assert_ne!(labels[0], labels[1]);
        play(&mut s, gate, first, chosen);
        assert_eq!(s.count(|e|matches!(e,Event::GraveyardPlayChosen{source,kind,..} if *source==gate && *kind==chosen)),1);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(ways(g, second), [(gate, left, 0)]);
            play(g, gate, second, left);
            g.pass_all();
            assert!(ways(g, third).is_empty());
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_305_2_the_back_land_face_still_uses_a_land_play() {
    for extra in [true, false] {
        let (mut sc, gate) = setup();
        let land = sc.card(A, Graveyard, "Forest");
        let modal = sc.card(A, Graveyard, "Test Tangle");
        sc.card(A, Hand, "Forest");
        if extra {
            sc.card(A, Battlefield, "Test Second Path");
        }
        let mut s = Script::new(sc.build());
        let opts = ways(&s, modal);
        assert!(opts.contains(&(gate, Land, 1)) && opts.contains(&(gate, Creature, 0)));
        play(&mut s, gate, modal, Land);
        assert_eq!(s.st.player(A).lands_played_this_turn, 1);
        let v = player_view(&s.st, B);
        assert!(
            v.battlefield
                .iter()
                .any(|o| o.name == "Test Bramble" && o.face == 1)
        );
        assert!(ways(&s, land).is_empty());
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })),
            extra
        );
    }
}
#[test]
fn cr_601_2a_a_countered_spell_still_uses_the_announced_permission() {
    let (mut sc, gate) = setup();
    let other = sc.card(A, Battlefield, GATE);
    let first = sc.card(A, Graveyard, KEY);
    let next = sc.card(A, Graveyard, KEY);
    sc.card(B, Hand, "Test Stuck");
    let mut s = Script::new(sc.build());
    assert_eq!(ways(&s, first).len(), 4);
    play(&mut s, gate, first, Artifact);
    let spell = s.st.stack[0].id;
    s.pass().cast("Test Stuck").target_object(spell).pass_all();
    let available = ways(&s, next);
    assert_eq!(available.len(), 3);
    assert!(available.contains(&(other, Artifact, 0)));
    assert!(!available.contains(&(gate, Artifact, 0)));
}
#[test]
fn cr_400_7_a_recast_source_starts_with_its_own_allowance() {
    let (mut sc, gate) = setup();
    sc.card(A, Hand, "Test Lift");
    let first = sc.card(A, Graveyard, KEY);
    let next = sc.card(A, Graveyard, KEY);
    let mut s = Script::new(sc.build());
    play(&mut s, gate, first, Creature);
    s.pass_all()
        .cast("Test Lift")
        .target_object(gate)
        .pass_all();
    assert!(ways(&s, next).is_empty());
    s.cast(GATE).pass_all();
    let new = s.find(A, Battlefield, GATE).unwrap();
    assert_ne!(new, gate);
    assert!(ways(&s, next).contains(&(new, Creature, 0)));
}
#[test]
fn cr_601_3_other_graveyard_permissions_are_independent() {
    let (mut sc, gate) = setup();
    sc.card(A, Battlefield, "Test Open Door");
    let first = sc.card(A, Graveyard, KEY);
    let next = sc.card(A, Graveyard, KEY);
    let mut s = Script::new(sc.build());
    s.pick("unlimited", |_, o| {
        *o == OptionDesc::CastSpell { card: first }
    })
    .pass_all();
    assert_eq!(ways(&s, next).len(), 2);
    play(&mut s, gate, next, Creature);
    s.pass_all();
    assert_eq!(s.st.used_play_rules.len(), 1);
}
#[test]
fn cr_118_9_zone_permission_can_use_an_independent_alternative_price() {
    let (mut sc, gate) = setup();
    sc.card(A, Battlefield, "Forest");
    let first = sc.card(A, Graveyard, "Test Fleeting Spark");
    let next = sc.card(A, Graveyard, KEY);
    let mut s = Script::new(sc.build());
    assert_eq!(ways(&s, first), [(gate, Creature, 0)]);
    play(&mut s, gate, first, Creature);
    s.pass_all().pass_all();
    assert!(s.find(A, Graveyard, "Test Fleeting Spark").is_some());
    assert_eq!(ways(&s, next), [(gate, Artifact, 0)]);
}
#[test]
fn only_its_controllers_turn_and_a_fresh_allowance_each_turn() {
    use engine_core::{ChoiceKind, Response};
    let (mut sc, gate) = setup();
    let first = sc.card(A, Graveyard, KEY);
    let next = sc.card(A, Graveyard, KEY);
    let mut s = Script::new(sc.build());
    play(&mut s, gate, first, Creature);
    s.pass_all();
    let turn = s.st.turn.turn_number;
    let mut checked = false;
    for _ in 0..140 {
        if s.st.turn.active == A
            && s.st.turn.turn_number != turn
            && s.st.turn.step == Step::PrecombatMain
        {
            assert!(checked);
            assert_eq!(ways(&s, next).len(), 2);
            return;
        }
        if s.st.turn.active == B && s.who() == A {
            checked = true;
            assert!(ways(&s, next).is_empty());
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            _ => panic!("{:?}", s.kind()),
        };
    }
    panic!("never reached next turn");
}
#[test]
fn reject_incomplete_or_mismatched_permissions() {
    for bad in [
        GRANT.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        GRANT.replace("MayPlayText$ Land", "MayPlayText$ Creature"),
        GRANT.replace("Condition$ PlayerTurn | ", ""),
        GRANT.replace("YouOwn", "OppOwn"),
        GRANT.replace("AffectedZone$ Graveyard", "AffectedZone$ Hand"),
        GRANT.replace("Creature", "Sorcery"),
        GRANT.replace("MayPlayText$ Artifact | ", ""),
        GRANT.replace("MayPlay$ True", "MayPlay$ True | RaiseCost$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_601_2g_sacrificing_the_source_for_mana_does_not_undo_permission() {
    let mana=GRANT.replace("Oracle:Text.","A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ C | SpellDescription$ Text.\nOracle:Text.");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&mana, EVOKE], &[]),
        412,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let gate = sc.card(A, Battlefield, GATE);
    let first = sc.card(A, Graveyard, "Test Fleeting Spark");
    let mut s = Script::new(sc.build());
    play(&mut s, gate, first, Creature);
    assert!(s.find(A, Graveyard, GATE).is_some());
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Fleeting Spark").is_some());
}

#[test]
fn cr_708_4_a_face_down_land_uses_a_creature_permission() {
    let (mut sc, gate) = setup();
    sc.cards(A, Battlefield, &["Forest"; 3]);
    let first = sc.card(A, Graveyard, "Test Hill");
    let next = sc.card(A, Graveyard, "Test Hill");
    let mut s = Script::new(sc.build());
    assert_eq!(ways(&s, first), [(gate, Creature, 0), (gate, Land, 0)]);
    play(&mut s, gate, first, Creature);
    let view = player_view(&s.st, B);
    assert!(view.stack[0].name.is_empty());
    assert!(view.stack[0].face_down.is_some());
    s.pass_all();
    assert_eq!(s.st.player(A).lands_played_this_turn, 0);
    assert_eq!(ways(&s, next), [(gate, Land, 0)]);
}
