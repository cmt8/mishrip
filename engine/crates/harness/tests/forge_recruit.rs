//! D-685. See docs/rules-notes/d685-recruit.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOLDIER: (&str, &str) = (
    card_model::RECRUIT_TOKEN,
    "Name:Test Bell Soldier Token\nManaCost:no cost\nColors:white\nTypes:Creature Human Soldier\nPT:1/1\nOracle:",
);
const SCOUT: &str = "Name:Test Bell Scout\nManaCost:1 W\nTypes:Creature Bird\nPT:2/1\n\
 T:Mode$ SpellCast | ValidCard$ Card.nonCreature | ValidActivatingPlayer$ Player.Opponent | ActivatorThisTurnCast$ EQ1 | Execute$ Call | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Call:DB$ Recruit\nOracle:Whenever an opponent casts their first noncreature spell each turn, you recruit.";
const CALL: &str = "Name:Test Bell Call\nManaCost:0\nTypes:Instant\nA:SP$ Recruit | SubAbility$ Gain | SpellDescription$ Text.\nSVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Recruit. You gain 2 life.";
const GIFT: &str = "Name:Test Bell Gift\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You gain 1 life.";
const KITE: &str = "Name:Test Bell Kite\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:";
const TWICE: &str = "Name:Test Bell Echo\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const STEAL: &str = "Name:Test Bell Thief\nManaCost:2\nTypes:Enchantment\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ Opponent | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\nSVar:Read:DB$ Draw | NumCards$ 1 | Defined$ You\nOracle:Text.";
fn scene(cards: &[&str]) -> Scenario {
    let mut defs = vec![SCOUT, CALL, GIFT, KITE, TWICE, STEAL];
    defs.extend_from_slice(cards);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&defs, &[SOLDIER]),
        685,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 5);
    }
    sc
}
fn tokens(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.st.object(id).is_token && s.st.object(id).owner == A)
        .count()
}
#[test]
fn only_the_first_noncreature_triggers_and_the_discard_is_chosen_after_drawing() {
    let mut sc = scene(&[]);
    sc.turn(B, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Bell Scout");
    sc.cards(
        B,
        Hand,
        &["Test Bell Gift", "Test Bell Gift", "Test Bell Kite"],
    );
    sc.card(A, Library, "Test Bell Kite");
    sc.card(A, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Test Bell Kite").pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Bell Gift").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert_eq!(s.options().len(), 2);
    assert_eq!(s.who(), A);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pick(
            "drawn creature",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Bell Kite"),
        );
        assert_eq!(tokens(g), 1);
        g.pass_all();
        g.cast("Test Bell Gift").pay().pass_all();
        assert!(g.st.stack.is_empty());
        assert_eq!(g.count(|e| matches!(e, Event::Discarded { .. })), 1);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn evaluate_the_actual_discard_and_apply_token_replacements_before_continuing() {
    for (card, count) in [("Test Bell Kite", 2), ("Forest", 0)] {
        let mut sc = scene(&[]);
        sc.card(A, Battlefield, "Test Bell Echo");
        sc.card(A, Hand, "Test Bell Call");
        sc.card(A, Library, card);
        let mut s = Script::new(sc.build());
        s.cast("Test Bell Call").pay().pass_all();
        assert_eq!(s.st.player(A).life, 40);
        s.respond(Response::Pick(vec![0]));
        assert_eq!(tokens(&s), count);
        assert_eq!(s.st.player(A).life, 42);
    }
}
#[test]
fn replaced_draw_does_not_skip_discard_or_create_a_free_token() {
    for has_card in [false, true] {
        let mut sc = scene(&[]);
        sc.card(B, Battlefield, "Test Bell Thief");
        sc.card(A, Hand, "Test Bell Call");
        if has_card {
            sc.card(A, Hand, "Test Bell Kite");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Bell Call").pay().pass_all();
        if has_card {
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.st.zones.hands[B.index()].len(), 1);
        assert_eq!(tokens(&s), usize::from(has_card));
        assert_eq!(s.st.player(A).life, 42);
    }
}
#[test]
fn concealed_discards_are_not_known_nonlands() {
    for (dest, expected) in [
        ("Exile", 1),
        ("Library | Shuffle$ True", 0),
        ("Library | Shuffle$ True | Reveal$ True", 1),
    ] {
        let oracle = if dest.contains("Reveal") {
            "Reveal this card before shuffling it."
        } else {
            "Text."
        };
        let card = format!(
            "Name:Test Bell Stone\nManaCost:1\nTypes:Artifact\n\
        R:Event$ Moved | ValidCard$ Card.Self | Destination$ Graveyard | ReplaceWith$ Move | Description$ Text.\n\
        SVar:Move:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ {dest}\nOracle:{oracle}"
        );
        let mut sc = scene(&[&card]);
        sc.card(A, Hand, "Test Bell Call");
        sc.card(A, Library, "Test Bell Stone");
        let mut s = Script::new(sc.build());
        s.cast("Test Bell Call")
            .pay()
            .pass_all()
            .respond(Response::Pick(vec![0]));
        assert_eq!(tokens(&s), expected, "{dest}");
        assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 1);
    }
}
#[test]
fn an_alternative_player_or_count_is_not_ignored() {
    // Without the required token even a well-formed action is blocked.
    assert!(!forge_test_blockers(CALL).is_empty());
    for arg in ["Defined$ Opponent", "Amount$ 2", "NumCards$ 4"] {
        let script = CALL.replace("Recruit |", &format!("Recruit | {arg} |"));
        let blocked = forge_test_blockers(&script);
        let param = arg.split_once('$').unwrap().0;
        assert!(
            blocked.contains(&format!("param:Recruit.{param}")),
            "{blocked:?}"
        );
    }
}
