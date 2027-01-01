//! D-1154. Counter replacements when a permanent turns face up.
use card_model::{CardDefId, CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Birch Seed";
const SEED: &str = "Name:Test Birch Seed\nManaCost:X G\nTypes:Creature Plant\nPT:0/0\n\
 K:etbCounter:P1P1:X\nSVar:X:Count$xPaid\nK:Morph:G\n\
 R:Event$ TurnFaceUp | ValidCard$ Card.Self | ReplaceWith$ Grow | ActiveZones$ Battlefield | Description$ Text.\n\
 SVar:Grow:DB$ PutCounter | Defined$ Self | CounterNum$ 3 | CounterType$ P1P1\nOracle:Text.";
const GATE: &str = "Name:Test Birch Gate\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ TurnFaceUp | ValidCard$ Creature.YouCtrl+counters_GE6_P1P1 | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 4\nOracle:Text.";
const DOUBLE: &str = "Name:Test Birch Bounty\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const TAPESTRY: &str = "Name:Test Unravel\nManaCost:1\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Creature | RemoveAllAbilities$ True | Description$ Text.\nOracle:Text.";
const TURN: &str = "Name:Test Birch Dawn\nManaCost:0\nTypes:Instant\n\
 A:SP$ SetState | Mode$ TurnFaceUp | ValidTgts$ Creature.faceDown | SpellDescription$ Text.\nOracle:Text.";
const CHOOSE: &str = "Name:Test Birch Rise\nManaCost:0\nTypes:Instant\n\
 A:SP$ SetState | Mode$ TurnFaceUp | Choices$ Permanent.faceDown+YouCtrl | Optional$ True | ChoiceTitle$ Select one | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Birch Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
fn setup(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[card, GATE, DOUBLE, TAPESTRY, TURN, CHOOSE, BIRD], &[]),
        1154,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest", "Forest", "Forest"]);
    sc.cards(A, Hand, &[NAME, "Test Birch Dawn", "Test Birch Rise"]);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn hidden(sc: Scenario) -> (Script, ObjectId) {
    let mut s = Script::new(sc.build());
    let card = s.find(A, Hand, NAME).unwrap();
    s.pick(
        "cast face down",
        |_, o| matches!(o,OptionDesc::CastFaceDown{card:id,..} if *id==card),
    )
    .pay()
    .pass_all();
    let id =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.st.object(id).face_down.is_some())
            .unwrap();
    assert_eq!(s.st.object(id).counters_of(PlusOne), 0);
    let opponent = player_view(&s.st, B);
    let shown = opponent.battlefield.iter().find(|o| o.id == id).unwrap();
    assert_eq!(
        shown.card,
        if shown.face_down == Some(card_model::FaceDown::Disguise) {
            CardDefId::DISGUISED
        } else {
            CardDefId::FACE_DOWN
        }
    );
    assert!(shown.underneath.is_none() && shown.printed.is_none());
    (s, id)
}
fn turn(s: &mut Script, id: ObjectId) {
    s.pick(
        "turn face up",
        |_, o| matches!(o,OptionDesc::TurnFaceUp{object,..} if *object==id),
    )
    .pay();
}
#[test]
fn ordinary_entry_keeps_its_announced_x_and_does_not_apply_the_turn_up_replacement() {
    let mut s = Script::new(setup(SEED).build());
    s.cast(NAME).respond(Response::Number(2)).pay().pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("is turned face up, put three +1/+1 counters on it"),
        "{text}"
    );
    assert_eq!(s.st.object(id).counters_of(PlusOne), 2);
}
#[test]
fn a_zero_toughness_creature_survives_and_triggers_see_all_replacement_counters() {
    let mut sc = setup(SEED);
    sc.cards(A, Battlefield, &["Test Birch Gate", "Test Birch Bounty"]);
    let (mut s, id) = hidden(sc);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut restored] {
        turn(game, id);
        assert_eq!(game.st.object(id).zone, Battlefield);
        assert_eq!(game.st.object(id).counters_of(PlusOne), 6);
        assert_eq!(chars(&game.st, id).toughness, Some(6));
        assert_eq!(game.st.stack.len(), 1);
        game.pass_all();
        assert_eq!(game.st.player(A).life, 24);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn targeted_and_chosen_turn_ups_apply_the_counters_without_any_morph_payment() {
    for choice in [false, true] {
        let (mut s, id) = hidden(setup(&SEED.replace("K:Morph:G", "K:Megamorph:G")));
        if choice {
            s.cast("Test Birch Rise").pass_all();
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            s.pick("turn up", |_, o| *o == OptionDesc::Card { card: id });
        } else {
            s.cast("Test Birch Dawn").target_object(id).pass_all();
        }
        assert_eq!(s.st.object(id).zone, Battlefield);
        assert_eq!(s.st.object(id).counters_of(PlusOne), 3);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn the_face_up_ability_set_determines_whether_to_place_counters() {
    let mut sc = setup(&SEED.replace("PT:0/0", "PT:1/1"));
    sc.card(B, Battlefield, "Test Unravel");
    let (mut s, id) = hidden(sc);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TurnFaceUp{object,..} if *object==id)));
    s.cast("Test Birch Dawn").target_object(id).pass_all();
    assert!(s.st.object(id).face_down.is_none());
    assert_eq!(s.st.object(id).counters_of(PlusOne), 0);
}
#[test]
fn count_only_other_creatures_controlled_by_the_player_turning_up() {
    let card = SEED
        .replace("ManaCost:X G", "ManaCost:G")
        .replace(
            "SVar:X:Count$xPaid",
            "SVar:X:Count$Valid Creature.YouCtrl+Other",
        )
        .replace("CounterNum$ 3", "CounterNum$ X")
        .replace("K:Morph:G", "K:Disguise:G")
        .replace("ReplaceWith$ Grow", "Secondary$ True | ReplaceWith$ Grow");
    let mut sc = setup(&card);
    sc.cards(A, Battlefield, &["Test Birch Bird", "Test Birch Bird"]);
    sc.card(B, Battlefield, "Test Birch Bird");
    let (mut s, id) = hidden(sc);
    turn(&mut s, id);
    assert_eq!(s.st.object(id).counters_of(PlusOne), 2);
}
#[test]
fn unsupported_turn_up_replacements_are_rejected() {
    for bad in [
        SEED.replace("CounterNum$ 3", "CounterNum$ X"),
        SEED.replace("CounterNum$ 3", "CounterNum$ 0"),
        SEED.replace("CounterType$ P1P1", "CounterType$ CHARGE"),
        SEED.replace("Defined$ Self", "Defined$ ReplacedCard"),
        SEED.replace("Card.Self", "Creature.YouCtrl"),
        SEED.replace("ReplaceWith$ Grow", "Optional$ True | ReplaceWith$ Grow"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
