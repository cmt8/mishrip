//! D-1245. See docs/rules-notes/d1245-transformed-arrival.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRONT: &str = "Test Gold Gardener";
const BACK: &str = "Test Gold Watcher";
const TOKEN: &str = "Test Mossbud";
const GARDENER: &str = r#"Name:Test Gold Gardener
ManaCost:2 G
Types:Legendary Creature Fox
PT:2/4
T:Mode$ ChangesZone | ValidCard$ Creature.!token+Other+YouCtrl | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Away | TriggerDescription$ Text.
SVar:Away:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Back
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | ForgetOtherRemembered$ True | RememberChanged$ True | SubAbility$ Award
SVar:Award:DB$ Token | TokenOwner$ You | TokenScript$ test_bud | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | SubAbility$ Forget
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
AlternateMode:DoubleFaced
Oracle:Whenever another nontoken creature you control dies, exile this creature, then return it transformed under its owner's control. If you do, create a green Plant token.

ALTERNATE

Name:Test Gold Watcher
ManaCost:no cost
Colors:green
Types:Legendary Planeswalker Gold
Loyalty:4
A:AB$ Discard | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | Defined$ Player | NumCards$ 1 | Mode$ TgtChoose | SpellDescription$ Text.
A:AB$ ChangeZone | Cost$ SubCounter<X/LOYALTY> | Planeswalker$ True | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn+nonLegendary+cmcEQX | SpellDescription$ Text.
A:AB$ Effect | Cost$ SubCounter<4/LOYALTY> | Planeswalker$ True | Ultimate$ True | Name$ Emblem — Test Gold Watcher | Stackable$ False | Triggers$ Watch | Duration$ Permanent | SpellDescription$ You get an emblem.
SVar:Watch:Mode$ ChangesZone | ValidCard$ Creature | Origin$ Battlefield | Destination$ Graveyard | Execute$ Wait | TriggerZones$ Command | TriggerDescription$ Text.
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End Of Turn | Execute$ Return | RememberObjects$ TriggeredNewCardLKICopy | TriggerDescription$ Text.
SVar:Return:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True
SVar:X:Count$xPaid
Oracle:+1: Each player discards a card.\n−X: Return target nonlegendary creature card with mana value X from your graveyard to the battlefield.\n−4: You get an emblem with "Whenever a creature dies, return it to the battlefield under your control at the beginning of the next end step.""#;
const BUD: (&str, &str) = (
    "test_bud",
    "Name:Test Mossbud\nManaCost:no cost\nColors:green\nTypes:Creature Plant\nPT:1/1\nOracle:",
);
const FOX: &str = "Name:Test Gold Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:";
const STAR: &str = "Name:Test Gold Star\nManaCost:2\nTypes:Legendary Creature Fox\nPT:2/3\nOracle:";
const FALL: &str = "Name:Test Gold Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DUST: &str = "Name:Test Dust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const KIND: &str = "Test Gold Fox";
const KILL: &str = "Test Gold Fall";

fn setup(card: &str, owner: PlayerId) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, FOX, STAR, FALL, DUST], &[BUD]),
        1245,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let source = sc.card(owner, Battlefield, FRONT);
    if owner != A {
        let o = sc.st.objects.get_mut(&source).unwrap();
        o.controller = A;
        o.last_controller = A;
    }
    sc.cards(A, Hand, &[KILL, KILL]);
    (sc, source)
}
fn kill(s: &mut Script, card: ObjectId) {
    s.cast(KILL).target_object(card).pay().pass_all();
}
fn activate(s: &mut Script, slot: u16) {
    let id = s.find(A, Battlefield, BACK).unwrap();
    s.pick("loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && ability.index==slot+1));
}

#[test]
fn repeated_deaths_return_a_single_permanent_and_reward_the_trigger_controller_once() {
    for owner in [A, B] {
        let (mut sc, old) = setup(GARDENER, owner);
        let first = sc.card(A, Battlefield, KIND);
        let second = sc.card(A, Battlefield, KIND);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(old)).join(" ");
        assert!(
            text.contains("transformed under its owner's control")
                && text.contains("If it returns this way")
                && text.contains("token"),
            "{text}"
        );
        kill(&mut s, first);
        kill(&mut s, second);
        assert_eq!(s.st.stack.len(), 2);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all().pass_all();
            let walker = g.find(owner, Battlefield, BACK).unwrap();
            assert_ne!(walker, old);
            assert_eq!(chars(&g.st, walker).controller, owner);
            assert_eq!(g.st.object(walker).counters_of(CounterKind::LOYALTY), 4);
            assert_eq!(g.st.zones.battlefield.len(), 2);
            assert!(g.find(A, Battlefield, TOKEN).is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn an_intervening_removal_leaves_nothing_to_exile() {
    let (mut sc, source) = setup(GARDENER, A);
    let first = sc.card(A, Battlefield, KIND);
    let mut s = Script::new(sc.build());
    kill(&mut s, first);
    kill(&mut s, source);
    s.pass_all();
    assert!(s.st.zones.battlefield.is_empty());
    assert!(s.find(A, Graveyard, FRONT).is_some());
}

#[test]
fn an_exiled_single_faced_card_cannot_return_transformed_or_count_as_an_arrival() {
    let (front, _) = GARDENER.split_once("AlternateMode:").unwrap();
    let (mut sc, _) = setup(&format!("{front}Oracle:Text."), A);
    let first = sc.card(A, Battlefield, KIND);
    let mut s = Script::new(sc.build());
    kill(&mut s, first);
    s.pass_all();
    assert!(s.find(A, Exile, FRONT).is_some());
    assert!(s.st.zones.battlefield.is_empty());
}

#[test]
fn matching_mana_value_does_not_make_a_legendary_or_foreign_creature_legal() {
    let (mut sc, _) = setup(GARDENER, A);
    let first = sc.card(A, Battlefield, KIND);
    sc.card(B, Graveyard, KIND);
    sc.card(A, Graveyard, "Test Gold Star");
    let mut s = Script::new(sc.build());
    kill(&mut s, first);
    s.pass_all();
    let walker = s.find(A, Battlefield, BACK).unwrap();
    let text = rules_text(s.st.card_def(walker)).join(" ");
    assert!(
        text.contains("nonlegendary") && text.contains("under your control"),
        "{text}"
    );
    let card = s.find(A, Graveyard, KIND).unwrap();
    activate(&mut s, 1);
    s.x(2);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(card)
        }]
    );
    s.target_object(card).pay().pass_all();
    assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), 2);
    assert!(s.find(A, Battlefield, KIND).is_some());
}

#[test]
fn the_emblem_follows_the_new_graveyard_object_under_its_own_controllers_control() {
    for remove in [false, true] {
        let (mut sc, _) = setup(GARDENER, A);
        let first = sc.card(A, Battlefield, KIND);
        let other = sc.card(B, Battlefield, KIND);
        sc.card(A, Hand, "Test Dust");
        let mut s = Script::new(sc.build());
        kill(&mut s, first);
        s.pass_all();
        activate(&mut s, 2);
        s.pay().pass_all();
        assert!(s.find(A, Graveyard, FRONT).is_some());
        assert_eq!(
            s.count(|e| matches!(e, Event::EmblemCreated { player: A, .. })),
            1
        );
        kill(&mut s, other);
        s.pass_all();
        assert_eq!(s.st.delayed.len(), 1);
        let dead = s.find(B, Graveyard, KIND).unwrap();
        s.pass_all();
        if remove {
            s.cast("Test Dust").target_object(dead).pay().pass_all();
        }
        s.pass_all();
        if remove {
            assert!(s.find(B, Exile, KIND).is_some());
        } else {
            let back = s.find(B, Battlefield, KIND).unwrap();
            assert_eq!(chars(&s.st, back).controller, A);
            assert_ne!(back, other);
        }
    }
}

#[test]
fn discard_choices_precede_all_discard_moves() {
    let (mut sc, _) = setup(GARDENER, A);
    let first = sc.card(A, Battlefield, KIND);
    let chosen = sc.card(A, Hand, KIND);
    sc.cards(B, Hand, &[KIND, "Forest"]);
    let mut s = Script::new(sc.build());
    kill(&mut s, first);
    s.pass_all();
    activate(&mut s, 0);
    s.pay().pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::Discard));
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: chosen });
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Discard));
    assert!(s.st.zones.hands[A.index()].contains(&chosen));
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    assert_eq!(s.st.zones.hands[B.index()].len(), 1);
}

#[test]
fn unsupported_remembered_sets_and_emblem_returns_are_rejected() {
    for bad in [
        GARDENER.replace("ForgetOtherRemembered$ True | ", ""),
        GARDENER.replace("Transformed$ True", "Transformed$ False"),
        GARDENER.replace("DelayTriggerRememberedLKI", "Remembered"),
        GARDENER.replace("GainControl$ True", "GainControl$ False"),
        GARDENER.replace(
            "Defined$ DelayTriggerRememberedLKI",
            "Defined$ DelayTriggerRememberedLKI | Tapped$ True",
        ),
        GARDENER.replace("nonLegendary+cmcEQX", "nonLegendary+cmcLEX"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
