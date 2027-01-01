//! D-2274. A revealed first draw and its linked triggers are distinct events.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const NAME: &str = "Test Cloud Lens";
const LENS:&str="Name:Test Cloud Lens
ManaCost:2
Types:Artifact
T:Mode$ Drawn | ValidCard$ Card.YouOwn | Number$ 1 | PlayerTurn$ True | Static$ True | ForReveal$ True | TriggerZones$ Battlefield | Execute$ Show | TriggerDescription$ Text.
SVar:Show:DB$ Reveal | Defined$ You | RevealDefined$ TriggeredCard | RememberRevealed$ True | SubAbility$ Good
SVar:Good:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Card.Land+YouCtrl | Execute$ More | SubAbility$ Other
SVar:More:DB$ Draw
SVar:Other:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Card.nonLand+YouCtrl | Execute$ Hit | SubAbility$ End
SVar:Hit:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 2
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Reveal the first card you draw on each of your turns. Whenever you reveal a land card this way, draw a card. Whenever you reveal a nonland card this way, deal damage to any target.";
const GUIDE:&str="Name:Test Cloud Guide
ManaCost:2
Types:Enchantment
T:Mode$ Drawn | ValidCard$ Card.YouOwn | Number$ 1 | Static$ True | ForReveal$ True | TriggerZones$ Battlefield | Execute$ Show | TriggerDescription$ Text.
SVar:Show:DB$ Reveal | Defined$ You | RevealDefined$ TriggeredCard | RememberRevealed$ True | SubAbility$ Good
SVar:Good:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Land.Basic+YouCtrl | Execute$ More | SubAbility$ End
SVar:More:DB$ Draw
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Reveal the first card you draw each turn. Check for a basic land card.";
const FOX: &str = "Name:Test Cloud Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const END: &str = "Name:Test Cloud End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Gentle Morning\nManaCost:5 W\nTypes:Sorcery\nK:Miracle:W\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:You gain 3 life.\\nMiracle {W}";
const DRAW: &str = "Name:Test Gentle Sky\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Draw a card.";
const TWICE: &str = "Name:Test Gentle Rain\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Draw two cards.";
const STOP: &str = "Name:Test Gentle Night\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target triggered ability.";
const DREDGE: &str =
    "Name:Test Gentle Sand\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nK:Dredge:1\nOracle:Dredge 1";
const TOSS: &str = "Name:Test Gentle Wind\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SubAbility$ Toss | SpellDescription$ Text.\nSVar:Toss:DB$ Discard | NumCards$ 1 | Mode$ TgtChoose | Defined$ You\nOracle:Draw a card, then discard a card.";

fn scene(active: PlayerId, top: &str, miracle: bool) -> Scenario {
    let creature = GUIDE
        .replace("Test Cloud Guide", "Test Cloud Scout")
        .replace("Land.Basic+YouCtrl", "Card.Creature+YouCtrl")
        .replace("basic land card", "creature card");
    let mut cards = vec![
        LENS, GUIDE, &creature, FOX, END, DRAW, TWICE, TOSS, STOP, DREDGE,
    ];
    if miracle {
        cards.push(SPELL);
    }
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        2274,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Library, top);
    sc.cards(
        A,
        Hand,
        &[
            "Test Gentle Sky",
            "Test Gentle Rain",
            "Test Gentle Wind",
            "Test Gentle Night",
            "Test Cloud End",
        ],
    );
    sc
}

fn revealed(events: &[Event]) -> Vec<ObjectId> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Revealed { player: A, cards } => Some(cards[0]),
            _ => None,
        })
        .collect()
}

#[test]
fn cr_121_2_reveal_only_the_first_card_before_the_second_draw() {
    let mut sc = scene(A, "Island", false);
    let lens = sc.card(A, Battlefield, NAME);
    let start = sc.build();
    let mut s = Script::new(start.clone());
    let text = rules_text(s.st.card_def(lens)).join(" ");
    assert!(
        text.contains("first card")
            && text.contains("each of your turns")
            && text.contains("nonland card"),
        "{text}"
    );
    s.cast("Test Gentle Rain").pass_all();
    let card = s.find(A, Hand, "Island").unwrap();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    let timeline: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Drew { card, .. } => Some((false, *card)),
            Event::Revealed { cards, .. } => Some((true, cards[0])),
            _ => None,
        })
        .collect();
    assert_eq!(&timeline[..2], &[(false, card), (true, card)]);
    assert_eq!(timeline.len(), 3);
    s.pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 3);
    for seat in [Seat::Player(B), Seat::Spectator] {
        let public = EventView::new(&start, seat).redact(&s.events);
        assert_eq!(revealed(&public), [card]);
    }
}
#[test]
fn cr_607_1_repeated_reveals_produce_one_matching_trigger_each() {
    let mut sc = scene(A, "Forest", false);
    sc.cards(
        A,
        Battlefield,
        &[NAME, NAME, "Test Cloud Guide", "Test Cloud Scout"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Gentle Sky").pass_all();
    assert_eq!(revealed(&s.events).len(), 4);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 3);
    s.respond(Response::Order(vec![0, 1, 2]));
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 4);
    assert_eq!(revealed(&s.events).len(), 4);
}
#[test]
fn cr_701_20_own_turn_filter_and_mandatory_reveals_that_miss() {
    for (top, rule, draws) in [
        ("Island", NAME, 0),
        ("Test Cloud Fox", "Test Cloud Guide", 0),
        ("Test Cloud Fox", "Test Cloud Scout", 1),
    ] {
        let mut sc = scene(B, top, false);
        sc.card(A, Battlefield, rule);
        sc.card(B, Battlefield, "Test Cloud Scout");
        let mut s = Script::new(sc.build());
        s.pass().cast("Test Gentle Sky").pass_all();
        assert_eq!(revealed(&s.events).len(), usize::from(rule != NAME));
        assert_eq!(s.st.stack.len(), draws);
    }
}
#[test]
fn cr_603_3_reveal_during_resolution_target_after_discard_and_keep_the_damage_if_source_leaves() {
    let mut sc = scene(A, "Test Cloud Fox", false);
    sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Gentle Wind").pass_all();
    let card = s.find(A, Hand, "Test Cloud Fox").unwrap();
    assert_eq!(revealed(&s.events), [card]);
    s.pick("discard", |_, o| *o == OptionDesc::Card { card });
    s.target_player(B);
    s.cast("Test Cloud End")
        .target(NAME)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 38);
}
#[test]
fn cr_121_6_only_an_actual_draw_can_be_the_first_and_its_reward_can_be_countered() {
    let mut sc = scene(A, "Island", false);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Graveyard, "Test Gentle Sand");
    let mut s = Script::new(sc.build());
    s.cast("Test Gentle Rain").pass_all();
    s.pick("dredge", |_, o| matches!(o, OptionDesc::Dredge { .. }));
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert_eq!(revealed(&s.events), [s.find(A, Hand, "Forest").unwrap()]);
    let ability = s.st.stack.last().unwrap().id;
    s.cast("Test Gentle Night")
        .target_object(ability)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}
#[test]
fn cr_702_94_resuming_miracle_never_repeats_a_mandatory_reveal() {
    for yes in [false, true] {
        let mut sc = scene(A, "Test Gentle Morning", true);
        sc.card(A, Battlefield, "Test Cloud Guide");
        let mut s = Script::new(sc.build());
        s.cast("Test Gentle Sky").pass_all();
        assert_eq!(s.kind(), ChoiceKind::RevealFirstDraw);
        assert!(player_view(&s.st, B).decision.is_none());
        let card = s.find(A, Hand, "Test Gentle Morning").unwrap();
        assert_eq!(revealed(&s.events), [card]);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut copy] {
            game.pick("miracle", |_, o| {
                if yes {
                    *o == OptionDesc::Card { card }
                } else {
                    *o == OptionDesc::Decline
                }
            });
            assert_eq!(game.st.stack.len(), usize::from(yes));
        }
        assert_eq!(revealed(&copy.events).len(), usize::from(yes));
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn reject_unknown_filters_unpaired_or_conditional_abilities_and_optional_reveals() {
    for (from, to) in [
        (" | PlayerTurn$ True", ""),
        ("Number$ 1", "Number$ 2"),
        ("ForReveal$ True", "ForReveal$ False"),
        ("ValidCard$ Card.YouOwn", "ValidCard$ Card"),
        ("Static$ True", "Static$ True | OptionalDecider$ You"),
        ("ConditionDefined$ Remembered", "ConditionDefined$ Self"),
        ("Card.Land+YouCtrl", "Card.Creature+YouCtrl"),
        ("Card.nonLand+YouCtrl", "Land.Basic+YouCtrl"),
        ("ValidTgts$ Any", "ValidTgts$ Creature"),
        ("SubAbility$ Other", "SubAbility$ End"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(
            !forge_test_blockers(&LENS.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
