//! D-2439. CR 101.4, 121.2c, 608.2c, 701.9a–c.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Coast Song";
const SONG: &str = "Name:Test Coast Song\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Ask | TriggerDescription$ Text.\n\
SVar:Ask:DB$ GenericChoice | TempRemember$ Chooser | ShowChoice$ ExceptSelf | Defined$ Player | Choices$ Join,Pass | SubAbility$ Drop\n\
SVar:Join:DB$ Pump | Defined$ Remembered | NoteCards$ Self | NoteCardsFor$ Discard\n\
SVar:Pass:DB$ Pump\n\
SVar:Drop:DB$ Discard | Mode$ TgtChoose | Defined$ Player.NotedForDiscard | RememberDiscarded$ True | SubAbility$ Draw\n\
SVar:Draw:DB$ Draw | Defined$ RememberedOwner | SubAbility$ Birth\n\
SVar:Birth:DB$ Token | TokenScript$ w_1_1_fox | TokenOwner$ You | ConditionDefined$ Remembered | ConditionPresent$ Creature | SubAbility$ Grow\n\
SVar:Grow:DB$ PutCounterAll | ValidCards$ Fox.YouCtrl | CounterType$ P1P1 | CounterNum$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Card.nonCreature | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Forget\n\
SVar:Forget:DB$ Pump | Defined$ Player | ClearNotedCardsFor$ Discard\n\
Oracle:At the beginning of your end step, each player may discard a card. Each player who discarded a card this way draws a card. If a creature card was discarded this way, create a 1/1 white Fox creature token. Then if a noncreature card was discarded this way, put a +1/+1 counter on each Fox you control.";
const FOX: &str = "Name:Test Coast Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const BOX: &str = "Name:Test Coast Box\nManaCost:1\nTypes:Artifact\n\
R:Event$ Moved | ValidCard$ Card.YouCtrl | EffectOnly$ True | ActiveZones$ Battlefield | Discard$ True | ReplaceWith$ Save | Optional$ True | Description$ Text.\n\
SVar:Save:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | NoShuffle$ True | Hidden$ True\nOracle:Text.";
const TOKENS: &[(&str, &str)] = &[(
    "w_1_1_fox",
    "Name:Test Tiny Fox\nManaCost:no cost\nColors:white\nTypes:Creature Fox\nPT:1/1\nOracle:Text.",
)];
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[SONG, FOX, BOX, LIMIT, DRAW], TOKENS),
        2439,
    );
    sc.turn(B, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(B, Battlefield, NAME);
    sc.card(B, Battlefield, "Test Coast Fox");
    sc.card(C, Battlefield, "Test Coast Fox");
    sc
}
fn begin(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(B, Battlefield, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("each player may discard a card")
            && text.contains("noncreature")
            && text.contains("fox"),
        "{text}"
    );
    s.pass_all().pass_all();
    s
}
fn choose(s: &mut Script, p: PlayerId, id: Option<ObjectId>) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, p));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    if let Some(card) = id {
        s.pick("discard", |_, o| *o == OptionDesc::Card { card });
    } else {
        s.respond(Response::Pick(vec![]));
    }
}
fn check(s: &Script, token: bool, counter: bool) {
    let tokens =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.st.object(id).is_token)
            .collect::<Vec<_>>();
    assert_eq!(tokens.len(), usize::from(token));
    for id in tokens
        .into_iter()
        .chain(s.find(B, Battlefield, "Test Coast Fox"))
    {
        assert_eq!(engine_core::layers::chars(&s.st, id).controller, B);
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            u32::from(counter)
        );
    }
    assert_eq!(
        s.st.object(s.find(C, Battlefield, "Test Coast Fox").unwrap())
            .counters_of(CounterKind::PlusOne),
        0
    );
}
#[test]
fn participation_is_public_but_the_card_choice_is_private() {
    let mut sc = scene();
    let options = sc.cards(B, Hand, &["Island", "Test Coast Fox"]);
    let a = sc.card(A, Hand, "Swamp");
    sc.card(C, Hand, "Island");
    let mut s = begin(sc);
    let mut other = Script::new(load_json(&save_json(&s.st)).unwrap());
    choose(&mut s, B, Some(options[1]));
    choose(&mut other, B, Some(options[0]));
    assert_eq!(player_view(&s.st, C), player_view(&other.st, C));
    assert!(player_view(&s.st, A).decision.is_none());
    choose(&mut s, C, None);
    let participants = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::MayChosen { player, yes, .. } => Some((*player, *yes)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(participants, [(B, true), (C, false)]);
    assert_eq!(s.st.zones.list(Hand, B), &options);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, A, Some(a));
        let order = g
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Discarded { player, .. } => Some((false, *player)),
                Event::Drew { player, .. } => Some((true, *player)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(order, [(false, B), (false, A), (true, B), (true, A)]);
        check(g, true, true);
        assert_eq!(g.kind(), ChoiceKind::Priority);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn independent_type_results_apply_only_once_even_with_several_matches() {
    for names in [
        ["Test Coast Fox"; 3],
        ["Island"; 3],
        ["Island", "Test Coast Fox", "Test Coast Fox"],
    ] {
        let mut sc = scene();
        let choices = [B, C, A]
            .into_iter()
            .zip(names)
            .map(|(p, name)| (p, sc.card(p, Hand, name)))
            .collect::<Vec<_>>();
        let mut s = begin(sc);
        for (p, id) in choices {
            choose(&mut s, p, Some(id));
        }
        check(
            &s,
            names.contains(&"Test Coast Fox"),
            names.contains(&"Island"),
        );
        assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 3);
    }
}
#[test]
fn declining_and_empty_hands_do_not_draw_or_qualify() {
    let mut sc = scene();
    sc.card(C, Hand, "Island");
    let mut s = begin(sc);
    choose(&mut s, C, None);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(
        s.count(|e| matches!(e, Event::Drew { .. } | Event::Discarded { .. })),
        0
    );
    check(&s, false, false);
}
#[test]
fn a_discard_redirected_to_a_hidden_zone_qualifies_for_neither_type() {
    for name in ["Test Coast Fox", "Island"] {
        let mut sc = scene();
        sc.card(C, Battlefield, "Test Coast Box");
        let id = sc.card(C, Hand, name);
        let mut s = begin(sc);
        choose(&mut s, C, Some(id));
        assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
        s.pick("on top", |_, o| *o == OptionDesc::Card { card: id });
        assert_eq!(s.count(|e| matches!(e, Event::Drew { player: C, .. })), 1);
        assert!(s.find(C, Hand, name).is_some());
        check(&s, false, false);
    }
}
#[test]
fn reject_incompatible_participants_disclosures_and_followups() {
    for (old, new) in [
        ("ExceptSelf", "None"),
        ("Player.NotedForDiscard", "Player"),
        ("RememberedOwner", "You"),
        ("Card.nonCreature", "Card.nonArtifact"),
        ("ClearNotedCardsFor$ Discard", "ClearNotedCardsFor$ Land"),
        ("TokenOwner$ You", "TokenOwner$ Opponent"),
    ] {
        let scripts = vec![
            ("song".to_string(), SONG.replace(old, new)),
            ("fox".to_string(), FOX.to_string()),
        ];
        let tokens = TOKENS
            .iter()
            .map(|&(n, v)| (n.to_string(), v.to_string()))
            .collect::<Vec<_>>();
        let lib = card_db::forge::Library::build(&scripts, &tokens, None);
        assert!(!lib.blocked.is_empty(), "{new}");
    }
}

const LIMIT: &str = "Name:Test Coast Barrier\nManaCost:1\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Coast Draw\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn a_spent_draw_allowance_does_not_stop_the_optional_discard() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Coast Barrier");
    sc.card(B, Hand, "Test Coast Draw");
    let id = sc.card(B, Hand, "Test Coast Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Coast Draw").pass_all().pass_all().pass_all();
    choose(&mut s, B, Some(id));
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: B, .. })), 1);
    assert_eq!(s.st.zones.list(Hand, B).len(), 1);
    check(&s, true, false);
}
