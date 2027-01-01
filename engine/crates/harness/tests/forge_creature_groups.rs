//! D-2333. See docs/rules-notes/d2333-creature-group-actions.md.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const COPY:&str="Name:Group Assembly
ManaCost:0
Types:Sorcery
A:SP$ AssignGroup | Defined$ Player | Choices$ Echo,Return | SpellDescription$ Text.
SVar:Echo:DB$ RepeatEach | RepeatPlayers$ Remembered | RepeatSubAbility$ Copy | ClearRememberedBeforeLoop$ True | ChangeZoneTable$ True
SVar:Copy:DB$ CopyPermanent | Choices$ Creature.RememberedPlayerCtrl | Chooser$ Remembered | Controller$ Remembered
SVar:Return:DB$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ChangeType$ Creature | Mandatory$ True | Hidden$ True | DefinedPlayer$ Remembered
Oracle:Text.";
const GROW:&str="Name:Group Rally
ManaCost:0
Types:Sorcery
A:SP$ AssignGroup | Defined$ Player | Choices$ Raise,Keep | SpellDescription$ Text.
SVar:Raise:DB$ PutCounterAll | ValidCards$ Creature.RememberedPlayerCtrl | CounterType$ P1P1 | CounterNum$ 1 | Placer$ Controller
SVar:Keep:DB$ ChooseCard | Defined$ Remembered | Choices$ Creature.untapped | ControlledByPlayer$ Chooser | Amount$ 1 | ChoiceTitle$ Text | Mandatory$ True | Reveal$ True | SubAbility$ Tap
SVar:Tap:DB$ TapAll | ValidCards$ Creature.nonChosenCard+RememberedPlayerCtrl | TapperController$ True
Oracle:Text.";
const FOX: &str = "Name:Group Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nK:Shroud\nOracle:Text.";
const BIRD: &str = "Name:Group Bird\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nOracle:Text.";
const DOUBLE: &str = "Name:Group Echo\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const WATCH:&str="Name:Group Journal
ManaCost:1
Types:Artifact
T:Mode$ CounterPlayerAddedAll | ValidSource$ You | ValidObject$ Permanent.inRealZoneBattlefield,Player | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.
SVar:Heal:DB$ GainLife | LifeAmount$ K
SVar:K:TriggerCount$Amount
Oracle:Text.";

const TAPPER: &str = "Name:Group Glaze
ManaCost:3
Types:Enchantment
T:Mode$ Taps | ValidCard$ Creature.OppCtrl | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ See | TriggerDescription$ Text.
SVar:See:DB$ Draw
Oracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[COPY, GROW, FOX, BIRD, DOUBLE, WATCH, TAPPER], &[]),
        2333,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 12);
    }
    sc
}
fn pick(s: &mut Script, id: ObjectId) {
    s.pick("creature", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn counters_come_from_each_friend_then_foes_keep_only_one_untapped_creature() {
    let mut sc = scene();
    sc.card(A, Hand, "Group Rally");
    // CR 608.2c. The foes tap their own creatures. A gets no triggers.
    sc.card(A, Battlefield, "Group Glaze");
    let a = sc.card(A, Battlefield, "Group Fox");
    let b = sc.card(B, Battlefield, "Group Bird");
    let more = sc.card(B, Battlefield, "Group Fox");
    sc.card(B, Battlefield, "Group Journal");
    let c = sc.card(C, Battlefield, "Group Fox");
    let c2 = sc.card(C, Battlefield, "Group Bird");
    let d = sc.card(D, Battlefield, "Group Bird");
    let d2 = sc.card(D, Battlefield, "Group Fox");
    let tapped = sc.card(D, Battlefield, "Group Bird");
    sc.tapped(tapped);
    let mut s = Script::new(sc.build());
    s.cast("Group Rally")
        .pass_all()
        .respond(Response::Pick(vec![1, 0]));
    for id in [a, b, more] {
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
    }
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::KeepUntapped));
    pick(&mut s, c);
    assert_eq!((s.who(), s.kind()), (D, ChoiceKind::KeepUntapped));
    assert_eq!(player_view(&s.st, D).public_choices, [(C, vec![c])]);
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Card { card: tapped }));
    assert!(!s.st.object(c2).tapped);
    pick(&mut s, d);
    for id in [a, b, more, c, d] {
        assert!(!s.st.object(id).tapped);
    }
    for id in [c2, d2, tapped] {
        assert!(s.st.object(id).tapped);
    }
    // Each recipient produces a trigger for the friend who placed the counters.
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::OrderTriggers));
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 42);
}

fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}

#[test]
fn finish_public_model_choices_then_create_copies_and_only_then_return_foes_creatures() {
    let mut sc = scene();
    sc.card(A, Hand, "Group Assembly");
    let a = sc.card(A, Battlefield, "Group Fox");
    let b = sc.card(B, Battlefield, "Group Bird");
    sc.tapped(b);
    sc.counters(b, CounterKind::PlusOne, 3);
    sc.card(B, Battlefield, "Group Echo");
    let c = sc.card(C, Battlefield, "Group Fox");
    let d = sc.card(D, Battlefield, "Group Bird");
    let mut s = Script::new(sc.build());
    s.cast("Group Assembly")
        .pass_all()
        .respond(Response::Pick(vec![1, 0]));
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCopyModel));
    pick(&mut s, a);
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ChooseCopyModel));
    assert_eq!(player_view(&s.st, B).public_choices, [(A, vec![a])]);
    assert!(tokens(&s).is_empty());
    let mark = s.events.len();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        pick(game, b);
        let copied = tokens(game);
        assert_eq!(copied.len(), 3);
        assert_eq!(
            copied
                .iter()
                .filter(|&&id| game.st.object(id).owner == B)
                .count(),
            2
        );
        for id in copied {
            let obj = game.st.object(id);
            let model = if obj.owner == B { b } else { a };
            assert_eq!(game.name(id), game.name(model));
            assert_eq!(obj.counters_of(CounterKind::PlusOne), 0);
            assert!(!obj.tapped);
        }
        assert_eq!(
            (game.who(), game.kind()),
            (C, ChoiceKind::ReturnControlledCreature)
        );
        pick(game, c);
        assert_eq!(
            (game.who(), game.kind()),
            (D, ChoiceKind::ReturnControlledCreature)
        );
        assert_eq!(player_view(&game.st, D).public_choices, [(C, vec![c])]);
        assert!(game.st.objects.contains_key(&c));
        pick(game, d);
        assert!(game.find(C, Hand, "Group Fox").is_some());
        assert!(game.find(D, Hand, "Group Bird").is_some());
        assert!(game.st.stack.is_empty());
    }
    assert_eq!(&s.events[mark..], replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn no_available_creatures_is_legal_for_either_group() {
    for spell in ["Group Assembly", "Group Rally"] {
        let mut sc = scene();
        sc.card(A, Hand, spell);
        let mut s = Script::new(sc.build());
        s.cast(spell).pass_all().respond(Response::Pick(vec![0, 3]));
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn reject_other_creature_selections_and_controllers() {
    for script in [GROW, COPY] {
        assert!(forge_test_blockers(script).is_empty());
    }
    for bad in [
        GROW.replace("Placer$ Controller", "Placer$ You"),
        GROW.replace("Creature.untapped", "Creature"),
        GROW.replace("TapperController$ True", "TapperController$ False"),
        COPY.replace("ChangeZoneTable$ True", "ChangeZoneTable$ False"),
        COPY.replace("Chooser$ Remembered", "Chooser$ You"),
        COPY.replace("Mandatory$ True", "Mandatory$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
