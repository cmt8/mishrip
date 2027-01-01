//! D-2283. See docs/rules-notes/d2283-cast-linked-spells-on-attack.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Brass Hawk";
const HAWK:&str="Name:Test Brass Hawk
ManaCost:0
Types:Creature Bird
PT:2/2
K:Flash
K:Haste
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Store | TriggerDescription$ Text.
SVar:Store:DB$ ChangeZone | TargetType$ Spell.OppCtrl | ValidTgts$ Card | TgtZone$ Stack | Origin$ Stack | Destination$ Exile
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Spend | IsPresent$ Card.ExiledWithSource | PresentZone$ Exile | TriggerDescription$ Text.
SVar:Spend:DB$ Play | Defined$ ExiledWithSource | Amount$ All | Controller$ You | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True
Oracle:Whenever this creature attacks, if a card is exiled with it, you may cast the exiled card without paying its mana cost.";
const MIRROR: &str = "Name:Test Brass Mirror\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability. You may choose new targets for the copy.";
const SPELL: &str = "Test Calm Breeze";
const BREEZE: &str = "Name:Test Calm Breeze
ManaCost:U
Types:Instant
R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.
A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.
Oracle:Text.";
const FOX: &str =
    "Name:Test Brass Fox\nManaCost:0\nTypes:Legendary Creature Fox\nPT:2/2\nK:Flash\nOracle:Flash";
const KILL: &str = "Name:Test Swift Strike\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test False Breeze\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";
const BACK: &str = "Name:Test Safe Flight\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | TargetType$ Spell | ValidTgts$ Card | Origin$ Stack | Destination$ Hand | TgtZone$ Stack | SpellDescription$ Text.\nOracle:Text.";
const PULL: &str = "Name:Test Clear Sky\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | ChangeNum$ 1 | Destination$ Graveyard\nOracle:Text.";
const PRICE: &str = "Name:Test Paid Breeze\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | Cost$ 0 Sac<1/Artifact> | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[HAWK, MIRROR, BREEZE, FOX, KILL, COPY, BACK, PRICE, PULL],
            &[],
        ),
        2283,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.cards(A, Hand, &[NAME, "Test Swift Strike", "Test Safe Flight"]);
    sc.card(B, Hand, SPELL);
    sc.card(B, Battlefield, "Island");
    sc
}
fn last(s: &Script) -> ObjectId {
    s.st.stack.last().unwrap().id
}
fn intercept(s: &mut Script) -> ObjectId {
    s.pass().cast(SPELL).pay();
    let id = last(s);
    s.pass().cast(NAME).pass_all();
    assert_eq!(s.options().len(), 1);
    s.target_object(id);
    id
}
fn attack(s: &mut Script) {
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    let attacker = s.find(A, Battlefield, NAME).unwrap();
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
}
fn choose(s: &mut Script, card: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.pick("free spell", |_, o| *o == OptionDesc::Card { card });
}

#[test]
fn uncounterable_spell_is_exiled_and_cast_once_even_if_the_source_leaves() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Brass Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Brass Fox");
    intercept(&mut s);
    s.pass_all().pass_all();
    let card = s.find(B, Exile, SPELL).unwrap();
    let source = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("exile target spell an opponent controls")
            && text.contains("cast each card exiled"),
        "{text}"
    );
    attack(&mut s);
    s.cast("Test Swift Strike")
        .target_object(source)
        .pass_all()
        .pass_all();
    assert_eq!(s.who(), A);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        choose(g, card);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.stack[0].controller, A);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
        assert_eq!(g.st.player(B).life, 40);
        assert!(g.find(B, Graveyard, SPELL).is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn copied_entry_lets_the_attacker_cast_the_remaining_cards_in_either_order_or_stop() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Brass Mirror");
    sc.card(B, Hand, "Test Brass Fox");
    let mut s = Script::new(sc.build());
    s.pass().cast(SPELL).pay();
    let first = last(&s);
    s.cast("Test Brass Fox");
    let second = last(&s);
    s.pass().cast(NAME).pass_all().target_object(first);
    let entry = last(&s);
    s.activate("Test Brass Mirror")
        .target_object(entry)
        .pay()
        .pass_all()
        .target_object(second)
        .pass_all()
        .pass_all();
    let instant = s.find(B, Exile, SPELL).unwrap();
    let fox = s.find(B, Exile, "Test Brass Fox").unwrap();
    attack(&mut s);
    s.pass_all();
    assert_eq!(s.options().len(), 2);
    for order in [[instant, fox], [fox, instant]] {
        for stop in [false, true] {
            let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
            choose(&mut g, order[0]);
            assert_eq!(g.options().len(), 1);
            if stop {
                g.respond(Response::Pick(Vec::new()));
                assert_eq!(g.st.stack.len(), 1);
                assert_eq!(g.st.object(order[1]).zone, Exile);
            } else {
                choose(&mut g, order[1]);
                assert_eq!(g.st.stack.len(), 2);
                g.pass_all().pass_all();
                let now = g.find(B, Battlefield, "Test Brass Fox").unwrap();
                assert_eq!(chars(&g.st, now).controller, A);
                assert_eq!(g.st.player(A).life, 43);
            }
        }
    }
}

#[test]
fn a_commander_returned_to_command_cannot_be_cast_by_the_attacker() {
    let mut sc = scene();
    sc.commander(B, Hand, "Test Brass Fox");
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Brass Fox")
        .pass()
        .cast(NAME)
        .pass_all()
        .target("Test Brass Fox")
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::CommanderToCommandZone, B));
    s.pick("command", |_, o| *o == OptionDesc::Accept);
    attack(&mut s);
    assert!(s.st.stack.is_empty());
}

#[test]
fn a_missing_target_and_a_noncard_copy_leave_no_link() {
    for copy in [false, true] {
        let mut sc = scene();
        sc.card(B, Hand, "Test False Breeze");
        let mut s = Script::new(sc.build());
        if copy {
            s.pass()
                .cast(SPELL)
                .pay()
                .cast("Test False Breeze")
                .target(SPELL)
                .pass_all();
            let id = last(&s);
            s.cast(NAME)
                .pass_all()
                .target_object(id)
                .pass_all()
                .pass_all();
            assert_eq!(s.st.player(B).life, 43);
        } else {
            let id = intercept(&mut s);
            s.cast("Test Safe Flight")
                .target_object(id)
                .pass_all()
                .pass_all();
            assert!(s.find(B, Hand, SPELL).is_some());
        }
        attack(&mut s);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn additional_sacrifices_are_required_on_both_casts() {
    for can_pay in [false, true] {
        let mut sc = scene();
        let artifact = "Test Brass Mirror";
        let price = "Test Paid Breeze";
        sc.card(B, Battlefield, artifact);
        sc.card(B, Hand, price);
        if can_pay {
            sc.card(A, Battlefield, artifact);
        }
        let mut s = Script::new(sc.build());
        s.pass().cast(price);
        if s.kind() == ChoiceKind::Sacrifice {
            s.respond(Response::Pick(vec![0]));
        }
        s.pass().cast(NAME).pass_all().target(price).pass_all();
        let id = s.find(B, Exile, price).unwrap();
        attack(&mut s);
        s.pass_all();
        if can_pay {
            choose(&mut s, id);
            if s.kind() == ChoiceKind::Sacrifice {
                s.respond(Response::Pick(vec![0]));
            }
            assert!(s.find(A, Graveyard, artifact).is_some());
            s.pass_all();
            assert_eq!(s.st.player(A).life, 42);
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.object(id).zone, Exile);
        }
    }
}

#[test]
fn refuse_a_different_target_mandatory_cast_card_copy_or_ambiguous_links() {
    for bad in [
        HAWK.replace("Spell.OppCtrl", "Spell.YouCtrl"),
        HAWK.replace("Amount$ All", "Amount$ 1"),
        HAWK.replace("Optional$ True", "Optional$ False"),
        HAWK.replace(
            "Defined$ ExiledWithSource",
            "Defined$ ExiledWithSource | CopyCard$ True",
        ),
        HAWK.replace("PresentZone$ Exile", "PresentZone$ Graveyard"),
        HAWK.replace("the exiled card", "a card"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_link_must_survive_until_the_attack_trigger_resolves() {
    for respond in [true, false] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Clear Sky");
        let mut s = Script::new(sc.build());
        intercept(&mut s);
        s.pass_all();
        let card = s.find(B, Exile, SPELL).unwrap();
        if respond {
            attack(&mut s);
            assert_eq!(s.st.stack.len(), 1);
        }
        s.cast("Test Clear Sky").target_object(card).pass_all();
        if respond {
            s.pass_all();
        } else {
            attack(&mut s);
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(B, Graveyard, SPELL).is_some());
    }
}
