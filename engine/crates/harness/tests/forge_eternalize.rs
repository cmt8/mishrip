//! D-303. See docs/rules-notes/d303-eternalize.md.
use card_model::{Color, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BIRD: &str = "Test Grave Lark";
const COPY: &str = "Name:Test Reflection\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Echo Hall\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const MIRROR: &str = "Name:Test Mortuary Mirror\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/2\n\
    K:ETBReplacement:Copy:Mirror:Optional\nSVar:Mirror:DB$ Clone | Choices$ Creature.Other | Embalm$ True | RemoveCost$ True | SetColor$ White | AddTypes$ Zombie\nK:Embalm:1 U\nOracle:Text.";

fn bird(kw: &str) -> String {
    format!(
        "Name:{BIRD}\nManaCost:3 G\nTypes:Creature Bird\nPT:2/3\nK:Flying\nK:{kw}\nOracle:Text."
    )
}
fn scene(card: &str, mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, COPY, DOUBLE, MIRROR], &[]),
        303,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    for _ in 0..mana {
        sc.card(A, Battlefield, "Island");
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn available(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn resume(s: &Script) -> Script {
    let copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(copy.st.state_hash(), s.st.state_hash());
    assert_eq!(copy.next, s.next);
    copy
}
fn assert_bird(s: &Script, id: ObjectId, eternalize: bool) {
    let c = chars(&s.st, id);
    assert!(c.has_subtype("Bird") && c.has_subtype("Zombie") && c.has(Keyword::Flying));
    assert_eq!(
        c.colors,
        [if eternalize {
            Color::Black
        } else {
            Color::White
        }]
    );
    assert!(c.mana_cost.is_none());
    assert_eq!(c.mana_value(), 0);
    assert_eq!(
        player_view(&s.st, B)
            .battlefield
            .iter()
            .find(|o| o.id == id)
            .unwrap()
            .mana_value,
        0
    );
    assert_eq!(
        (c.power, c.toughness),
        if eternalize {
            (Some(4), Some(4))
        } else {
            (Some(2), Some(3))
        }
    );
}
#[test]
fn sorcery_speed_exile_as_a_cost_then_copy_the_modified_values() {
    for eternalize in [true, false] {
        let keyword = if eternalize { "Eternalize" } else { "Embalm" };
        let mut sc = scene(&bird(&format!("{keyword}:1 U")), 2);
        let card = sc.card(A, Graveyard, BIRD);
        for (owner, zone) in [(B, Graveyard), (A, Hand), (A, Battlefield)] {
            sc.card(owner, zone, BIRD);
        }
        sc.card(A, Hand, "Test Reflection");
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(s.st.card_def(card)).join(" ");
        assert!(
            text.contains(&format!("{keyword} {{1}}{{U}}")) && text.contains("no mana cost"),
            "{text}"
        );
        assert_eq!(
            s.options()
                .iter()
                .filter(|o| matches!(o, OptionDesc::ActivateAbility { .. }))
                .count(),
            1
        );
        assert!(available(&s, card));
        s.activate(BIRD).pay();
        assert!(s.find(A, Exile, BIRD).is_some() && tokens(&s).is_empty());
        let mut s = resume(&s);
        s.pass_all();
        let id = tokens(&s)[0];
        assert_bird(&s, id, eternalize);
        assert!(!available(&s, id));
        s.cast("Test Reflection").target_object(id).pass_all();
        assert_eq!(tokens(&s).len(), 2);
        for id in tokens(&s) {
            assert_bird(&s, id, eternalize);
        }
    }
}
#[test]
fn insufficient_mana_and_wrong_step_block_activation() {
    for (mana, when) in [(1, Step::PrecombatMain), (2, Step::BeginningOfCombat)] {
        let mut sc = scene(&bird("Eternalize:1 U"), mana);
        sc.turn(A, when);
        let card = sc.card(A, Graveyard, BIRD);
        assert!(!available(&Script::new(sc.build()), card));
    }
}
#[test]
fn additional_discard_is_required_and_both_costs_are_paid() {
    for can in [false, true] {
        let mut sc = scene(&bird("Eternalize:1 U Discard<1/Card>"), 2);
        let card = sc.card(A, Graveyard, BIRD);
        if can {
            sc.card(A, Hand, "Forest");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(available(&s, card), can);
        if can {
            s.activate(BIRD).pay();
            if s.kind() == ChoiceKind::Discard {
                s.pick("discard", |_, o| matches!(o, OptionDesc::Card { .. }));
            }
            assert!(s.find(A, Graveyard, "Forest").is_some());
            assert!(s.find(A, Exile, BIRD).is_some());
            s.pass_all();
            assert_bird(&s, tokens(&s)[0], true);
        }
    }
}
#[test]
fn doubled_tokens_get_the_modified_characteristics_and_their_own_enters_triggers() {
    let script=bird("Eternalize:1 U").replace("Oracle:Text.","T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\nSVar:Heal:DB$ GainLife | LifeAmount$ X\nSVar:X:Count$CardPower\nOracle:Text.");
    let mut sc = scene(&script, 2);
    sc.card(A, Battlefield, "Test Echo Hall");
    sc.card(A, Graveyard, BIRD);
    let mut s = Script::new(sc.build());
    let life = s.st.player(A).life;
    s.activate(BIRD).pay().pass_all();
    if matches!(s.decision().prim, engine_core::Primitive::Order) {
        s.respond(engine_core::Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(tokens(&s).len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, life + 8);
}
#[test]
fn as_entering_copy_uses_embalm_only_for_the_actual_embalm_event() {
    for embalmed in [true, false] {
        let mut sc = scene(&bird("Eternalize:1 U"), 2);
        let original = sc.card(B, Battlefield, BIRD);
        sc.card(
            A,
            if embalmed { Graveyard } else { Hand },
            "Test Mortuary Mirror",
        );
        let mut s = Script::new(sc.build());
        if embalmed {
            s.activate("Test Mortuary Mirror");
        } else {
            s.cast("Test Mortuary Mirror");
        }
        s.pay().pass_all();
        assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
        let mut s = resume(&s);
        s.pick("copy", |_, o| *o == OptionDesc::Card { card: original });
        let id = *s
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| id != original && chars(&s.st, id).name == BIRD)
            .unwrap();
        if embalmed {
            assert_bird(&s, id, false);
        } else {
            let c = chars(&s.st, id);
            assert_eq!(c.mana_value(), 4);
            assert_eq!(c.colors, [Color::Green]);
            assert!(!c.has_subtype("Zombie"));
        }
    }
}
#[test]
fn reject_unsupported_costs_and_other_conditional_exceptions() {
    for bad in [
        "Eternalize:1 U Sac<1/Creature>",
        "Embalm:X",
        "Eternalize:CardManaCost",
        "Embalm:2 T",
        "Eternalize:U Discard<2/Card>",
        "Embalm:",
    ] {
        assert!(!forge_test_blockers(&bird(bad)).is_empty(), "{bad}");
    }
    for bad in [
        MIRROR.replace("White", "Green"),
        MIRROR.replace("Embalm$ True", "Embalm$ False"),
        MIRROR.replace("RemoveCost$ True | ", ""),
        MIRROR.replace("Zombie", "Zombie | IntoPlayTapped$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn copied_trigger_returns_a_still_legal_target_without_an_optional_decision() {
    let card=bird("Eternalize:1 U").replace("Oracle:Text.","T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Return | TriggerDescription$ Text.\nSVar:Return:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card.YouCtrl\nOracle:Text.");
    let mut sc = scene(&card, 2);
    sc.card(A, Graveyard, BIRD);
    let land = sc.card(A, Graveyard, "Forest");
    sc.card(B, Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    s.activate(BIRD).pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert_eq!(s.options().len(), 1);
    s.target_object(land).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Hand, "Forest").is_some());
    assert!(s.find(B, Graveyard, "Forest").is_some());
}
